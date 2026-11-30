[CmdletBinding()]
param([Parameter(Mandatory)][string] $Directory)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression
$root = Get-Item -LiteralPath $Directory -Force
if (-not $root.PSIsContainer -or ($root.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Choose an ordinary release directory.' }
$findings = [Collections.Generic.List[string]]::new()
$script:count = 0
$script:scannedBytes = 0L
$maximumFile = 256MB
$maximumTotal = 1GB
$pattern = '[A-Za-z]:[\\/]Users[\\/][^\\/\s"<>\x00]+|(?-i:DESKTOP-[A-Z0-9]{5,15})(?![A-Za-z0-9])|-----BEGIN (RSA |OPENSSH |EC |DSA )?PRIVATE KEY-----|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{30,}|sk-[A-Za-z0-9_-]{24,}|(AKIA|ASIA)[0-9A-Z]{16}|npm_[A-Za-z0-9]{30,}|AIza[0-9A-Za-z_-]{35}'

function Test-PackageName([string]$Name) {
    if ($Name -match '(?i)(^|[\\/])(\.env(?:\..*)?|id_rsa|id_ed25519)$|\.(pfx|p12|pem|key|pdb|obj|dmp|pcap|pcapng|btsnoop|etl)$') {
        $findings.Add('Sensitive filename or diagnostic artifact in release (name withheld).')
    }
}
function Test-PackageBytes([string]$Name, [byte[]]$Bytes, [int]$Depth) {
    Test-PackageName $Name
    $script:count++
    $script:scannedBytes += $Bytes.LongLength
    if ($Bytes.LongLength -gt $maximumFile -or $script:scannedBytes -gt $maximumTotal) { throw 'Release privacy scan exceeded its inspection size limit.' }
    foreach ($encoding in [Text.Encoding]::ASCII, [Text.Encoding]::Unicode) {
        if ($encoding.GetString($Bytes) -cmatch $pattern) {
            $findings.Add('Sensitive-looking release content (value and filename withheld).')
            break
        }
    }
    if ([IO.Path]::GetExtension($Name) -ine '.zip') { return }
    if ($Depth -ge 4) { throw 'Nested release archives exceed the inspection depth limit.' }
    $memory = [IO.MemoryStream]::new($Bytes,$false)
    $zip = $null
    try {
        $zip = [IO.Compression.ZipArchive]::new($memory,[IO.Compression.ZipArchiveMode]::Read)
        foreach ($entry in $zip.Entries) {
            if ($entry.FullName -match '(^[\\/]|:|(^|[\\/])\.\.([\\/]|$))' -or
                (($entry.ExternalAttributes -shr 16) -band 0xF000) -eq 0xA000) {
                $findings.Add('Unsafe or redirected release archive entry (name withheld).')
                continue
            }
            if (-not $entry.Name) { continue }
            if ($entry.Length -gt $maximumFile -or $script:scannedBytes + $entry.Length -gt $maximumTotal) { throw 'Release archive exceeded its inspection size limit.' }
            $stream = $entry.Open()
            $output = [IO.MemoryStream]::new()
            try {
                $buffer = [byte[]]::new(65536)
                while (($read = $stream.Read($buffer,0,$buffer.Length)) -gt 0) {
                    if ($output.Length + $read -gt $maximumFile -or $script:scannedBytes + $output.Length + $read -gt $maximumTotal) { throw 'Release archive expanded beyond its inspection size limit.' }
                    $output.Write($buffer,0,$read)
                }
                if ($output.Length -ne $entry.Length) { throw 'Release archive length is inconsistent.' }
                Test-PackageBytes $entry.FullName $output.ToArray() ($Depth+1)
            } finally { $stream.Dispose(); $output.Dispose() }
        }
    } finally { if ($zip) { $zip.Dispose() }; $memory.Dispose() }
}
foreach ($entry in Get-ChildItem -LiteralPath $root.FullName -Recurse -Force) {
    if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) {
        $findings.Add('Redirected path in release (name withheld).')
        continue
    }
    if ($entry.PSIsContainer) { continue }
    if ($entry.Length -gt $maximumFile) { throw 'Release file exceeded its inspection size limit.' }
    Test-PackageBytes $entry.Name ([IO.File]::ReadAllBytes($entry.FullName)) 0
}
if ($findings.Count) { throw (($findings | Select-Object -Unique) -join [Environment]::NewLine) }
"Scanned $script:count release files and archive entries. No matching private keys, credentials, diagnostic artifacts or personal build paths."
