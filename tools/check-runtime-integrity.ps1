$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$fixture=Join-Path $root ('target/runtime-integrity-'+[Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $fixture | Out-Null
$manifest=Join-Path $fixture 'runtime-hashes.txt'
$lines=foreach($name in 'Session.ps1','BarrotBinding.cs','openldac-engine.exe','openldac-sbc.dll','serein-lhdc-v5.dll'){
    $file=Join-Path $fixture $name
    [IO.File]::WriteAllText($file,'verified fixture')
    $name+' '+(Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
}
$lines | Set-Content -LiteralPath $manifest -Encoding ASCII
$exe=Join-Path $fixture 'check.exe'
$compiler=Join-Path $env:windir 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
& $compiler /nologo /target:exe "/out:$exe" "/resource:$manifest,runtime-hashes.txt" (Join-Path $root 'app/PlaybackRuntime.cs') (Join-Path $PSScriptRoot 'check-runtime-integrity.cs')
if($LASTEXITCODE){throw 'Integrity check compilation failed.'}
& $exe $fixture
if($LASTEXITCODE){throw 'Runtime integrity regression failed.'}
