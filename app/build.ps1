[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$bundle = Join-Path $root 'target/OpenLDAC'
New-Item -ItemType Directory -Path $bundle -Force | Out-Null

$cargo = Get-Command cargo.exe -ErrorAction SilentlyContinue
if ($cargo) {
    $cargoPath = $cargo.Source
} else {
    $env:RUSTUP_HOME = Join-Path $root '.toolchain/rustup'
    $env:CARGO_HOME = Join-Path $root '.toolchain/cargo'
    $cargoPath = Join-Path $env:CARGO_HOME 'bin/cargo.exe'
}

Push-Location $root
try {
    & $cargoPath build --locked --release -p bt-hci --example probe-winusb
    if ($LASTEXITCODE) { throw 'The OpenLDAC engine build failed.' }
} finally { Pop-Location }

$framework = Join-Path $env:windir 'Microsoft.NET/Framework64/v4.0.30319'
$compiler = Join-Path $framework 'csc.exe'
$references = @('System.Xaml.dll', 'System.Management.dll') | ForEach-Object { "/reference:$(Join-Path $framework $_)" }
$references += @('WindowsBase.dll', 'PresentationCore.dll', 'PresentationFramework.dll') | ForEach-Object { "/reference:$(Join-Path $framework "WPF/$_")" }
$output = Join-Path $bundle 'OpenLDAC.exe'
$xaml = Join-Path $PSScriptRoot 'Main.xaml'
$source = Join-Path $PSScriptRoot 'OpenLdac.cs'
$icon = Join-Path $PSScriptRoot 'OpenLDAC.ico'
& $compiler /nologo /target:winexe /platform:x64 /optimize+ @references "/out:$output" "/resource:$xaml,Main.xaml" "/resource:$icon,OpenLDAC.ico" "/win32icon:$icon" $source
if ($LASTEXITCODE) { throw 'The OpenLDAC app build failed.' }
Copy-Item -LiteralPath "$root/target/release/examples/probe-winusb.exe" -Destination "$bundle/openldac-engine.exe"
Copy-Item -LiteralPath "$PSScriptRoot/Session.ps1", "$PSScriptRoot/BarrotBinding.cs" -Destination $bundle
Get-Item -LiteralPath "$bundle/OpenLDAC.exe"
