[CmdletBinding()]
param([Parameter(Mandatory)][string] $OutputDirectory, [string] $SourceDirectory = 'captures/ldac-reference', [string] $Zig = $env:OPENLDAC_ZIG)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$revision='eeee1a3f5f8df1282e3a6d297085885fd886737b'
if(-not $Zig){$Zig=(Get-Command zig.exe -ErrorAction Stop).Source}
$source=[IO.Path]::GetFullPath($SourceDirectory,$root)
if(-not (Test-Path -LiteralPath $source)) {
    & git clone https://android.googlesource.com/platform/external/libldac $source
    if($LASTEXITCODE){throw 'Could not fetch the Sony AOSP LDAC source.'}
    & git -C $source checkout --detach $revision
    if($LASTEXITCODE){throw 'Could not select the pinned Sony AOSP revision.'}
}
$head=& git -C $source rev-parse HEAD
if($LASTEXITCODE -or $head -ne $revision){throw 'Sony AOSP LDAC revision mismatch.'}
& git -C $source diff --quiet HEAD -- src inc LICENSE NOTICE
if($LASTEXITCODE){throw 'Sony AOSP LDAC source must be unmodified.'}
$output=[IO.Path]::GetFullPath($OutputDirectory,$root)
New-Item -ItemType Directory -Force -Path $output | Out-Null
$oldGlobal=$env:ZIG_GLOBAL_CACHE_DIR;$oldLocal=$env:ZIG_LOCAL_CACHE_DIR
try {
$env:ZIG_GLOBAL_CACHE_DIR=Join-Path $root 'target/zig-sony-global'
$env:ZIG_LOCAL_CACHE_DIR=Join-Path $root 'target/zig-sony-local'
& $Zig cc -target x86_64-windows-gnu -shared -O2 -s "-ffile-prefix-map=$root=." "-I$source/src" (Join-Path $source 'src/ldaclib.c') (Join-Path $root 'vendor/sony-ldac/serein_ldac.c') -o (Join-Path $output 'serein-sony-ldac.dll')
if($LASTEXITCODE){throw 'Sony AOSP LDAC encoder build failed.'}
}finally{$env:ZIG_GLOBAL_CACHE_DIR=$oldGlobal;$env:ZIG_LOCAL_CACHE_DIR=$oldLocal}
Copy-Item -LiteralPath (Join-Path $source 'LICENSE') -Destination (Join-Path $output 'SONY-LDAC-LICENSE.txt')
if(Test-Path -LiteralPath (Join-Path $source 'NOTICE')){Copy-Item -LiteralPath (Join-Path $source 'NOTICE') -Destination (Join-Path $output 'SONY-LDAC-NOTICE.txt')}
Copy-Item -LiteralPath (Join-Path $root 'vendor/sony-ldac/README.md') -Destination (Join-Path $output 'SONY-LDAC-SOURCE.txt')
& git -C $source archive --format=zip "--output=$(Join-Path $output 'sony-ldac-upstream-source.zip')" $revision
if($LASTEXITCODE){throw 'Could not bundle Sony AOSP source.'}
Copy-Item -LiteralPath (Join-Path $root 'vendor/sony-ldac/serein_ldac.c') -Destination $output
Get-Item -LiteralPath (Join-Path $output 'serein-sony-ldac.dll')
