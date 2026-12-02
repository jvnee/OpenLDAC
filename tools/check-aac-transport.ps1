[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Ffmpeg,
    [string]$Cargo,
    [ValidateRange(100,3000)][int]$Blocks=1200
)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$decoder=(Resolve-Path -LiteralPath $Ffmpeg).Path
if(-not $Cargo){$Cargo=(Get-Command cargo.exe -ErrorAction SilentlyContinue).Source}
if(-not $Cargo){
    $env:RUSTUP_HOME=Join-Path $root '.toolchain/rustup'
    $env:CARGO_HOME=Join-Path $root '.toolchain/cargo'
    $Cargo=Join-Path $env:CARGO_HOME 'bin/cargo.exe'
}
$output=Join-Path $root ('target/aac-transport-'+[Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($output)
$results=[Collections.Generic.List[object]]::new()
Push-Location $root
try {
    foreach($signal in 'tone','complex'){
        $fixtures=Join-Path $output $signal
        $arguments=@('run','--locked','-p','audio-io','--example','aac-check','--',$fixtures,$Blocks)
        if($signal -eq 'complex'){$arguments+='complex'}
        & $Cargo @arguments
        if($LASTEXITCODE){throw 'AAC fixture generation failed.'}
        $files=@(Get-ChildItem -LiteralPath $fixtures -Filter '*.loas')
        if($files.Count -eq 0){throw 'The Windows encoder produced no fixtures.'}
        foreach($file in $files){
            $bitrate=($file.BaseName -split '-')[0]
            $data=[IO.File]::ReadAllBytes((Join-Path $fixtures ($bitrate+'.aac')))
            $frames=0;$offset=0
            while($offset+7 -le $data.Length){
                if($data[$offset] -ne 255 -or ($data[$offset+1] -band 0xF6) -ne 0xF0){throw 'Invalid ADTS fixture header.'}
                $length=(([int]$data[$offset+3] -band 3) -shl 11) -bor ([int]$data[$offset+4] -shl 3) -bor ([int]$data[$offset+5] -shr 5)
                if($length -le 7 -or $offset+$length -gt $data.Length){throw 'Invalid ADTS fixture length.'}
                $offset+=$length;$frames++
            }
            if($offset -ne $data.Length){throw 'Trailing incomplete AAC fixture.'}
            $pcm=Join-Path $output 'decoded.pcm'
            & $decoder -hide_banner -v error -xerror -y -i $file.FullName -acodec pcm_s16le -f s16le $pcm
            if($LASTEXITCODE){throw 'Independent AAC transport decoding failed.'}
            if((Get-Item -LiteralPath $pcm).Length -ne $frames*1024*4){throw 'AAC transport lost or duplicated decoded samples.'}
            $results.Add([ordered]@{Signal=$signal;Fixture=$file.Name;Frames=$frames;DecodedStereoSamples=$frames*1024})
        }
    }
    $results|ConvertTo-Json|Set-Content (Join-Path $output 'results.json')
    "Independent AAC decoding and exact sample counts passed for $($results.Count) fixtures. No audio device or driver was used."
}finally{Pop-Location}
