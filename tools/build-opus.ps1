[CmdletBinding()]
param([Parameter(Mandatory)][string] $OutputDirectory, [string] $Zig = $env:OPENLDAC_ZIG)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $Zig) { $Zig = (Get-Command zig.exe -ErrorAction Stop).Source }
$version = '1.6.1'
$hash = '6ffcb593207be92584df15b32466ed64bbec99109f007c82205f0194572411a1'
$cache = Join-Path $root 'captures'
$archive = Join-Path $cache "opus-$version.tar.gz"
New-Item -ItemType Directory -Force -Path $cache | Out-Null
if (-not (Test-Path -LiteralPath $archive)) {
    Invoke-WebRequest "https://downloads.xiph.org/releases/opus/opus-$version.tar.gz" -OutFile $archive
}
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $hash) { throw 'Opus source checksum mismatch.' }
& tar -xzf $archive -C $cache
if ($LASTEXITCODE) { throw 'Could not extract the verified Opus source.' }
$source = Join-Path $cache "opus-$version"
$output = [IO.Path]::GetFullPath($(if ([IO.Path]::IsPathRooted($OutputDirectory)) { $OutputDirectory } else { Join-Path $root $OutputDirectory }))
New-Item -ItemType Directory -Force -Path $output | Out-Null
$sources = @()
foreach ($entry in @(@('opus_sources.mk','OPUS_SOURCES'), @('opus_sources.mk','OPUS_SOURCES_FLOAT'),
                    @('celt_sources.mk','CELT_SOURCES'), @('silk_sources.mk','SILK_SOURCES'),
                    @('silk_sources.mk','SILK_SOURCES_FLOAT'))) {
    $text = Get-Content -LiteralPath (Join-Path $source $entry[0]) -Raw
    $match = [regex]::Match($text, '(?ms)^' + $entry[1] + ' = \\\r?\n(?<files>.*?)(?:\r?\n\r?\n|\z)')
    if (-not $match.Success) { throw "Missing Opus source list: $($entry[1])" }
    foreach ($file in ($match.Groups['files'].Value -replace '\\','' -split '\s+' | Where-Object { $_ })) {
        if ($file -notmatch '^[a-zA-Z0-9_/.-]+\.c$' -or $file -match '\.\.') { throw 'Unexpected Opus source path.' }
        $sources += Join-Path $source $file
    }
}
$includes = @('', 'include', 'celt', 'silk', 'silk/float') | ForEach-Object { '-I' + (Join-Path $source $_) }
& $Zig cc -target x86_64-windows-gnu -shared -O2 -s -DOPUS_BUILD -DDLL_EXPORT -DUSE_ALLOCA '-DPACKAGE_VERSION="1.6.1"' @includes @sources (Join-Path $root 'vendor/opus/openldac.c') -o (Join-Path $output 'openldac-opus.dll')
if ($LASTEXITCODE) { throw 'Opus encoder build failed.' }
Copy-Item -LiteralPath (Join-Path $source 'COPYING') -Destination (Join-Path $output 'LICENSE-opus.txt')
Get-Item -LiteralPath (Join-Path $output 'openldac-opus.dll')
