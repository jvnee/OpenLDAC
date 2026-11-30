$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.IO.Compression
$root=Split-Path -Parent $PSScriptRoot
$fixture=Join-Path $root ('target/release-privacy-check-'+[Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $fixture | Out-Null
$scan=Join-Path $PSScriptRoot 'check-release-privacy.ps1'
[IO.File]::WriteAllText((Join-Path $fixture 'readme.txt'),'OpenLDAC fixture')
& $scan -Directory $fixture | Out-Null
function Expect-Rejected([string]$Case) {
    $rejected=$false
    try { & $scan -Directory $fixture | Out-Null } catch { $rejected=$true }
    if(-not $rejected){throw "Release privacy scanner missed $Case."}
}
foreach($name in '.env.production','pairing.key','debug.pdb','session.btsnoop') {
    $path=Join-Path $fixture $name
    [IO.File]::WriteAllText($path,'fixture')
    Expect-Rejected $name
    [IO.File]::Delete($path)
}
$sys=Join-Path $fixture 'driver.sys'
[IO.File]::WriteAllText($sys,('C:'+'\Users'+'\private-fixture'+'\driver.pdb'))
Expect-Rejected 'driver metadata path'
[IO.File]::Delete($sys)
$archive=Join-Path $fixture 'bundle.zip'
$stream=[IO.File]::Create($archive)
$zip=[IO.Compression.ZipArchive]::new($stream,[IO.Compression.ZipArchiveMode]::Create)
try {
    $entry=$zip.CreateEntry('nested/.env')
    $writer=[IO.StreamWriter]::new($entry.Open())
    try {$writer.Write('fixture')}finally{$writer.Dispose()}
}finally{$zip.Dispose();$stream.Dispose()}
Expect-Rejected 'compressed sensitive filename'
[IO.File]::Delete($archive)
$stream=[IO.File]::Create($archive)
$zip=[IO.Compression.ZipArchive]::new($stream,[IO.Compression.ZipArchiveMode]::Create)
try {
    $entry=$zip.CreateEntry('nested/driver.sys')
    $writer=[IO.StreamWriter]::new($entry.Open())
    try {$writer.Write(('C:'+'\Users'+'\private-fixture'+'\driver.pdb'))}finally{$writer.Dispose()}
}finally{$zip.Dispose();$stream.Dispose()}
Expect-Rejected 'compressed driver metadata'
[IO.File]::Delete($archive)
& $scan -Directory $fixture | Out-Null
'Sensitive filenames, captures, driver metadata and compressed contents are rejected.'
