$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$script = [scriptblock]::Create((Get-Content -LiteralPath (Join-Path $root 'app/Session.ps1') -Raw))
foreach ($name in 'Session-Open', 'Assert-ProtectedDirectory') {
    $definition = $script.Ast.Find({
        param($node)
        $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq $name
    }, $false)
    . ([scriptblock]::Create($definition.Extent.Text))
}

$fixture = Join-Path ([IO.Path]::GetTempPath()) ('openldac-test-' + [Guid]::NewGuid().ToString('N'))
$stop = Join-Path $fixture 'stop'
$sessionOwner = [Diagnostics.Process]::GetCurrentProcess()
[void]$sessionOwner.Handle
New-Item -ItemType Directory -Path $fixture | Out-Null
try {
    $permissions = Get-Acl -LiteralPath $fixture
    $everyone = [Security.Principal.SecurityIdentifier]::new('S-1-1-0')
    $rule = [Security.AccessControl.FileSystemAccessRule]::new($everyone, 'Write', 'Allow')
    $permissions.AddAccessRule($rule)
    Set-Acl -LiteralPath $fixture -AclObject $permissions
    $rejected = $false
    try { Assert-ProtectedDirectory $fixture }
    catch { $rejected = $_.Exception.Message -match 'not owned|unexpected write permissions' }
    if (-not $rejected) { throw 'The driver worker accepted user-writable state.' }
    if (-not (Session-Open)) { throw 'The worker rejected its live owner.' }
    [IO.File]::WriteAllText($stop, '')
    if (Session-Open) { throw 'The worker ignored the stop signal.' }
    [IO.File]::Delete($stop)
    $sessionOwner.Dispose()
    $program = Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell/v1.0/powershell.exe'
    $info = [Diagnostics.ProcessStartInfo]::new($program, '-NoProfile -Command "exit 0"')
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $sessionOwner = [Diagnostics.Process]::Start($info)
    [void]$sessionOwner.Handle
    if (-not $sessionOwner.WaitForExit(10000)) { throw 'The test owner process did not exit.' }
    if (Session-Open) { throw 'The worker continued after its owner exited.' }
    'Session owner, stop signal, and state permissions checks passed.'
} finally {
    if ($null -ne $sessionOwner) { $sessionOwner.Dispose() }
    [IO.File]::Delete($stop)
    [IO.Directory]::Delete($fixture)
}
