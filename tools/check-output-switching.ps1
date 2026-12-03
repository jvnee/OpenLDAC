$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$compiler=Join-Path $env:windir 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
$output=Join-Path $root 'target/check-output-switching.exe'
& $compiler /nologo /target:exe /platform:x64 "/out:$output" (Join-Path $root 'app/native/OutputSwitching.cs') (Join-Path $PSScriptRoot 'check-output-switching.cs')
if($LASTEXITCODE){throw 'Output switching checks could not compile.'}
& $output
if($LASTEXITCODE){throw 'Output switching checks failed.'}
