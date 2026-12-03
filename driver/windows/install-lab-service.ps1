#Requires -Version 5.1
#Requires -RunAsAdministrator
[CmdletBinding(DefaultParameterSetName = 'Install')]
param(
    [Parameter(Mandatory, ParameterSetName = 'Install')]
    [ValidatePattern('^\{0\.0\.0\.00000000\}\.\{[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}\}$')]
    [string] $EndpointId,
    [Parameter(Mandatory, ParameterSetName = 'Remove')]
    [switch] $Remove
)

$ErrorActionPreference = 'Stop'
$serviceName = 'OpenLDACNativeLab'
$programFiles = Get-Item -LiteralPath ([Environment]::GetFolderPath('ProgramFiles'))
if ($programFiles.Attributes -band [IO.FileAttributes]::ReparsePoint) {
    throw 'Program Files must be an ordinary directory for the lab service.'
}
$root = Join-Path $programFiles.FullName 'OpenLDAC Native Lab'
$installed = Join-Path $root 'profile-service.exe'
$service = Get-Service -Name $serviceName -ErrorAction SilentlyContinue

function Remove-ServiceFiles {
    if (-not (Test-Path -LiteralPath $root)) { return }
    $directory = Get-Item -LiteralPath $root -Force
    $acl = $directory.GetAccessControl()
    $admins = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-544')
    $system = [Security.Principal.SecurityIdentifier]::new('S-1-5-18')
    if (($directory.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        $acl.GetOwner([Security.Principal.SecurityIdentifier]) -notin @($admins,$system)) {
        throw 'The service directory needs manual review before cleanup.'
    }
    [IO.File]::Delete($installed)
    [IO.File]::Delete((Join-Path $root 'openldac-sbc.dll'))
    [IO.File]::Delete((Join-Path $root 'openldac-aptx.dll'))
    [IO.File]::Delete((Join-Path $root 'serein-sony-ldac.dll'))
    [IO.File]::Delete((Join-Path $root 'serein-aac.dll'))
    [IO.File]::Delete((Join-Path $root 'serein-lhdc-v5.dll'))
    [IO.Directory]::Delete($root, $false)
}

if ($Remove) {
    if (-not $service) {
        Remove-ServiceFiles
        Write-Output 'The native lab service is already absent.'
        return
    }
    try {
        $key = "HKLM:\SYSTEM\CurrentControlSet\Services\$serviceName"
        $image = Get-ItemPropertyValue -LiteralPath $key -Name ImagePath
        $expected = '^' + [regex]::Escape('"' + $installed + '" --service-lab-endpoint ') +
            '"\{0\.0\.0\.00000000\}\.\{[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}\}"$'
        if ($image -notmatch $expected) {
            throw 'The service belongs to a different installation.'
        }
        if ($service.Status -ne 'Stopped') {
            if ($service.Status -ne 'StopPending') { $service.Stop() }
            $service.WaitForStatus('Stopped', [TimeSpan]::FromSeconds(30))
        }
    } finally {
        $service.Dispose()
    }
    & (Join-Path ([Environment]::SystemDirectory) 'sc.exe') delete $serviceName
    if ($LASTEXITCODE) { throw 'Windows did not remove the native lab service.' }
    Remove-ServiceFiles
    Write-Output 'The native lab service was removed.'
    return
}

if ($service) {
    $service.Dispose()
    throw 'The native lab service is already registered.'
}
$source = Join-Path $PSScriptRoot 'profile-service.exe'

# Check the installed endpoint's PnP identity before the service opens it at boot.
$endpoint = Get-PnpDevice -PresentOnly -Class AudioEndpoint -InstanceId "SWD\MMDEVAPI\$EndpointId"
if ($endpoint.Status -ne 'OK' -or $endpoint.FriendlyName -notmatch ' \((serein|OpenLDAC) Audio\)$') {
    throw 'Select the serein Audio render endpoint on this test machine.'
}
if (Test-Path -LiteralPath $root) { throw 'The native lab service directory already exists.' }

# The service runs as LocalSystem. Protect its image from changes by normal users.
$acl = [Security.AccessControl.DirectorySecurity]::new()
$admins = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-544')
$system = [Security.Principal.SecurityIdentifier]::new('S-1-5-18')
$acl.SetOwner($admins)
$acl.SetAccessRuleProtection($true, $false)
foreach ($sid in @($admins, $system)) {
    $rule = [Security.AccessControl.FileSystemAccessRule]::new(
        $sid, 'FullControl', 'ContainerInherit,ObjectInherit', 'None', 'Allow')
    $acl.AddAccessRule($rule)
}

[IO.Directory]::CreateDirectory($root, $acl) | Out-Null
$directory = Get-Item -LiteralPath $root -Force
$installedAcl = $directory.GetAccessControl()
if (($directory.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
    -not $installedAcl.AreAccessRulesProtected -or
    $installedAcl.GetOwner([Security.Principal.SecurityIdentifier]) -ne $admins) {
    throw 'The native lab service directory could not be secured.'
}
foreach ($rule in $installedAcl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])) {
    if ($rule.AccessControlType -eq 'Allow' -and $rule.IdentityReference -notin @($admins, $system)) {
        throw 'An unprivileged account has access to the native lab service directory.'
    }
}
try {
    [IO.File]::Copy($source, $installed, $false)
    $sbc=Join-Path $PSScriptRoot 'openldac-sbc.dll'
    if(Test-Path -LiteralPath $sbc){[IO.File]::Copy($sbc,(Join-Path $root 'openldac-sbc.dll'),$false)}
    $aptx=Join-Path $PSScriptRoot 'openldac-aptx.dll'
    if(Test-Path -LiteralPath $aptx){[IO.File]::Copy($aptx,(Join-Path $root 'openldac-aptx.dll'),$false)}
    foreach($name in 'serein-sony-ldac.dll','serein-aac.dll','serein-lhdc-v5.dll'){
        $encoder=Join-Path $PSScriptRoot $name
        if(Test-Path -LiteralPath $encoder){[IO.File]::Copy($encoder,(Join-Path $root $name),$false)}
    }
    $fileAcl = [IO.File]::GetAccessControl($installed)
    $fileAcl.SetOwner($admins)
    [IO.File]::SetAccessControl($installed, $fileAcl)
    & $installed --check-endpoint $EndpointId
    if ($LASTEXITCODE) { throw 'The serein render preflight did not pass.' }
    $command = '"{0}" --service-lab-endpoint "{1}"' -f $installed, $EndpointId
    New-Service -Name $serviceName -BinaryPathName $command -StartupType Automatic `
        -DependsOn @('AudioEndpointBuilder', 'Audiosrv') -DisplayName 'serein playback' | Out-Null
} catch {
    if (-not (Get-Service -Name $serviceName -ErrorAction SilentlyContinue)) {
        [IO.File]::Delete($installed)
        [IO.File]::Delete((Join-Path $root 'openldac-sbc.dll'))
        [IO.File]::Delete((Join-Path $root 'openldac-aptx.dll'))
        [IO.File]::Delete((Join-Path $root 'serein-sony-ldac.dll'))
        [IO.File]::Delete((Join-Path $root 'serein-aac.dll'))
    [IO.File]::Delete((Join-Path $root 'serein-lhdc-v5.dll'))
        [IO.Directory]::Delete($root, $false)
    }
    throw
}
Write-Output 'The service is registered to start at boot in this test installation.'
