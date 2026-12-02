#Requires -Version 5.1
[CmdletBinding()]
param(
    [ValidateSet('Check','Install','Remove')][string] $Action = 'Check',
    [switch] $AcceptTestCertificate,
    [string] $HeadsetToken
)
$ErrorActionPreference = 'Stop'
$env:PSModulePath = Join-Path $PSHOME 'Modules'
if ($Action -ne 'Check' -and -not ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run setup as administrator to install or remove playback.'
}
$serviceName = 'OpenLDACNativeLab'
$sinkPrefix = 'BTHENUM\{0000110B-0000-1000-8000-00805F9B34FB}'
$rootHardware = 'ROOT\OPENLDACRENDER'
$operationLock = $null
$lockAcquired = $false
try {
if ($Action -ne 'Check') {
    $operationLock = [Threading.Mutex]::new($false,'Global\OpenLDAC-UsbDriver')
    try { $lockAcquired = $operationLock.WaitOne(0) }
    catch [Threading.AbandonedMutexException] { $lockAcquired = $true }
    if (-not $lockAcquired) { throw 'Another serein setup or USB playback session is running.' }
}
$recoveryPath = $null
$trustRecord = @{ Added = @(); PendingRestore = $false }
function Save-NativeRecovery {
    $temporary = $recoveryPath + '.' + [Guid]::NewGuid().ToString('N') + '.tmp'
    [IO.File]::WriteAllText($temporary, ($trustRecord | ConvertTo-Json -Depth 5 -Compress))
    if ([IO.File]::Exists($recoveryPath)) { [IO.File]::Replace($temporary,$recoveryPath,$null) }
    else { [IO.File]::Move($temporary,$recoveryPath) }
}
function Read-NativeBoot {
    try { return (Get-CimInstance Win32_OperatingSystem -ErrorAction Stop).LastBootUpTime.ToUniversalTime().ToString('o') }
    catch { return $null }
}
if ($Action -ne 'Check') {
    $recoveryRoot = Join-Path ([Environment]::GetFolderPath('CommonApplicationData')) 'OpenLDAC'
    $admins = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-544')
    $system = [Security.Principal.SecurityIdentifier]::new('S-1-5-18')
    if (-not [IO.Directory]::Exists($recoveryRoot)) {
        $acl = [Security.AccessControl.DirectorySecurity]::new()
        $acl.SetOwner($admins)
        $acl.SetAccessRuleProtection($true,$false)
        foreach ($sid in $admins,$system) { $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($sid,'FullControl','ContainerInherit,ObjectInherit','None','Allow')) }
        [IO.Directory]::CreateDirectory($recoveryRoot,$acl) | Out-Null
    }
    $recoveryPath = Join-Path $recoveryRoot 'native-recovery.json'
    foreach ($path in @($recoveryRoot) + @($recoveryPath | Where-Object { [IO.File]::Exists($_) })) {
        $entry = Get-Item -LiteralPath $path -Force
        $acl = $entry.GetAccessControl()
        if (($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $acl.GetOwner([Security.Principal.SecurityIdentifier]) -notin @($admins,$system)) { throw 'Native recovery state has unexpected ownership.' }
        foreach ($rule in $acl.GetAccessRules($true,$true,[Security.Principal.SecurityIdentifier])) {
            if ($rule.AccessControlType -eq 'Allow' -and $rule.IdentityReference -notin @($admins,$system)) { throw 'Native recovery state permits unexpected access.' }
        }
    }
    if ([IO.File]::Exists($recoveryPath)) {
        if ((Get-Item -LiteralPath $recoveryPath).Length -gt 65536) { throw 'Native recovery record is too large.' }
        $record = Get-Content -LiteralPath $recoveryPath -Raw | ConvertFrom-Json
        foreach ($property in $record.PSObject.Properties) { $trustRecord[$property.Name] = $property.Value }
    }
}
$manifest = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'manifest.json') -Raw | ConvertFrom-Json
# Verify every bundled runtime and driver before changing machine trust or devices.
foreach ($entry in $manifest.files) {
    if ($entry.path -match '(^[\\/]|:|(^|[\\/])\.\.([\\/]|$))') { throw 'Invalid package path.' }
    $file = Join-Path $PSScriptRoot $entry.path
    if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $entry.sha256) {
        throw "Package verification failed: $($entry.path). Download the release again."
    }
}
Add-Type -Path (Join-Path $PSScriptRoot 'DeviceSetup.cs')
$available = @([OpenLdacDeviceSetup]::Headsets())
$selected = $null
if ($HeadsetToken) {
    if ($HeadsetToken -notmatch '^[A-Za-z0-9+/=]{1,4096}$') { throw 'Invalid headset selection.' }
    $instance = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($HeadsetToken))
    $selected = $available | Where-Object Instance -eq $instance | Select-Object -First 1
    if (-not $selected) { throw 'The selected headset is no longer available. Refresh the device list.' }
}
$profiles = @(Get-PnpDevice | Where-Object { $_.InstanceId.StartsWith($sinkPrefix,[StringComparison]::OrdinalIgnoreCase) })
$roots = @(Get-PnpDevice | Where-Object { $_.InstanceId -like 'ROOT\*' } | Where-Object {
    $ids = Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName DEVPKEY_Device_HardwareIds -ErrorAction SilentlyContinue
    $ids.Data -contains $rootHardware
})
$existing = Get-Service -Name $serviceName -ErrorAction SilentlyContinue
if ($Action -eq 'Check') {
    [pscustomobject]@{ Package=$manifest.version; TestSigning=[OpenLdacDeviceSetup]::TestSigningEnabled(); HeadsetProfiles=$profiles.Count; RenderDevices=$roots.Count; ServiceInstalled=[bool]$existing } | Format-List
    return
}
if ($Action -eq 'Remove') {
    $failures = [Collections.Generic.List[string]]::new()
    try { & (Join-Path $PSScriptRoot 'install-lab-service.ps1') -Remove }
    catch { $failures.Add("Service cleanup: $_") }
    $bound = @($profiles | Where-Object { (Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName DEVPKEY_Device_Service -ErrorAction SilentlyContinue).Data -eq 'OpenLdacProfileProbe' })
    foreach ($device in $bound) {
        try {
            if ($available.Instance -notcontains $device.InstanceId) { throw 'Reconnect the adapter and headset before restoring this retained device entry.' }
            $original = Join-Path $env:windir 'INF/microsoft_bluetooth_a2dp_src.inf'
            if (-not (Test-Path -LiteralPath $original)) { throw 'The original Microsoft A2DP driver is missing. Use Device Manager to restore the headset driver.' }
            $needsRestart = [OpenLdacDeviceSetup]::BindHeadset($device.InstanceId,$original)
            $service = (Get-PnpDeviceProperty -InstanceId $device.InstanceId -KeyName DEVPKEY_Device_Service).Data
            $inf = (Get-PnpDeviceProperty -InstanceId $device.InstanceId -KeyName DEVPKEY_Device_DriverInfPath).Data
            if ($needsRestart -or $inf -ine 'microsoft_bluetooth_a2dp_src.inf' -or $service -eq 'OpenLdacProfileProbe') { throw 'Windows has not verified this headset restore yet. Restart and retry removal.' }
        } catch { $failures.Add("Headset recovery: $_") }
    }
    foreach ($device in $roots) {
        try { [OpenLdacDeviceSetup]::RemoveRender($device.InstanceId) }
        catch { $failures.Add("Audio output removal: $_") }
    }
    if ($trustRecord.PendingRestore) {
        try {
            $restoredInf = (Get-PnpDeviceProperty -InstanceId $trustRecord.Instance -KeyName DEVPKEY_Device_DriverInfPath -ErrorAction Stop).Data
            if ($restoredInf -ine $trustRecord.OriginalInf) { throw 'The recorded headset still needs its original driver.' }
        } catch { $failures.Add("Recorded headset recovery: $_") }
    }
    if ($failures.Count) { throw ("Recovery is incomplete. Reconnect the adapter and retry removal. " + ($failures -join ' ')) }
    if ($recoveryPath) { $trustRecord.PendingRestore = $false; Save-NativeRecovery }
    $boot = Read-NativeBoot
    $loaded = @(Get-Service -Name 'OpenLdacProfileProbe','OpenLdacRender' -ErrorAction SilentlyContinue | Where-Object Status -ne 'Stopped')
    if ($recoveryPath -and $boot -and $trustRecord.DriverBoot -and $trustRecord.DriverBoot -ne $boot -and $loaded.Count -eq 0) {
        foreach ($entry in @($trustRecord.Added)) {
            if ($entry.Store -notin 'Root','TrustedPublisher' -or $entry.Thumbprint -notmatch '^[A-Fa-f0-9]{40}$') { throw 'Invalid recorded certificate ownership.' }
            $store = [Security.Cryptography.X509Certificates.X509Store]::new($entry.Store,'LocalMachine')
            try {
                $store.Open('ReadWrite')
                foreach ($cert in $store.Certificates.Find('FindByThumbprint',$entry.Thumbprint,$false)) { $store.Remove($cert) }
            } finally { $store.Dispose() }
            $trustRecord.Added = @($trustRecord.Added | Where-Object { $_.Store -ne $entry.Store -or $_.Thumbprint -ne $entry.Thumbprint })
            Save-NativeRecovery
        }
    }
    # Test certificates and staged packages stay available until reboot unloads the drivers.
    'serein playback was removed and the Microsoft headset driver restored. Restart Windows.'
    return
}
if (-not $AcceptTestCertificate) { throw 'Installation requires consent to trust the bundled test certificates.' }
if (-not [Environment]::Is64BitOperatingSystem -or -not [Environment]::Is64BitProcess) { throw 'This preview requires x64 Windows.' }
if (-not [OpenLdacDeviceSetup]::TestSigningEnabled()) { throw 'Enable Windows Test Mode and restart before installing this preview. See the setup guide.' }
if (-not $selected) { throw 'Select a paired Bluetooth audio device first.' }
if (@($profiles | Where-Object { (Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName DEVPKEY_Device_Service -ErrorAction SilentlyContinue).Data -eq 'OpenLdacProfileProbe' }).Count -gt 0) { throw 'A serein profile is already bound. Remove the previous installation first.' }
if ($existing) { throw 'serein native playback is already installed. Remove it with this installer before installing a new version.' }
if ($roots.Count -gt 1) { throw 'Multiple serein audio devices exist. Remove the old installation before continuing.' }
# Check both directions before adding trust or changing a device binding.
$originalInf = (Get-PnpDeviceProperty -InstanceId $selected.Instance -KeyName DEVPKEY_Device_DriverInfPath).Data
if ($originalInf -ine 'microsoft_bluetooth_a2dp_src.inf') {
    throw 'Restore the Microsoft A2DP driver for this headset before installing native playback.'
}
[void][OpenLdacDeviceSetup]::InspectHeadsetDriver($selected.Instance,(Join-Path $PSScriptRoot 'OpenLdacProfileProbe/OpenLdacProfileProbe.inf'))
[void][OpenLdacDeviceSetup]::InspectHeadsetDriver($selected.Instance,(Join-Path $env:windir 'INF/microsoft_bluetooth_a2dp_src.inf'))
$reboot = $false
$createdRoot = $false
$boundProfile = $false
$addedTrust = [Collections.Generic.List[object]]::new()
try {
    foreach ($name in 'OpenLdacProfileProbe','OpenLdacRender') {
        $cert = [Security.Cryptography.X509Certificates.X509Certificate2]::new((Join-Path $PSScriptRoot "$name/test.cer"))
        foreach ($storeName in 'Root','TrustedPublisher') {
            $store = [Security.Cryptography.X509Certificates.X509Store]::new($storeName,'LocalMachine')
            try {
                $store.Open('ReadWrite')
                if ($store.Certificates.Find('FindByThumbprint',$cert.Thumbprint,$false).Count -eq 0) {
                    $trustRecord.Added = @($trustRecord.Added) + @{ Store = $storeName; Thumbprint = $cert.Thumbprint }
                    Save-NativeRecovery
                    $store.Add($cert)
                    $addedTrust.Add(@{ Store = $storeName; Certificate = $cert })
                }
            } finally { $store.Dispose() }
        }
    }
    $trustRecord.PendingRestore = $true
    $trustRecord.DriverBoot = Read-NativeBoot
    $trustRecord.Instance = $selected.Instance
    $trustRecord.OriginalInf = $originalInf
    Save-NativeRecovery
    if ($roots.Count -eq 0) { [void][OpenLdacDeviceSetup]::CreateRender(); $createdRoot=$true }
    $reboot = [OpenLdacDeviceSetup]::Bind($rootHardware,(Join-Path $PSScriptRoot 'OpenLdacRender/OpenLdacRender.inf')) -or $reboot
    $boundProfile=$true
    $reboot = [OpenLdacDeviceSetup]::BindHeadset($selected.Instance,(Join-Path $PSScriptRoot 'OpenLdacProfileProbe/OpenLdacProfileProbe.inf')) -or $reboot
    $endpoint=$null
    for ($attempt=0; $attempt -lt 20; $attempt++) {
        $endpoint = Get-PnpDevice -PresentOnly -Class AudioEndpoint | Where-Object { $_.Status -eq 'OK' -and $_.FriendlyName -match ' \((serein|OpenLDAC) Audio\)$' } | Select-Object -First 1
        if ($endpoint) { break }
        Start-Sleep -Milliseconds 500
    }
    if (-not $endpoint) { throw 'Windows has not created the serein audio output. Restart Windows, then try setup again.' }
    $id=$endpoint.InstanceId.Substring('SWD\MMDEVAPI\'.Length)
    & (Join-Path $PSScriptRoot 'install-lab-service.ps1') -EndpointId $id
    foreach ($name in 'OpenLdacProfileProbe','OpenLdacRender') {
        Set-ItemProperty -LiteralPath "HKLM:\SYSTEM\CurrentControlSet\Services\$name" -Name Start -Value 3
    }
    Start-Service $serviceName
    'Installed. Choose Headphones (serein Audio) in Windows Sound. The service starts automatically with Windows.'
    if ($reboot) { 'Windows also requested a restart.' }
} catch {
    $failure=$_
    if (Get-Service $serviceName -ErrorAction SilentlyContinue) {
        try { & (Join-Path $PSScriptRoot 'install-lab-service.ps1') -Remove } catch { Write-Warning $_ }
    }
    if ($boundProfile) {
        try { [void][OpenLdacDeviceSetup]::BindHeadset($selected.Instance,(Join-Path $env:windir 'INF/microsoft_bluetooth_a2dp_src.inf')) } catch { Write-Warning $_ }
    }
    if ($createdRoot) {
        foreach ($device in @(Get-PnpDevice -PresentOnly | Where-Object { $_.FriendlyName -in @('serein Audio','OpenLDAC Audio') -and $_.InstanceId -like 'ROOT\*' })) {
            try { [OpenLdacDeviceSetup]::RemoveRender($device.InstanceId) } catch { Write-Warning $_ }
        }
    }
    # Trust can be rolled back immediately only before any driver was attempted.
    # Binding and removal may leave a loaded driver pending restart.
    if (-not $boundProfile -and -not $createdRoot -and $roots.Count -eq 0) {
        foreach ($entry in $addedTrust) {
            $store = [Security.Cryptography.X509Certificates.X509Store]::new($entry.Store,'LocalMachine')
            try {
                $store.Open('ReadWrite')
                $store.Remove($entry.Certificate)
                $trustRecord.Added = @($trustRecord.Added | Where-Object { $_.Store -ne $entry.Store -or $_.Thumbprint -ne $entry.Certificate.Thumbprint })
                Save-NativeRecovery
            }
            catch { Write-Warning "Test certificate cleanup needs attention: $_" }
            finally { $store.Dispose() }
        }
    } elseif ($addedTrust.Count) {
        Write-Warning 'Test certificates were retained because a driver may still be loaded. Restart and finish device recovery before removing their test certificates.'
    }
    throw $failure
}
} finally {
    if ($lockAcquired) { $operationLock.ReleaseMutex() }
    if ($operationLock) { $operationLock.Dispose() }
}
