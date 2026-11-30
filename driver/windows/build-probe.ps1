[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $Wdk,
    [Parameter(Mandatory)][string] $Sdk,
    [Parameter(Mandatory)][string] $Zig,
    [string] $Cargo,
    [string] $Linker,
    [switch] $TraceRender,
    [switch] $TraceBluetooth,
    [string] $OutputDirectory
)

$ErrorActionPreference = 'Stop'
$Wdk = (Resolve-Path -LiteralPath $Wdk).Path
$Sdk = (Resolve-Path -LiteralPath $Sdk).Path
$Zig = (Resolve-Path -LiteralPath $Zig).Path
if ($Cargo) { $Cargo = (Resolve-Path -LiteralPath $Cargo).Path }
if (-not $Linker) {
    $localLinker = Join-Path $PSScriptRoot '../../captures/wdk/msvc-linker/bin/link.exe'
    if (Test-Path -LiteralPath $localLinker -PathType Leaf) { $Linker = $localLinker }
}
if ($Linker) {
    $Linker = (Resolve-Path -LiteralPath $Linker).Path
    $linkerOptions = @('/kernel')
} else {
    Write-Warning 'Using the experimental LLVM driver linker. Hardware acceptance used the Microsoft kernel linker; pass Linker for the verified build path.'
    $Linker = $Zig
    $linkerOptions = @('lld-link')
}
if (-not $OutputDirectory) { $OutputDirectory = Join-Path $PSScriptRoot '../../target/windows-profile' }
$OutputDirectory = (New-Item -ItemType Directory -Force -Path $OutputDirectory).FullName
$kit = '10.0.26100.0'
$kmdf = '1.15'
$km = Join-Path $Wdk "Include/$kit/km"
$libs = Join-Path $Wdk "Lib/$kit/km/x64"
$framework = Join-Path $Wdk "Lib/wdf/kmdf/x64/$kmdf"
$headers = @($km, "$km/crt", "$Sdk/Include/$kit/shared", "$Wdk/Include/wdf/kmdf/$kmdf",
    (Join-Path (Split-Path -Parent $Zig) 'lib/include'))
$flags = @('-target', 'x86_64-windows-msvc', '-nostdlib', '-nostdinc', '-ffreestanding',
    '-fms-extensions', '-fms-compatibility-version=19.40', '-mno-red-zone', '-O2', '-g', '-gcodeview',
    '-D_AMD64_=1', '-DAMD64=1', '-DNTDDI_VERSION=0x0A000000', '-D_WIN32_WINNT=0x0A00',
    '-DWINVER=0x0A00', '-Wall', '-Wextra', '-Werror')
$flags += "-ffile-prefix-map=$((Resolve-Path (Join-Path $PSScriptRoot '../..')).Path)=."
foreach ($header in $headers) { $flags += @('-isystem', $header) }
if ($TraceBluetooth) { $flags += '-DOPENLDAC_TRACE_BLUETOOTH=1' }

$objects = foreach ($source in 'avdtp_transport', 'profile_probe', 'kernel_memory', 'open_operation') {
    $object = Join-Path $OutputDirectory "$source.obj"
    & $Zig cc @flags -c (Join-Path $PSScriptRoot "$source.c") -o $object
    if ($LASTEXITCODE) { throw "Could not compile $source." }
    $object
}

$output = Join-Path $OutputDirectory 'OpenLdacProfileProbe.sys'
$linkFlags = @('/entry:FxDriverEntry', '/subsystem:native,10.0', '/filealign:4096', '/driver', '/nodefaultlib', '/dynamicbase', '/nxcompat',
    '/debug:full', '/pdbaltpath:OpenLdacProfileProbe.pdb', "/pdb:$OutputDirectory/OpenLdacProfileProbe.pdb", "/out:$output")
& $Linker @linkerOptions @linkFlags @objects "$framework/wdfdriverentry.lib" "$framework/wdfldr.lib" "$libs/ntoskrnl.lib" "$libs/bufferoverflowfastfailk.lib"
if ($LASTEXITCODE) { throw 'Could not link the profile probe.' }

$renderObject = Join-Path $OutputDirectory 'render_endpoint.obj'
$renderDriver = Join-Path $OutputDirectory 'OpenLdacRender.sys'
$renderFlags = $flags.Where({ $_ -notlike '-DNTDDI_VERSION=*' })
if ($TraceRender) { $renderFlags += '-DOPENLDAC_TRACE_RENDER=1' }
& $Zig cc @renderFlags -DNTDDI_VERSION=0x0A00000B -Wno-unused-command-line-argument -std=c++20 -fno-exceptions -fno-rtti -c "$PSScriptRoot/render_endpoint.cpp" -o $renderObject
if ($LASTEXITCODE) { throw 'Could not compile the WaveRT endpoint.' }
& $Linker @linkerOptions /entry:DriverEntry /subsystem:native,10.0 /filealign:4096 /driver:wdm /nodefaultlib /dynamicbase /nxcompat /debug:full /pdbaltpath:OpenLdacRender.pdb "/pdb:$OutputDirectory/OpenLdacRender.pdb" "/out:$renderDriver" $renderObject "$OutputDirectory/kernel_memory.obj" "$libs/portcls.lib" "$libs/ksguid.lib" "$libs/ntoskrnl.lib" "$libs/bufferoverflowfastfailk.lib"
if ($LASTEXITCODE) { throw 'Could not link the WaveRT endpoint.' }

Copy-Item -LiteralPath "$PSScriptRoot/OpenLdacProfileProbe.inf", "$PSScriptRoot/OpenLdacRender.inf", "$PSScriptRoot/read-probe.ps1" -Destination $OutputDirectory
if ($Cargo) {
    $repo = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").Path
    $target = Join-Path $repo 'target'
    & $Cargo build --manifest-path (Join-Path $repo 'Cargo.toml') --target-dir $target --locked --release -p native-profile
    if ($LASTEXITCODE) { throw 'Could not build the profile test clients.' }
    Copy-Item -LiteralPath "$target/release/profile-tone.exe", "$target/release/profile-service.exe" -Destination $OutputDirectory
    Copy-Item -LiteralPath "$PSScriptRoot/install-lab-service.ps1" -Destination $OutputDirectory
}
Get-Item -LiteralPath $output, $renderDriver
