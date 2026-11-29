$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$framework = Join-Path $env:windir 'Microsoft.NET/Framework64/v4.0.30319'
$references = @("/reference:$(Join-Path $framework 'System.Xaml.dll')")
$references += @('WindowsBase.dll','PresentationCore.dll','PresentationFramework.dll') | ForEach-Object { "/reference:$(Join-Path $framework "WPF/$_")" }
$output = Join-Path $root 'target/check-bitpool-interaction.exe'
& (Join-Path $framework 'csc.exe') /nologo /target:exe /platform:x64 @references "/out:$output" (Join-Path $root 'app/BitpoolInteraction.cs') (Join-Path $PSScriptRoot 'check-bitpool-interaction.cs')
if ($LASTEXITCODE) { throw 'Could not compile slider checks.' }
& $output (Join-Path $root 'app/Main.xaml')
if ($LASTEXITCODE) { throw 'Slider interaction checks failed.' }
