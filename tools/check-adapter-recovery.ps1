$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$fixture = Join-Path $repo ('target/adapter-recovery-' + [Guid]::NewGuid().ToString('N'))
$root = Join-Path $fixture 'state'
$infRoot = Join-Path $fixture 'INF'
[IO.Directory]::CreateDirectory($root) | Out-Null
[IO.Directory]::CreateDirectory($infRoot) | Out-Null
$journal = Join-Path $root 'adapter.json'
$Instance = 'USB\VID_33FA&PID_0010\FIXTURE'
$Session = 'a' * 32
$bluetoothClass = [guid]'e0cbf06c-cd8b-4647-bb8a-263b43f0f974'
$interfaceGuid = '{f6a2782c-9474-47ff-9798-df1d9e95a6b7}'
$source = Get-Content -LiteralPath (Join-Path $repo 'app/Session.ps1') -Raw
$ast = [scriptblock]::Create($source).Ast
$restore = $ast.Find({param($node) $node -is [Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq 'Restore-Adapter'}, $true)
if (-not $restore) { throw 'Actual adapter recovery function is missing.' }
# The only substituted native call is a deterministic in-memory driver binding.
# Files, hashes, verification, journal deletion, and recovery branches are real.
. ([scriptblock]::Create($restore.Extent.Text.Replace('[BarrotBinding]', '[RecoveryFixtureBinding]')))
Add-Type @'
using System;
public static class RecoveryFixtureBinding {
    public static bool Bound;
    public static string Selected;
    public static string Select(string instance, string path, string description, Guid type, bool apply) {
        Selected = path; Bound = true; return "restart=False";
    }
}
'@
$stageSource = Join-Path $fixture 'Stage.cs'
[IO.File]::WriteAllText($stageSource, 'class Stage { static int Main(string[] args) { return 0; } }')
$pnp = Join-Path $fixture 'stage.exe'
& (Join-Path $env:windir 'Microsoft.NET/Framework64/v4.0.30319/csc.exe') /nologo /target:exe "/out:$pnp" $stageSource
if ($LASTEXITCODE) { throw 'Recovery staging fixture compilation failed.' }
$script:registryOpened = $false
$script:unverifiedSelection = $false
function Property([string]$name) {
    if ($name -eq 'Service') { return 'BTHUSB' }
    if ($name -eq 'DriverInfPath') { if ([RecoveryFixtureBinding]::Bound) { return 'oem99.inf' }; return 'oem7.inf' }
    if ($name -eq 'ProblemCode') { return 0 }
    throw 'Unexpected recovery property lookup.'
}
function Wait-Driver([string]$inf, [string]$service) {
    if ((Property DriverInfPath) -ne $inf -or (Property Service) -ne $service) { throw 'Recovery waited for the wrong driver.' }
}
function Install-Model { $script:unverifiedSelection = $true; throw 'Unverified published package selected.' }
function Assert-ProtectedDirectory([string]$path) {
    if (-not [IO.Directory]::Exists($path)) { throw 'Fixture backup is missing.' }
    if ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Fixture backup is redirected.' }
}
function Open-DeviceParameters {
    $script:registryOpened = $true
    $key = New-Object psobject
    $key | Add-Member ScriptMethod DeleteValue { param($name,$missing) }
    $key | Add-Member ScriptMethod Dispose {}
    return $key
}
$good = Join-Path $infRoot 'oem99.inf'
[IO.File]::WriteAllText($good, 'fixture original signed INF content')
$goodHash = (Get-FileHash -LiteralPath $good -Algorithm SHA256).Hash
$saved = @{ Inf='oem7.inf'; Description='fixture adapter'; HadInterfaces=$false; BackupDirectory=('oem7.inf-' + $Session); BackupFiles=@(@{ Path='package/original.inf'; Hash=$goodHash }) }

# A matching OEM number and service must not erase recovery when Windows reused
# the published number for different contents and the backup is unavailable.
[IO.File]::WriteAllText((Join-Path $infRoot 'oem7.inf'), 'fixture reused OEM package')
[IO.File]::WriteAllText($journal, 'retained recovery fixture')
$caught = $false
try { Restore-Adapter $saved } catch { $caught = $_.Exception.Message -eq 'Fixture backup is missing.' }
if (-not $caught -or -not [IO.File]::Exists($journal) -or $registryOpened -or $unverifiedSelection) { throw 'An OEM number collision was falsely reported as restored.' }

# The correct retained export is selected even when the current INF name and
# BTHUSB service match the journal but its published package has changed.
$backup = Join-Path $root ('driver-backup/' + $saved.BackupDirectory)
[IO.Directory]::CreateDirectory((Join-Path $backup 'package')) | Out-Null
[IO.File]::Copy($good, (Join-Path $backup 'package/original.inf'))
Restore-Adapter $saved
if (-not [RecoveryFixtureBinding]::Bound -or [RecoveryFixtureBinding]::Selected -ne (Join-Path $backup 'package/original.inf') -or [IO.File]::Exists($journal) -or -not $registryOpened -or $unverifiedSelection) { throw 'Verified exported recovery did not complete.' }

# Ambiguous old exports must stay recoverable rather than selecting by number.
[IO.File]::WriteAllText($journal, 'retained recovery fixture')
$saved.BackupFiles += @{ Path='older/other.inf'; Hash=$goodHash }
$caught = $false
try { Restore-Adapter $saved } catch { $caught = $_.Exception.Message -like '*exactly one*' }
if (-not $caught -or -not [IO.File]::Exists($journal)) { throw 'An ambiguous driver export lost its recovery journal.' }

# Execute the real export-directory assignment for two different sessions.
$allocation = $ast.Find({param($node) $node -is [Management.Automation.Language.AssignmentStatementAst] -and $node.Extent.Text -eq '$backupDirectory = $originalInf + ''-'' + $Session'}, $true)
if (-not $allocation) { throw 'Transaction-specific driver export allocation is missing.' }
$originalInf = 'oem7.inf'
. ([scriptblock]::Create($allocation.Extent.Text))
$first = $backupDirectory
$Session = 'b' * 32
. ([scriptblock]::Create($allocation.Extent.Text))
if ($first -eq $backupDirectory) { throw 'New recovery reused an old OEM export directory.' }
'OEM number collision, verified export restoration, ambiguous record retention and isolated export allocation passed. No machine drivers or registry were accessed.'
