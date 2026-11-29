[CmdletBinding()]
param([Parameter(Mandatory)][string] $Directory)
$ErrorActionPreference = 'Stop'
$root = Get-Item -LiteralPath $Directory
if (-not $root.PSIsContainer) { throw 'Choose a release directory.' }
$findings = @()
$count = 0
foreach ($file in Get-ChildItem -LiteralPath $root.FullName -Recurse -File) {
    if ($file.Extension -eq '.pdb') { $findings += "Debug symbol file: $($file.Name)"; continue }
    if ($file.Extension -notin @('.exe','.dll','.md','.txt','.ps1','.cs','.json')) { continue }
    $count++
    $bytes = [IO.File]::ReadAllBytes($file.FullName)
    foreach ($text in @([Text.Encoding]::ASCII.GetString($bytes), [Text.Encoding]::Unicode.GetString($bytes))) {
        if ($text -match '[A-Za-z]:[\\/]Users[\\/][^\\/\s"<>\x00]+|(?-i:DESKTOP-[A-Z0-9]{5,15})(?![A-Za-z0-9])|-----BEGIN (RSA |OPENSSH |EC |DSA )?PRIVATE KEY-----|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{30,}|sk-[A-Za-z0-9_-]{24,}') {
            $findings += "Sensitive-looking data in $($file.Name) (value withheld)"
            break
        }
    }
}
if ($findings.Count) { throw ($findings -join [Environment]::NewLine) }
"Scanned $count release files. No matching private keys, credentials, machine names, or personal build paths."
