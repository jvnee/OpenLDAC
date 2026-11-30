$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$fixture = Join-Path $root ('target/background-stop-' + [Guid]::NewGuid().ToString('N'))
$runtime = Join-Path $fixture ('runtime-' + ('a' * 32))
[IO.Directory]::CreateDirectory($runtime) | Out-Null
$compiler = Join-Path $env:windir 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
$worker = Join-Path $fixture 'worker.exe'
$capture = Join-Path $fixture 'arguments.txt'
$workerSource = Join-Path $fixture 'Worker.cs'
$captureLiteral = '"' + $capture.Replace('\','\\').Replace('"','\"') + '"'
[IO.File]::WriteAllText($workerSource, ('using System; using System.IO; class Worker { static void Main(string[] args) { File.WriteAllLines(' + $captureLiteral + ', args); } }'))
& $compiler /nologo /target:exe "/out:$worker" $workerSource
if ($LASTEXITCODE) { throw 'Background fixture worker compilation failed.' }
$launcherSource = Get-Content -LiteralPath (Join-Path $root 'app/BackgroundPlayback.cs') -Raw
# Only redirect standard OS paths into the fixture. The production launcher and
# process/argument handling execute unchanged, without running playback or setup.
$fixtureLiteral = '"' + $fixture.Replace('\','\\').Replace('"','\"') + '"'
$workerLiteral = '"' + $worker.Replace('\','\\').Replace('"','\"') + '"'
$launcherSource = $launcherSource.Replace('Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), "OpenLDAC"', $fixtureLiteral + ', ""')
$launcherSource = $launcherSource.Replace('Path.Combine(Environment.SystemDirectory, @"WindowsPowerShell\v1.0\powershell.exe")', $workerLiteral)
$sourcePath = Join-Path $fixture 'BackgroundPlayback.cs'
[IO.File]::WriteAllText($sourcePath, $launcherSource)
$launcher = Join-Path $runtime 'launcher.exe'
& $compiler /nologo /target:exe "/out:$launcher" $sourcePath
if ($LASTEXITCODE) { throw 'Background launcher compilation failed.' }
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
& $launcher 'USB\VID_33FA&PID_0010\FIXTURE' ('b' * 32) ('c' * 12) '990' $sid
if ($LASTEXITCODE) { throw 'The actual background launcher failed in the fixture.' }
$arguments = [IO.File]::ReadAllLines($capture)
$atLogon = $arguments -contains '-AtLogon'
if ($arguments -notcontains '-Owner' -or $arguments -notcontains '-OwnerStarted') { throw 'Scheduled playback no longer tracks its launcher lifetime.' }

function Read-Ast([string]$path) {
    $tokens = $null; $errors = $null
    $ast = [Management.Automation.Language.Parser]::ParseFile($path, [ref]$tokens, [ref]$errors)
    if ($errors.Count) { throw 'Playback script did not parse.' }
    return $ast
}
$sessionAst = Read-Ast (Join-Path $root 'app/Session.ps1')
$startupAst = Read-Ast (Join-Path $root 'app/ConfigureStartup.ps1')
$sessionStop = $sessionAst.Find({param($node) $node -is [Management.Automation.Language.AssignmentStatementAst] -and $node.Extent.Text -eq '$stop = Join-Path $control ''stop'''}, $true)
$backgroundStop = $sessionAst.Find({param($node) $node -is [Management.Automation.Language.IfStatementAst] -and $node.Clauses[0].Item1.Extent.Text -eq '$AtLogon'}, $true)
$startupStop = $startupAst.Find({param($node) $node -is [Management.Automation.Language.AssignmentStatementAst] -and $node.Extent.Text -eq '$stop = Join-Path $backgroundControl ''stop'''}, $true)
$writeStop = $startupAst.Find({param($node) $node -is [Management.Automation.Language.InvokeMemberExpressionAst] -and $node.Extent.Text -eq '[IO.File]::WriteAllText($stop, '''')'}, $true)
$openFunction = $sessionAst.Find({param($node) $node -is [Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq 'Session-Open'}, $true)
if (-not $sessionStop -or -not $backgroundStop -or -not $startupStop -or -not $writeStop -or -not $openFunction) { throw 'Could not locate actual playback stop operations.' }
. ([scriptblock]::Create($openFunction.Extent.Text))
$sessionOwner = [pscustomobject]@{ HasExited = $false }
$run = $backgroundControl = Join-Path $fixture 'protected-session'
$control = Join-Path $fixture 'user-session'
[IO.Directory]::CreateDirectory($run) | Out-Null
[IO.Directory]::CreateDirectory($control) | Out-Null
. ([scriptblock]::Create($sessionStop.Extent.Text + "`n" + $backgroundStop.Extent.Text))
$playbackStop = $stop
if (-not (Session-Open)) { throw 'Playback started stopped.' }
. ([scriptblock]::Create($startupStop.Extent.Text + "`n" + $writeStop.Extent.Text))
$stop = $playbackStop
if (Session-Open) { throw 'Disabling the scheduled task did not stop the actual background session.' }

# Foreground sessions continue to obey their user-owned control folder.
$AtLogon = $false
. ([scriptblock]::Create($sessionStop.Extent.Text + "`n" + $backgroundStop.Extent.Text))
if (-not (Session-Open)) { throw 'A background stop incorrectly stopped foreground playback.' }
[IO.File]::WriteAllText($stop, '')
if (Session-Open) { throw 'Foreground playback ignored its stop request.' }
'Background launcher and foreground/background stop recovery passed. Only fixture files and processes were used.'
