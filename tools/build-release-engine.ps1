[CmdletBinding()]
param([ValidateSet('native','usb')][string] $Engine = 'native', [string] $Cargo)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $Cargo) { $Cargo = (Get-Command cargo.exe -ErrorAction Stop).Source }
$previous = $env:CARGO_ENCODED_RUSTFLAGS
try {
    # Panic locations and CodeView data must not expose the builder's home folder.
    $flags = @()
    if ($env:USERPROFILE) { $flags += "--remap-path-prefix=$env:USERPROFILE=build-user" }
    $flags += "--remap-path-prefix=$root=."
    if ($env:CARGO_HOME) { $flags += "--remap-path-prefix=$env:CARGO_HOME=cargo" }
    $flags += @('-C', 'strip=symbols')
    if ($previous) { $flags = @($previous -split [char]31) + $flags }
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    Push-Location $root
    try {
        if ($Engine -eq 'native') { & $Cargo build --locked --release -p native-profile --bin profile-service }
        else { & $Cargo build --locked --release -p bt-hci --example probe-winusb }
        if ($LASTEXITCODE) { throw 'Release engine build failed.' }
    } finally { Pop-Location }
} finally { $env:CARGO_ENCODED_RUSTFLAGS = $previous }
