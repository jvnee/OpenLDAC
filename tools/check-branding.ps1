$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
foreach($relative in @('README.md')+@(Get-ChildItem (Join-Path $root 'docs/assets') -Filter '*.svg' | ForEach-Object {'docs/assets/'+$_.Name})) {
    $text=[IO.File]::ReadAllText((Join-Path $root $relative))
    if($text -match '(?i)openldac'){throw "Old public branding remains in $relative."}
}
foreach($relative in 'app/Main.xaml','app/native/Setup.xaml') {
    [xml]$view=[IO.File]::ReadAllText((Join-Path $root $relative))
    if($view.DocumentElement.Title -cne 'serein'){throw "Unexpected window title in $relative."}
    if($view.OuterXml -match '(?i)openldac'){throw "Old interface branding remains in $relative."}
}
foreach($relative in 'app/serein.ico','app/serein.manifest','docs/assets/serein-playback.png') {
    if(-not (Test-Path -LiteralPath (Join-Path $root $relative))){throw "Missing renamed asset: $relative."}
}
$client=[IO.File]::ReadAllText((Join-Path $root 'app/native/PlaybackControl.cs'))
$device=[IO.File]::ReadAllText((Join-Path $root 'app/native/DeviceSetup.cs'))
$installer=[IO.File]::ReadAllText((Join-Path $root 'app/native/Setup.ps1'))
$tray=[IO.File]::ReadAllText((Join-Path $root 'app/native/DesktopCompanion.cs'))
if(-not $client.Contains('OpenLDAC.Playback.v4') -or -not $client.Contains('OpenLDACNativeLab') -or
    -not $device.Contains('ROOT\\OPENLDACRENDER') -or -not $installer.Contains("'OpenLDACNativeLab'")) {
    throw 'The rename changed an installed playback compatibility contract.'
}
if(-not $tray.Contains('https://api.github.com/repos/jvnee/serein/releases/latest')){throw 'Update checks still target the old repository.'}
foreach($name in 'serein','OpenLDAC') {
    if(('Headphones ('+$name+' Audio)') -notmatch ' \((serein|OpenLDAC) Audio\)$'){throw 'An installed audio display name is no longer recognized.'}
}
'Public names, showcase assets, update URL and installed playback compatibility checks passed.'
