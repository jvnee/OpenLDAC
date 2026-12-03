[CmdletBinding()]
param([Parameter(Mandatory)][string] $OutputDirectory,[string] $Zig=$env:OPENLDAC_ZIG)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$revision='3f9d1980fa9c57cdfb78792f9455a7dbac50edda'
$hash='FCCA8D9B6377E41172B164DCFA95859205121EFC0B3400936A9ABB8377A8388D'
if(-not $Zig){$Zig=(Get-Command zig.exe -ErrorAction Stop).Source}
$archive=Join-Path $root 'captures/lhdc-reference/source.zip'
if(-not (Test-Path -LiteralPath $archive)) {
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $archive) | Out-Null
    Invoke-WebRequest "https://codeload.github.com/WillyBilly06/LHDC-V5-Encoder/zip/$revision" -OutFile $archive
}
if((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $hash){throw 'LHDC V5 source checksum mismatch.'}
$extract=Join-Path $root 'target/lhdc-v5-source'
New-Item -ItemType Directory -Force -Path $extract | Out-Null
Expand-Archive -LiteralPath $archive -DestinationPath $extract -Force
$source=Join-Path $extract "LHDC-V5-Encoder-$revision"
$names=@('math','arith','bitout','fft','level','header','freq','tables','workspace','process','cirbuf','api')
$sources=$names | ForEach-Object {Join-Path $source "src/lhdcv5_$_.c"}
$output=[IO.Path]::GetFullPath($OutputDirectory,$root)
New-Item -ItemType Directory -Force -Path $output | Out-Null
$oldGlobal=$env:ZIG_GLOBAL_CACHE_DIR;$oldLocal=$env:ZIG_LOCAL_CACHE_DIR
try{
    $env:ZIG_GLOBAL_CACHE_DIR=Join-Path $root 'target/zig-sony-global'
    $env:ZIG_LOCAL_CACHE_DIR=Join-Path $root 'target/zig-lhdc-local'
    & $Zig cc -target x86_64-windows-gnu -shared -O2 -s "-ffile-prefix-map=$root=." '-DLHDCV5_MAX_SAMPLE_RATE=48000' "-I$source/include" "-I$source/src" @sources (Join-Path $root 'vendor/lhdc-v5/serein_lhdc.c') -o (Join-Path $output 'serein-lhdc-v5.dll')
    if($LASTEXITCODE){throw 'LHDC V5 encoder build failed.'}
}finally{$env:ZIG_GLOBAL_CACHE_DIR=$oldGlobal;$env:ZIG_LOCAL_CACHE_DIR=$oldLocal}
Copy-Item -LiteralPath (Join-Path $source 'LICENSE') -Destination (Join-Path $output 'LHDC-V5-LICENSE.txt')
Copy-Item -LiteralPath (Join-Path $root 'vendor/lhdc-v5/NOTICE.txt') -Destination (Join-Path $output 'LHDC-V5-NOTICE.txt')
Copy-Item -LiteralPath (Join-Path $root 'vendor/lhdc-v5/README.md') -Destination (Join-Path $output 'LHDC-V5-SOURCE.txt')
Copy-Item -LiteralPath $archive -Destination (Join-Path $output 'lhdc-v5-upstream-source.zip')
Copy-Item -LiteralPath (Join-Path $root 'vendor/lhdc-v5/serein_lhdc.c') -Destination $output
Get-Item -LiteralPath (Join-Path $output 'serein-lhdc-v5.dll')
