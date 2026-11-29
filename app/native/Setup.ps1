#Requires -Version 5.1
[CmdletBinding()]
param(
    [ValidateSet('Check','Install','Remove')][string] $Action = 'Check',
    [switch] $AcceptTestCertificate,
    [string] $HeadsetToken
)
$ErrorActionPreference = 'Stop'
if ($Action -ne 'Check' -and -not ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run setup as administrator to install or remove playback.'
}
$serviceName = 'OpenLDACNativeLab'
$sinkPrefix = 'BTHENUM\{0000110B-0000-1000-8000-00805F9B34FB}'
$rootHardware = 'ROOT\OPENLDACRENDER'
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
$profiles = @(Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId.StartsWith($sinkPrefix,[StringComparison]::OrdinalIgnoreCase) })
$roots = @(Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -like 'ROOT\*' } | Where-Object {
    $ids = Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName DEVPKEY_Device_HardwareIds -ErrorAction SilentlyContinue
    $ids.Data -contains $rootHardware
})
$existing = Get-Service -Name $serviceName -ErrorAction SilentlyContinue
if ($Action -eq 'Check') {
    [pscustomobject]@{ Package=$manifest.version; TestSigning=[OpenLdacDeviceSetup]::TestSigningEnabled(); HeadsetProfiles=$profiles.Count; RenderDevices=$roots.Count; ServiceInstalled=[bool]$existing } | Format-List
    return
}
if ($Action -eq 'Remove') {
    if ($existing) { & (Join-Path $PSScriptRoot 'install-lab-service.ps1') -Remove }
    $bound = @($profiles | Where-Object { (Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName DEVPKEY_Device_Service -ErrorAction SilentlyContinue).Data -eq 'OpenLdacProfileProbe' })
    foreach ($device in $bound) {
        $original = Join-Path $env:windir 'INF/microsoft_bluetooth_a2dp_src.inf'
        if (-not (Test-Path -LiteralPath $original)) { throw 'The original Microsoft A2DP driver is missing. Use Device Manager to restore the headset driver.' }
        [void][OpenLdacDeviceSetup]::BindHeadset($device.InstanceId,$original)
    }
    foreach ($device in $roots) { [OpenLdacDeviceSetup]::RemoveRender($device.InstanceId) }
    # Test certificates and staged packages stay available until reboot unloads the drivers.
    'OpenLDAC playback was removed and the Microsoft headset driver restored. Restart Windows.'
    return
}
if (-not $AcceptTestCertificate) { throw 'Installation requires consent to trust the bundled test certificates.' }
if (-not [Environment]::Is64BitOperatingSystem -or -not [Environment]::Is64BitProcess) { throw 'This preview requires x64 Windows.' }
if (-not [OpenLdacDeviceSetup]::TestSigningEnabled()) { throw 'Enable Windows Test Mode and restart before installing this preview. See the setup guide.' }
if (-not $selected) { throw 'Select a paired Bluetooth audio device first.' }
if (@($profiles | Where-Object { (Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName DEVPKEY_Device_Service -ErrorAction SilentlyContinue).Data -eq 'OpenLdacProfileProbe' }).Count -gt 0) { throw 'An OpenLDAC profile is already bound. Remove the previous installation first.' }
if ($existing) { throw 'OpenLDAC native playback is already installed. Remove it with this installer before installing a new version.' }
if ($roots.Count -gt 1) { throw 'Multiple OpenLDAC audio devices exist. Remove the old installation before continuing.' }
# Check both directions before adding trust or changing a device binding.
[void][OpenLdacDeviceSetup]::InspectHeadsetDriver($selected.Instance,(Join-Path $PSScriptRoot 'OpenLdacProfileProbe/OpenLdacProfileProbe.inf'))
[void][OpenLdacDeviceSetup]::InspectHeadsetDriver($selected.Instance,(Join-Path $env:windir 'INF/microsoft_bluetooth_a2dp_src.inf'))
$reboot = $false
$createdRoot = $false
$boundProfile = $false
try {
    foreach ($name in 'OpenLdacProfileProbe','OpenLdacRender') {
        $cert = [Security.Cryptography.X509Certificates.X509Certificate2]::new((Join-Path $PSScriptRoot "$name/test.cer"))
        foreach ($storeName in 'Root','TrustedPublisher') {
            $store = [Security.Cryptography.X509Certificates.X509Store]::new($storeName,'LocalMachine')
            try { $store.Open('ReadWrite'); $store.Add($cert) } finally { $store.Dispose() }
        }
    }
    if ($roots.Count -eq 0) { [void][OpenLdacDeviceSetup]::CreateRender(); $createdRoot=$true }
    $reboot = [OpenLdacDeviceSetup]::Bind($rootHardware,(Join-Path $PSScriptRoot 'OpenLdacRender/OpenLdacRender.inf')) -or $reboot
    $boundProfile=$true
    $reboot = [OpenLdacDeviceSetup]::BindHeadset($selected.Instance,(Join-Path $PSScriptRoot 'OpenLdacProfileProbe/OpenLdacProfileProbe.inf')) -or $reboot
    $endpoint=$null
    for ($attempt=0; $attempt -lt 20; $attempt++) {
        $endpoint = Get-PnpDevice -PresentOnly -Class AudioEndpoint | Where-Object { $_.Status -eq 'OK' -and $_.FriendlyName -like '* (OpenLDAC Audio)' } | Select-Object -First 1
        if ($endpoint) { break }
        Start-Sleep -Milliseconds 500
    }
    if (-not $endpoint) { throw 'Windows has not created the OpenLDAC audio output. Restart Windows, then try setup again.' }
    $id=$endpoint.InstanceId.Substring('SWD\MMDEVAPI\'.Length)
    & (Join-Path $PSScriptRoot 'install-lab-service.ps1') -EndpointId $id
    foreach ($name in 'OpenLdacProfileProbe','OpenLdacRender') {
        Set-ItemProperty -LiteralPath "HKLM:\SYSTEM\CurrentControlSet\Services\$name" -Name Start -Value 3
    }
    Start-Service $serviceName
    'Installed. Choose Headphones (OpenLDAC Audio) in Windows Sound. The service starts automatically with Windows.'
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
        foreach ($device in @(Get-PnpDevice -PresentOnly | Where-Object { $_.FriendlyName -eq 'OpenLDAC Audio' -and $_.InstanceId -like 'ROOT\*' })) {
            try { [OpenLdacDeviceSetup]::RemoveRender($device.InstanceId) } catch { Write-Warning $_ }
        }
    }
    throw $failure
}
