[CmdletBinding()]
param([string] $OutputDirectory = 'target/serein', [switch] $IncludeOpus, [switch] $IncludeLhdc)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$bundle = if ([IO.Path]::IsPathRooted($OutputDirectory)) { $OutputDirectory } else { Join-Path $root $OutputDirectory }
New-Item -ItemType Directory -Path $bundle -Force | Out-Null
if (-not $IncludeOpus -and (Test-Path -LiteralPath (Join-Path $bundle 'openldac-opus.dll'))) {
    throw 'This output contains Opus from an earlier build. Use a fresh output directory or request IncludeOpus.'
}
if(-not $IncludeLhdc -and (Test-Path -LiteralPath (Join-Path $bundle 'serein-lhdc-v5.dll'))){throw 'Use a fresh output directory or request IncludeLhdc.'}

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
    & (Join-Path $root 'tools/build-release-engine.ps1') -Engine usb -Cargo $cargoPath
    if ($LASTEXITCODE) { throw 'The serein engine build failed.' }
} finally { Pop-Location }

$zig = if ($env:OPENLDAC_ZIG) { $env:OPENLDAC_ZIG } else { (Get-Command zig.exe -ErrorAction SilentlyContinue).Source }
if ($zig) {
    $sbc = Join-Path $root 'vendor/sbc'
    & $zig cc -target x86_64-windows-gnu -shared -O2 -s "-I$sbc" "$sbc/openldac.c" "$sbc/sbc.c" "$sbc/bits.c" -o "$bundle/openldac-sbc.dll"
    if ($LASTEXITCODE) { throw 'The SBC encoder build failed.' }
    Copy-Item -LiteralPath "$sbc/LICENSE" -Destination "$bundle/LICENSE-sbc.txt"
    $aptx = Join-Path $root 'vendor/aptx'
    & $zig cc -target x86_64-windows-gnu -shared -O2 -s "-I$aptx" "$aptx/freeaptx.c" "$aptx/exports.def" -o "$bundle/openldac-aptx.dll"
    if ($LASTEXITCODE) { throw 'The aptX encoder build failed.' }
    $aptxSource = Join-Path $bundle 'source/aptx'
    New-Item -ItemType Directory -Path $aptxSource -Force | Out-Null
    Copy-Item -LiteralPath "$aptx/COPYING", "$aptx/README.md", "$aptx/freeaptx.c", "$aptx/freeaptx.h", "$aptx/exports.def" -Destination $aptxSource
    if ($IncludeOpus) { & (Join-Path $root 'tools/build-opus.ps1') -OutputDirectory $bundle -Zig $zig }
    if ($IncludeLhdc) { & (Join-Path $root 'tools/build-lhdc-v5.ps1') -OutputDirectory $bundle -Zig $zig }
} else {
    if ($IncludeLhdc) { throw 'Zig is required for the LHDC V5 build.' }
    if ($IncludeOpus) { throw 'Zig is required for the Opus build.' }
    foreach ($name in 'openldac-sbc.dll','openldac-aptx.dll','openldac-opus.dll') {
        if (Test-Path -LiteralPath (Join-Path $bundle $name)) {
            throw 'This output contains codec DLLs that cannot be rebuilt without Zig. Select a fresh output directory or configure OPENLDAC_ZIG.'
        }
    }
    Write-Warning 'Install Zig to build the optional SBC and aptX encoders.'
}

$framework = Join-Path $env:windir 'Microsoft.NET/Framework64/v4.0.30319'
$compiler = Join-Path $framework 'csc.exe'
$references = @('System.Xaml.dll', 'System.Management.dll', 'System.Web.Extensions.dll') | ForEach-Object { "/reference:$(Join-Path $framework $_)" }
$references += @('WindowsBase.dll', 'PresentationCore.dll', 'PresentationFramework.dll') | ForEach-Object { "/reference:$(Join-Path $framework "WPF/$_")" }
$output = Join-Path $bundle 'serein.exe'
$xaml = Join-Path $PSScriptRoot 'Main.xaml'
$source = Join-Path $PSScriptRoot 'OpenLdac.cs'
$bluetooth = Join-Path $PSScriptRoot 'WindowsBluetooth.cs'
$playbackRuntime = Join-Path $PSScriptRoot 'PlaybackRuntime.cs'
$installer = Join-Path $PSScriptRoot 'InstallRuntime.ps1'
$startup = Join-Path $PSScriptRoot 'ConfigureStartup.ps1'
$manifest = Join-Path $PSScriptRoot 'serein.manifest'
$icon = Join-Path $PSScriptRoot 'serein.ico'
$backgroundSource = Join-Path $PSScriptRoot 'BackgroundPlayback.cs'
$background = Join-Path $bundle 'OpenLDACBackground.exe'
& $compiler /nologo /target:winexe /platform:x64 /optimize+ "/out:$background" $backgroundSource
if ($LASTEXITCODE) { throw 'The serein background launcher build failed.' }
Copy-Item -LiteralPath "$root/target/release/examples/probe-winusb.exe" -Destination "$bundle/openldac-engine.exe"
Copy-Item -LiteralPath "$PSScriptRoot/Session.ps1", "$PSScriptRoot/BarrotBinding.cs" -Destination $bundle
$runtimeHashes = Join-Path $bundle 'runtime-hashes.txt'
$runtimeFiles = @('Session.ps1','BarrotBinding.cs','OpenLDACBackground.exe','openldac-engine.exe','openldac-sbc.dll','openldac-aptx.dll','openldac-opus.dll','serein-lhdc-v5.dll')
$runtimeFiles | ForEach-Object {
    $file = Join-Path $bundle $_
    if (Test-Path -LiteralPath $file) { $_ + ' ' + (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash }
} | Set-Content -LiteralPath $runtimeHashes -Encoding ASCII
& $compiler /nologo /target:winexe /platform:x64 /optimize+ @references "/out:$output" "/resource:$xaml,Main.xaml" "/resource:$icon,serein.ico" "/resource:$installer,InstallRuntime.ps1" "/resource:$startup,ConfigureStartup.ps1" "/resource:$runtimeHashes,runtime-hashes.txt" "/win32icon:$icon" "/win32manifest:$manifest" $source $bluetooth (Join-Path $PSScriptRoot 'HeadphoneBattery.cs') $playbackRuntime (Join-Path $PSScriptRoot 'branding/BrandMotion.cs') (Join-Path $PSScriptRoot 'BitpoolInteraction.cs')
if ($LASTEXITCODE) { throw 'The serein app build failed.' }
foreach($name in 'openldac.lib','freeaptx.lib','opus.lib','lhdcv5_math.lib'){
    $importLibrary=Join-Path $bundle $name
    if(Test-Path -LiteralPath $importLibrary -PathType Leaf){Remove-Item -LiteralPath $importLibrary -Force}
}
Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination $bundle -Force
Copy-Item -LiteralPath (Join-Path $root 'release/THIRD_PARTY_NOTICES.txt') -Destination $bundle -Force
Get-Item -LiteralPath "$bundle/serein.exe"
