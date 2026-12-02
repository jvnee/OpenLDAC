[CmdletBinding()]
param([Parameter(Mandatory)][string]$Dll,[Parameter(Mandatory)][string]$Ffmpeg,[string]$Cargo)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$encoder=(Resolve-Path -LiteralPath $Dll).Path
$decoder=(Resolve-Path -LiteralPath $Ffmpeg).Path
if(-not $Cargo){
    $env:RUSTUP_HOME=Join-Path $root '.toolchain/rustup'
    $env:CARGO_HOME=Join-Path $root '.toolchain/cargo'
    $Cargo=Join-Path $env:CARGO_HOME 'bin/cargo.exe'
}
$output=Join-Path $root ('target/aptx-fidelity-'+[Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($output)
if(-not ('AptxFidelity' -as [type])){
    Add-Type -TypeDefinition @'
using System;
using System.IO;
public static class AptxFidelity {
    public static void Verify(string path) {
        byte[] pcm=File.ReadAllBytes(path);
        if(pcm.Length!=96000*4)throw new Exception("Incorrect decoded aptX sample count.");
        for(int channel=0;channel<2;channel++) {
            double sine=0,cosine=0,power=0,otherSine=0,otherCosine=0;
            double frequency=channel==0?440:880,other=channel==0?880:440;
            const int count=48000;
            for(int i=24000;i<24000+count;i++) {
                double sample=BitConverter.ToInt16(pcm,i*4+channel*2)/32768.0,t=i/48000.0;
                sine+=sample*Math.Sin(2*Math.PI*frequency*t);
                cosine+=sample*Math.Cos(2*Math.PI*frequency*t);
                otherSine+=sample*Math.Sin(2*Math.PI*other*t);
                otherCosine+=sample*Math.Cos(2*Math.PI*other*t);
                power+=sample*sample;
            }
            double tone=sine*sine+cosine*cosine;
            double amplitude=2*Math.Sqrt(tone)/count;
            double fraction=2*tone/(count*power);
            double leakage=Math.Sqrt((otherSine*otherSine+otherCosine*otherCosine)/tone);
            if(double.IsNaN(fraction)||amplitude<0.09||amplitude>0.11||fraction<0.95||leakage>0.03)
                throw new Exception("aptX tone level, fidelity or channel isolation failed.");
        }
    }
}
'@
}
Push-Location $root
try {
    & $Cargo build --locked -p audio-io --example aptx-check
    if($LASTEXITCODE){throw 'aptX fixture build failed.'}
    # Use an isolated directory: loading a test DLL cannot replace another tool's library.
    Copy-Item -LiteralPath (Join-Path $root 'target/debug/examples/aptx-check.exe') -Destination $output
    Copy-Item -LiteralPath $encoder -Destination (Join-Path $output 'openldac-aptx.dll')
    & (Join-Path $output 'aptx-check.exe') $output
    if($LASTEXITCODE){throw 'aptX fixture generation failed.'}
    foreach($format in @(@('aptx','classic.aptx'),@('aptx_hd','hd.aptxhd'))){
        $pcm=Join-Path $output ($format[0]+'.pcm')
        & $decoder -nostdin -hide_banner -v error -xerror -y -f $format[0] -ar 48000 -i (Join-Path $output $format[1]) -acodec pcm_s16le -f s16le $pcm
        if($LASTEXITCODE){throw 'Independent aptX decoding failed.'}
        [AptxFidelity]::Verify($pcm)
    }
    'Independent aptX and aptX HD decoding passed: exact sample counts, tone levels and channel isolation. No audio device was used.'
} finally {Pop-Location}
