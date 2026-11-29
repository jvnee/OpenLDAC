param([Parameter(Mandatory)][string]$Dll,[Parameter(Mandatory)][string]$Ffmpeg,[string]$OutputDirectory)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$Dll=(Resolve-Path -LiteralPath $Dll).Path
$Ffmpeg=(Resolve-Path -LiteralPath $Ffmpeg).Path
if(-not $OutputDirectory){$OutputDirectory=Join-Path $root ('target/sbc-fidelity-'+[guid]::NewGuid().ToString('N'))}
New-Item -ItemType Directory -Force -Path $OutputDirectory | Out-Null
$OutputDirectory=(Resolve-Path -LiteralPath $OutputDirectory).Path
if(-not ('SbcFidelity' -as [type])){Add-Type -Path (Join-Path $PSScriptRoot 'check-sbc-fidelity.cs')}
[SbcFidelity]::Run($Dll,$OutputDirectory)
foreach($file in Get-ChildItem -LiteralPath $OutputDirectory -Filter '*.sbc') {
 $pcm=[IO.Path]::ChangeExtension($file.FullName,'pcm')
 & $Ffmpeg -nostdin -hide_banner -loglevel error -err_detect explode -y -f sbc -i $file.FullName -c:a pcm_s16le -f s16le $pcm
 if($LASTEXITCODE){throw 'Independent SBC decoder rejected the fixture.'}
 [SbcFidelity]::Verify($pcm)
}
'Independent decoder: stereo tone fidelity, sample counts and channel isolation passed.'
