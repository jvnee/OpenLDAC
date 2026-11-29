$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$fixture=Join-Path $root ('target/history-audit-'+[Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $fixture | Out-Null
function Invoke-Git([string[]]$Arguments) {
    $info=[Diagnostics.ProcessStartInfo]::new()
    $info.FileName=(Get-Command git.exe).Source
    $info.WorkingDirectory=$fixture
    $info.Arguments=($Arguments | ForEach-Object { '"'+$_.Replace('"','\"')+'"' }) -join ' '
    $info.UseShellExecute=$false
    $info.CreateNoWindow=$true
    $info.RedirectStandardOutput=$true
    $info.RedirectStandardError=$true
    $process=[Diagnostics.Process]::Start($info)
    try {
        $stdout=$process.StandardOutput.ReadToEndAsync()
        $stderr=$process.StandardError.ReadToEndAsync()
        $process.WaitForExit()
        [Threading.Tasks.Task]::WaitAll(@($stdout,$stderr))
        if($process.ExitCode){throw 'History fixture Git command failed.'}
    } finally { $process.Dispose() }
}
Invoke-Git @('init','-b','main')
Invoke-Git @('config','user.name','audit fixture')
Invoke-Git @('config','user.email','fixture@example.invalid')
[IO.File]::WriteAllText((Join-Path $fixture 'readme.txt'),'base')
Invoke-Git @('add','.')
Invoke-Git @('commit','-m','created fixture')
Invoke-Git @('checkout','-b','side')
[IO.File]::WriteAllText((Join-Path $fixture 'side.txt'),'side')
Invoke-Git @('add','.')
Invoke-Git @('commit','-m','added side')
Invoke-Git @('checkout','main')
[IO.File]::WriteAllText((Join-Path $fixture 'main.txt'),'main')
Invoke-Git @('add','.')
Invoke-Git @('commit','-m','added main')
Invoke-Git @('merge','side','--no-commit','--no-ff')
[IO.File]::WriteAllText((Join-Path $fixture '.env.production'),('TOKEN=ghp_'+('a'*36)))
Invoke-Git @('add','.')
Invoke-Git @('commit','-m','merged fixture')
Invoke-Git @('rm','.env.production')
Invoke-Git @('commit','-m','removed fixture secret')
$caught=$false
try { & (Join-Path $PSScriptRoot 'audit-public-source.ps1') -History -Repository $fixture }
catch {
    $message=$_.Exception.Message
    $caught=$message -match 'Historical sensitive-looking file' -and $message -match 'Historical GitHub token'
    if($message -match ('ghp_'+('a'*36))) { throw 'Audit exposed a matching value.' }
}
if(-not $caught){throw 'Audit missed a credential introduced only by a merge commit.'}
'Merge-only secret and sensitive filename detected with values withheld.'
