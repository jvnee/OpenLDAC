$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$output=Join-Path $root 'target/native-source-check'
New-Item -ItemType Directory -Force -Path $output | Out-Null
$version=Join-Path $output 'ReleaseVersion.cs'
'internal static class ReleaseVersion { public const string Value = "audit"; }' | Set-Content -LiteralPath $version -Encoding ASCII
$framework=Join-Path $env:windir 'Microsoft.NET/Framework64/v4.0.30319'
$refs=@('System.Xaml','System.Web.Extensions','System.ServiceProcess','System.IO.Compression','System.IO.Compression.FileSystem','System.Windows.Forms','System.Drawing','System.Net.Http') | ForEach-Object { "/reference:$framework/$_.dll" }
$refs+=@('WindowsBase','PresentationCore','PresentationFramework') | ForEach-Object { "/reference:$framework/WPF/$_.dll" }
$sources=@('native/SetupApp.cs','native/SetupRunner.cs','native/DeviceSetup.cs','native/DesktopCompanion.cs','native/OutputSwitching.cs','native/DesktopPreferences.cs','native/DesktopShortcuts.cs','native/DesktopStartup.cs','native/DesktopActivation.cs','native/DesktopSettingsPanel.cs','native/StabilityTuner.cs','native/StabilityTunerPanel.cs','native/PlaybackStatus.cs','native/PlaybackControl.cs','native/PlaybackPanel.cs','native/SonyControl.cs','native/CompatibilityReport.cs','HeadphoneBattery.cs','branding/BrandMotion.cs') | ForEach-Object { Join-Path $root "app/$_" }
& (Join-Path $framework 'csc.exe') /nologo /target:winexe "/out:$output/check.exe" @refs @sources $version
if($LASTEXITCODE){throw 'Native setup source compilation failed.'}
foreach($file in 'app/native/Setup.ps1','driver/windows/install-lab-service.ps1','app/ConfigureStartup.ps1','app/Session.ps1','app/InstallRuntime.ps1') {
    $tokens=$null; $errors=$null
    [void][Management.Automation.Language.Parser]::ParseFile((Join-Path $root $file),[ref]$tokens,[ref]$errors)
    if($errors.Count){throw "PowerShell parsing failed: $file"}
}
'Native setup sources compiled and recovery scripts parsed. No setup operation executed.'
