$ErrorActionPreference = 'Stop'
$env:PSModulePath = Join-Path $PSHOME 'Modules'
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
if ($identity.User.Value -ne $sid) { exit 13 }
$principal = [Security.Principal.WindowsPrincipal]::new($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { exit 13 }

$name = "OpenLDAC Playback $sid"
$local = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'OpenLDAC'
$install = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'OpenLDAC'
$state = Join-Path $install "state/$sid"
$marker = Join-Path $state 'startup.txt'
$control = Join-Path $local "sessions/$id"
$backgroundControl = Join-Path $state "sessions/$id"
$stop = Join-Path $backgroundControl 'stop'
$shell = Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell/v1.0/powershell.exe'
$script = Join-Path $runtime 'Session.ps1'
$launcher = Join-Path $runtime 'OpenLDACBackground.exe'

try {
    if ($id -cnotmatch '^[a-f0-9]{32}$') { throw 'Invalid background session ID.' }
    foreach ($path in $install, (Join-Path $install 'state'), $state) {
        $entry = Get-Item -LiteralPath $path -Force
        $acl = $entry.GetAccessControl()
        $admins = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-544')
        $system = [Security.Principal.SecurityIdentifier]::new('S-1-5-18')
        if (-not $entry.PSIsContainer -or ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            $acl.GetOwner([Security.Principal.SecurityIdentifier]) -notin @($admins,$system)) { throw 'Invalid protected startup state.' }
        $readOnly = [int][Security.AccessControl.FileSystemRights]::ReadAndExecute -bor [int][Security.AccessControl.FileSystemRights]::Synchronize
        foreach ($rule in $acl.GetAccessRules($true,$true,[Security.Principal.SecurityIdentifier])) {
            if ($rule.AccessControlType -eq 'Allow' -and $rule.IdentityReference -notin @($admins,$system) -and
                ([int]$rule.FileSystemRights -band (-bnot $readOnly))) { throw 'Startup state permits unprivileged changes.' }
        }
    }
    foreach ($path in (Join-Path $state 'sessions'), $backgroundControl) {
        [IO.Directory]::CreateDirectory($path) | Out-Null
        if ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Startup control directory is redirected.' }
    }
    $task = Get-ScheduledTask -TaskName $name -TaskPath '\' -ErrorAction SilentlyContinue
    if ($task) {
        $existingActions = @($task.Actions)
        $taskRuntime = [regex]::Escape($install) + '\\runtime-[a-f0-9]{32}\\'
        $legacyAction = $existingActions.Count -eq 1 -and $existingActions[0].Execute -ieq $shell -and
            $existingActions[0].Arguments -match ('-File "' + $taskRuntime + 'Session\.ps1"') -and
            $existingActions[0].Arguments -match "-Session $id(?:\s|$)" -and
            $existingActions[0].Arguments -match "-AtLogon -OwnerSid $sid$"
        $hiddenAction = $existingActions.Count -eq 1 -and
            $existingActions[0].Execute -match ('^' + $taskRuntime + 'OpenLDACBackground\.exe$') -and
            $existingActions[0].Arguments -match ('^"USB\\VID_33FA&PID_001[02]\\[A-Za-z0-9&_.-]+" ' + $id + ' [a-f0-9]{12} (?:330|660|990) ' + $sid + '$')
        if (-not ($legacyAction -or $hiddenAction)) {
            throw 'The existing task does not belong to this OpenLDAC installation.'
        }
    }
    if (-not $enable) {
        if ($task) {
            $scheduler = New-Object -ComObject 'Schedule.Service'
            $scheduler.Connect()
            $folder = $scheduler.GetFolder('\')
            $registered = $folder.GetTask($name)
            $registered.Enabled = $false
            [IO.File]::WriteAllText($stop, '')
            $until = [DateTime]::UtcNow.AddSeconds(55)
            while ($registered.GetInstances(0).Count -gt 0 -and [DateTime]::UtcNow -lt $until) {
                Start-Sleep -Milliseconds 300
            }
            if ($registered.GetInstances(0).Count -gt 0) { exit 18 }
            $folder.DeleteTask($name, 0)
        }
        if ([IO.File]::Exists($marker)) {
            $dir = Get-Item -LiteralPath $state -Force
            if ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'The startup state path is invalid.' }
            [IO.File]::Delete($marker)
        }
        exit 0
    }
    if ($task -or [IO.File]::Exists($marker)) { throw 'Turn off the existing background setup first.' }
    if ($instance -notmatch '^USB\\VID_33FA&PID_001[02]\\[A-Za-z0-9&_.-]+$' -or
        $address -notmatch '^[a-fA-F0-9]{12}$' -or $rate -notin 330,660,990 -or
        $runtime -notmatch ('^' + [regex]::Escape($install) + '\\runtime-[a-f0-9]{32}$')) {
        throw 'Select the paired Barrot USB adapter and headphones.'
    }
    foreach ($path in $install, $runtime, $state) {
        $dir = Get-Item -LiteralPath $path -Force
        $acl = $dir.GetAccessControl()
        $admin = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-544')
        $system = [Security.Principal.SecurityIdentifier]::new('S-1-5-18')
        $readOnly = [int][Security.AccessControl.FileSystemRights]::ReadAndExecute -bor [int][Security.AccessControl.FileSystemRights]::Synchronize
        if (-not $dir.PSIsContainer -or ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            -not $acl.AreAccessRulesProtected -or $acl.GetOwner([Security.Principal.SecurityIdentifier]) -notin @($admin,$system)) {
            throw 'OpenLDAC startup requires protected playback files and state.'
        }
        foreach ($rule in $acl.GetAccessRules($true,$true,[Security.Principal.SecurityIdentifier])) {
            if ($rule.AccessControlType -eq 'Allow' -and $rule.IdentityReference -notin @($admin,$system) -and ([int]$rule.FileSystemRights -band (-bnot $readOnly))) {
                throw 'An unprivileged account can change the scheduled playback files.'
            }
        }
    }
    $identities = Get-Content -LiteralPath (Join-Path $state 'controllers.json') -Raw | ConvertFrom-Json
    $controller = $identities.PSObject.Properties[$instance].Value
    if ($controller -notmatch '^[a-fA-F0-9]{12}$') { throw 'Pair once with this adapter before enabling background playback.' }
    if ((Get-FileHash -LiteralPath $script -Algorithm SHA256).Hash -ne $expectedSession -or
        (Get-FileHash -LiteralPath $launcher -Algorithm SHA256).Hash -ne $expectedLauncher -or
        -not (Test-Path -LiteralPath (Join-Path $state "bonds/$controller-$address.key") -PathType Leaf)) {
        throw 'OpenLDAC needs verified playback files and a saved OpenLDAC pairing.'
    }
    if (-not (Test-Path -LiteralPath $control -PathType Container)) { throw 'The user session folder is missing.' }
    $arguments = '"{0}" {1} {2} {3} {4}' -f $instance,$id,$address,$rate,$sid
    $scheduler = New-Object -ComObject 'Schedule.Service'
    $scheduler.Connect()
    $definition = $scheduler.NewTask(0)
    $definition.RegistrationInfo.Description = 'OpenLDAC playback for the selected USB adapter and headset at Windows sign-in.'
    $definition.Principal.UserId = $sid
    $definition.Principal.LogonType = 3 # Interactive token
    $definition.Principal.RunLevel = 1 # Highest available
    $definition.Settings.ExecutionTimeLimit = 'PT0S'
    $definition.Settings.MultipleInstances = 2 # Ignore a second launch
    $definition.Settings.RestartCount = 2
    $definition.Settings.RestartInterval = 'PT1M'
    $definition.Settings.DisallowStartIfOnBatteries = $false
    $definition.Settings.StopIfGoingOnBatteries = $false
    $trigger = $definition.Triggers.Create(9) # User logon
    $trigger.UserId = $sid
    $trigger.Delay = 'PT8S'
    $action = $definition.Actions.Create(0) # Run a program
    $action.Path = $launcher
    $action.Arguments = $arguments
    $action.WorkingDirectory = $runtime
    [IO.File]::WriteAllText($marker, $id)
    try {
        # Create only, with no extra access rule for the interactive user.
        $folder = $scheduler.GetFolder('\')
        $registered = $folder.RegisterTaskDefinition($name, $definition, 0x12, $sid, $null, 3, 'O:BAG:SYD:P(A;;GA;;;SY)(A;;GA;;;BA)')
    } catch {
        [IO.File]::Delete($marker)
        throw
    }
    try {
        [IO.File]::Delete($stop)
        $null = $registered.Run($null)
    } catch {
        # Keep the valid sign-in task when Windows cannot start it on demand.
        exit 19
    }
    exit 0
} catch {
    exit 1
}
