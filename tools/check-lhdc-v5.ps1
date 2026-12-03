[CmdletBinding()]
param([Parameter(Mandatory)][string]$DecoderDirectory,[string]$Zig=$env:OPENLDAC_ZIG)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
if(-not $Zig){$Zig=(Get-Command zig.exe -ErrorAction Stop).Source}
$decoder=(Resolve-Path -LiteralPath $DecoderDirectory).Path
$source=Join-Path $root 'target/lhdc-v5-source/LHDC-V5-Encoder-3f9d1980fa9c57cdfb78792f9455a7dbac50edda'
if(-not(Test-Path -LiteralPath $source)){throw 'Build the pinned LHDC V5 encoder first.'}
$output=Join-Path $root 'target/codec-acceptance/check-lhdc-v5.exe'
$sources=@(Get-ChildItem -LiteralPath (Join-Path $source 'src') -Filter '*.c' -File|Select-Object -ExpandProperty FullName)
$sources+=@('lhdc_bit_reader.c','lhdc_dec.c','lhdc_diag_config.c','lhdc_entropy_dec.c','lhdc_imdct.c','lhdc_sns_synth.c','lhdc_tables.c')|ForEach-Object {Join-Path $decoder $_}
$oldGlobal=$env:ZIG_GLOBAL_CACHE_DIR;$oldLocal=$env:ZIG_LOCAL_CACHE_DIR
try{
    $env:ZIG_GLOBAL_CACHE_DIR=Join-Path $root 'target/zig-sony-global'
    $env:ZIG_LOCAL_CACHE_DIR=Join-Path $root 'target/zig-lhdc-check'
    & $Zig cc -O2 -DLHDC_HOST_BUILD -DLHDCV5_MAX_SAMPLE_RATE=48000 "-I$source/include" "-I$source/src" "-I$decoder" @sources (Join-Path $root 'tools/check-lhdc-v5.c') -o $output
    if($LASTEXITCODE){throw 'LHDC V5 independent decoder fixture could not compile.'}
    & $output
    if($LASTEXITCODE){throw 'LHDC V5 independent decode check failed.'}
}finally{$env:ZIG_GLOBAL_CACHE_DIR=$oldGlobal;$env:ZIG_LOCAL_CACHE_DIR=$oldLocal}
