$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$fixture=Join-Path $root ('target/adapter-bond-check-'+[Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $fixture | Out-Null
$framework=Join-Path $env:windir 'Microsoft.NET/Framework64/v4.0.30319'
$refs=@('System.Xaml','System.Management','System.Web.Extensions') | ForEach-Object { "/reference:$framework/$_.dll" }
$refs+=@('WindowsBase','PresentationCore','PresentationFramework') | ForEach-Object { "/reference:$framework/WPF/$_.dll" }
$sources=@('OpenLdac.cs','PlaybackRuntime.cs','WindowsBluetooth.cs','HeadphoneBattery.cs','branding/BrandMotion.cs','BitpoolInteraction.cs') | ForEach-Object { Join-Path $root "app/$_" }
$exe=Join-Path $fixture 'check.exe'
& (Join-Path $framework 'csc.exe') /nologo /target:exe /main:AdapterBondCheck "/out:$exe" @refs @sources (Join-Path $PSScriptRoot 'check-adapter-bonds.cs')
if($LASTEXITCODE){throw 'Bond check compilation failed.'}
& $exe $fixture
if($LASTEXITCODE){throw 'Adapter bond regression failed.'}
