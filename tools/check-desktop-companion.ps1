$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$framework = Join-Path $env:windir 'Microsoft.NET/Framework64/v4.0.30319'
$references = @('System.Xaml.dll','System.ServiceProcess.dll','System.Windows.Forms.dll','System.Drawing.dll','System.Net.Http.dll','System.Web.Extensions.dll') | ForEach-Object { "/reference:$(Join-Path $framework $_)" }
$references += @('WindowsBase.dll','PresentationCore.dll','PresentationFramework.dll') | ForEach-Object { "/reference:$(Join-Path $framework "WPF/$_")" }
$output = Join-Path $root 'target/check-desktop-companion.exe'
& (Join-Path $framework 'csc.exe') /nologo /target:exe /platform:x64 @references "/out:$output" (Join-Path $root 'app/native/DesktopCompanion.cs') (Join-Path $root 'app/native/PlaybackStatus.cs') (Join-Path $root 'app/native/PlaybackControl.cs') (Join-Path $root 'app/native/PlaybackPanel.cs') (Join-Path $root 'app/native/SonyControl.cs') (Join-Path $root 'app/native/CompatibilityReport.cs') (Join-Path $root 'app/HeadphoneBattery.cs') (Join-Path $root 'app/native/DeviceSetup.cs') (Join-Path $root 'app/branding/BrandMotion.cs') (Join-Path $PSScriptRoot 'check-desktop-companion.cs')
if ($LASTEXITCODE) { throw 'Companion checks could not compile.' }
& $output (Join-Path $root 'app/native/Setup.xaml')
if ($LASTEXITCODE) { throw 'Companion checks failed.' }
