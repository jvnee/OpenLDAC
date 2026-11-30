[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Source,
    [Parameter(Mandatory)][string]$Destination
)
$ErrorActionPreference='Stop'
$sourcePath=(Resolve-Path -LiteralPath $Source).Path
$outputPath=[IO.Path]::GetFullPath($Destination,$PWD.ProviderPath)
if($sourcePath -ieq $outputPath){throw 'Write a separate unsigned driver copy before signing.'}
$bytes=[IO.File]::ReadAllBytes($sourcePath)
function Read-U16([int]$Offset){[BitConverter]::ToUInt16($bytes,$Offset)}
function Read-U32([int]$Offset){[BitConverter]::ToUInt32($bytes,$Offset)}
if($bytes.Length -lt 256 -or (Read-U16 0) -ne 0x5a4d){throw 'Expected a PE driver.'}
$pe=[int](Read-U32 0x3c)
if($pe -lt 0 -or $pe+24 -gt $bytes.Length -or (Read-U32 $pe) -ne 0x4550){throw 'Invalid PE header.'}
$sections=Read-U16 ($pe+6)
$optional=$pe+24
$optionalSize=Read-U16 ($pe+20)
if((Read-U16 $optional) -ne 0x20b -or $optionalSize -lt 168){throw 'Expected an x64 PE image.'}
$sectionTable=$optional+$optionalSize
$executable=[Collections.Generic.List[object]]::new()
function File-Offset([uint32]$Rva) {
    for($i=0;$i -lt $sections;$i++){
        $header=$sectionTable+$i*40
        if($header+40 -gt $bytes.Length){throw 'Invalid PE section table.'}
        $virtual=Read-U32 ($header+12)
        $size=Read-U32 ($header+16)
        $raw=Read-U32 ($header+20)
        if($Rva -ge $virtual -and [uint64]$Rva -lt [uint64]$virtual+$size){
            return [int]([uint64]$raw+$Rva-$virtual)
        }
    }
    throw 'Debug directory is outside file-backed sections.'
}
for($i=0;$i -lt $sections;$i++){
    $header=$sectionTable+$i*40
    if($header+40 -gt $bytes.Length){throw 'Invalid section table.'}
    if((Read-U32 ($header+36)) -band 0x20000000){
        $start=[int](Read-U32 ($header+20)); $length=[int](Read-U32 ($header+16))
        if($start -lt 0 -or $length -lt 0 -or [long]$start+$length -gt $bytes.Length){throw 'Invalid executable section.'}
        $copy=[byte[]]::new($length)
        [Array]::Copy($bytes,$start,$copy,0,$length)
        $executable.Add(@{Start=$start;Bytes=$copy})
    }
}
$debugRva=Read-U32 ($optional+160)
$debugSize=Read-U32 ($optional+164)
if($debugRva -eq 0 -or $debugSize -eq 0 -or $debugSize%28){throw 'Expected CodeView debug metadata.'}
$debug=File-Offset $debugRva
if([long]$debug+$debugSize -gt $bytes.Length){throw 'Invalid debug directory.'}
$changed=0
for($offset=$debug;$offset -lt $debug+$debugSize;$offset+=28){
    if((Read-U32 ($offset+12)) -ne 2){continue}
    $size=[int](Read-U32 ($offset+16)); $start=[int](Read-U32 ($offset+24))
    if($size -lt 25 -or $start -lt 0 -or [long]$start+$size -gt $bytes.Length){throw 'Invalid CodeView record.'}
    if([Text.Encoding]::ASCII.GetString($bytes,$start,4) -ne 'RSDS'){throw 'Unsupported CodeView format.'}
    foreach($section in $executable){
        if($start -lt $section.Start+$section.Bytes.Length -and $start+$size -gt $section.Start){throw 'Debug metadata overlaps executable code.'}
    }
    $old=[Text.Encoding]::UTF8.GetString($bytes,$start+24,$size-24).Split([char]0)[0]
    $name=[IO.Path]::GetFileName($old)
    if($name -notmatch '^OpenLdac(?:ProfileProbe|Render)\.pdb$'){throw 'Unexpected debug symbol basename.'}
    $replacement=[Text.Encoding]::ASCII.GetBytes($name)
    if($replacement.Length -ge $size-24){continue}
    [Array]::Clear($bytes,$start+24,$size-24)
    [Array]::Copy($replacement,0,$bytes,$start+24,$replacement.Length)
    $changed++
}
$text=[Text.Encoding]::ASCII.GetString($bytes)
foreach($match in [regex]::Matches($text,'[A-Za-z]:[\\/]Users[\\/][^\x00\r\n]+')){
    foreach($section in $executable){
        if($match.Index -lt $section.Start+$section.Bytes.Length -and $match.Index+$match.Length -gt $section.Start){throw 'A build path overlaps executable code.'}
    }
    $name=[IO.Path]::GetFileName($match.Value)
    if($name -notmatch '^[A-Za-z0-9_.-]+\.(c|h|cpp|pdb)$'){throw 'Unexpected source metadata path.'}
    $replacement=[Text.Encoding]::ASCII.GetBytes($name)
    [Array]::Clear($bytes,$match.Index,$match.Length)
    [Array]::Copy($replacement,0,$bytes,$match.Index,$replacement.Length)
    $changed++
}
if(-not $changed){throw 'No private build path was replaced.'}
foreach($section in $executable){
    for($i=0;$i -lt $section.Bytes.Length;$i++){
        if($bytes[$section.Start+$i] -ne $section.Bytes[$i]){throw 'Executable code changed during metadata cleanup.'}
    }
}
[IO.File]::WriteAllBytes($outputPath,$bytes)
'Build paths reduced to basenames. Executable sections are unchanged. Sign this copy before packaging.'
