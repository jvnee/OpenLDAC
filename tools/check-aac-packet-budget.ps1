[CmdletBinding()]
param([Parameter(Mandatory)][string]$Dll,[Parameter(Mandatory)][string]$Ffmpeg,[string]$Cargo)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$dllPath=(Resolve-Path -LiteralPath $Dll).Path
$decoder=(Resolve-Path -LiteralPath $Ffmpeg).Path
if(-not $Cargo){
    $env:RUSTUP_HOME=Join-Path $root '.toolchain/rustup'
    $env:CARGO_HOME=Join-Path $root '.toolchain/cargo'
    $Cargo=Join-Path $env:CARGO_HOME 'bin/cargo.exe'
}
$output=Join-Path $root ('target/aac-packet-budget-'+[Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($output)
Push-Location $root
try {
    & $Cargo build --locked -p audio-io --example aac-packet-check
    if($LASTEXITCODE){throw 'AAC packet fixture build failed.'}
    Copy-Item -LiteralPath (Join-Path $root 'target/debug/examples/aac-packet-check.exe') -Destination $output
    Copy-Item -LiteralPath $dllPath -Destination (Join-Path $output 'serein-aac.dll')
    & (Join-Path $output 'aac-packet-check.exe') $output
    if($LASTEXITCODE){throw 'AAC packet budget check failed.'}
    $count=0
    foreach($file in Get-ChildItem -LiteralPath $output -File|Where-Object Extension -In '.aac','.loas'){
        $pcm=Join-Path $output 'decoded.pcm'
        & $decoder -nostdin -hide_banner -v error -xerror -y -i $file.FullName -c:a pcm_s16le -f s16le $pcm
        if($LASTEXITCODE){throw 'Independent AAC decoding failed.'}
        $frames=[int](Get-Content -LiteralPath ([IO.Path]::ChangeExtension($file.FullName,'frames')))
        if($frames -lt 1190 -or (Get-Item -LiteralPath $pcm).Length -ne $frames*1024*4){throw 'AAC decoded sample count differs from encoded frame count.'}
        $count++
    }
    "Independent decoding passed for $count AAC fixtures. Every frame fits one media packet. No Bluetooth or audio output was used."
}finally{Pop-Location}
