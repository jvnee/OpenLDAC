[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$framework = Join-Path $env:windir 'Microsoft.NET/Framework64/v4.0.30319'
$references = @(@('System.Xaml.dll') | ForEach-Object { "/reference:$(Join-Path $framework $_)" })
$references += @('WindowsBase.dll','PresentationCore.dll','PresentationFramework.dll') | ForEach-Object { "/reference:$(Join-Path $framework "WPF/$_")" }
$output = Join-Path $root 'target/check-brand-motion.exe'
New-Item -ItemType Directory -Force -Path (Split-Path $output) | Out-Null
& (Join-Path $framework 'csc.exe') /nologo /target:exe /platform:x64 @references "/out:$output" (Join-Path $root 'app/branding/BrandMotion.cs') (Join-Path $PSScriptRoot 'check-brand-motion.cs')
if ($LASTEXITCODE) { throw 'Could not compile the motion checks.' }
& $output
if ($LASTEXITCODE) { throw 'Brand motion checks failed.' }
