[CmdletBinding()]
param([Parameter(Mandatory)][string]$OutputDirectory,[string]$Zig=$env:OPENLDAC_ZIG)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
if(-not $Zig){$Zig=(Get-Command zig.exe -ErrorAction Stop).Source}
$hash='8b73e924bd9f12ea0dd1d809e5acd6805e82dc184bc55e99f7964f6850e378ef'
$cache=Join-Path $root 'captures/fdk-aac-reference'
[void][IO.Directory]::CreateDirectory($cache)
$archive=Join-Path $cache 'fdk-aac-v2.0.3.zip'
if(-not (Test-Path -LiteralPath $archive)){
    Invoke-WebRequest 'https://codeload.github.com/mstorsjo/fdk-aac/zip/refs/tags/v2.0.3' -OutFile $archive
}
if((Get-FileHash -LiteralPath $archive).Hash -ine $hash){throw 'FDK-AAC source checksum mismatch.'}
$extract=Join-Path $cache ('build-source-'+[Guid]::NewGuid().ToString('N'))
Expand-Archive -LiteralPath $archive -DestinationPath $extract
$source=Join-Path $extract 'fdk-aac-2.0.3'
$output=[IO.Path]::GetFullPath($(if([IO.Path]::IsPathRooted($OutputDirectory)){$OutputDirectory}else{Join-Path $root $OutputDirectory}))
[void][IO.Directory]::CreateDirectory($output)
$libraries=Get-ChildItem -LiteralPath $source -Directory -Filter 'lib*'
$files=@($libraries|ForEach-Object {Get-ChildItem -LiteralPath (Join-Path $_.FullName 'src') -Filter '*.cpp' -File|Select-Object -ExpandProperty FullName})
if($files.Count -lt 100){throw 'FDK-AAC source layout changed.'}
$includes=@($libraries|ForEach-Object {'-I'+(Join-Path $_.FullName 'include')})
$arguments=@('-target','x86_64-windows-gnu','-shared','-O2','-s','-fno-exceptions','-fno-rtti','-Wno-error=date-time',"-ffile-prefix-map=$root=.")+$includes+$files+@((Join-Path $root 'vendor/fdk-aac/serein-aac.cpp'),'-o',(Join-Path $output 'serein-aac.dll'))
$response=Join-Path $extract 'aac-build.rsp'
$arguments|ForEach-Object {'"'+$_.Replace('\','/').Replace('"','\"')+'"'}|Set-Content -LiteralPath $response -Encoding ASCII
$oldGlobal=$env:ZIG_GLOBAL_CACHE_DIR;$oldLocal=$env:ZIG_LOCAL_CACHE_DIR;$oldEpoch=$env:SOURCE_DATE_EPOCH
try {
    $env:ZIG_GLOBAL_CACHE_DIR=Join-Path $root 'captures/zig-global-cache'
    $env:ZIG_LOCAL_CACHE_DIR=Join-Path $root 'captures/zig-local-cache'
    $env:SOURCE_DATE_EPOCH='0'
    & $Zig c++ ('@'+$response)
    if($LASTEXITCODE){throw 'FDK-AAC encoder build failed.'}
}finally{$env:ZIG_GLOBAL_CACHE_DIR=$oldGlobal;$env:ZIG_LOCAL_CACHE_DIR=$oldLocal;$env:SOURCE_DATE_EPOCH=$oldEpoch}
# Ship the complete unmodified upstream source and our separate adapter.
$bundle=Join-Path $output 'aac-source'
[void][IO.Directory]::CreateDirectory($bundle)
Copy-Item -LiteralPath $archive -Destination $bundle -Force
foreach($name in 'serein-aac.cpp','NOTICE','README.md'){
    Copy-Item -LiteralPath (Join-Path $root ('vendor/fdk-aac/'+$name)) -Destination $bundle -Force
}
Copy-Item -LiteralPath (Join-Path $root 'vendor/fdk-aac/NOTICE') -Destination (Join-Path $output 'AAC-LICENSE.txt') -Force
Get-Item -LiteralPath (Join-Path $output 'serein-aac.dll')
