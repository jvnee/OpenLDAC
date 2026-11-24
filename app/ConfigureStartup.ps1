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
$stop = Join-Path $control 'stop'
$shell = Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell/v1.0/powershell.exe'
$script = Join-Path $runtime 'Session.ps1'

try {
    if ($id -cnotmatch '^[a-f0-9]{32}$') { throw 'Invalid background session ID.' }
    $task = Get-ScheduledTask -TaskName $name -TaskPath '\' -ErrorAction SilentlyContinue
    if ($task) {
        $existingActions = @($task.Actions)
        $taskRuntime = [regex]::Escape($install) + '\\runtime-[a-f0-9]{32}\\Session\.ps1"'
        if ($existingActions.Count -ne 1 -or $existingActions[0].Execute -ine $shell -or
            $existingActions[0].Arguments -notmatch ('-File "' + $taskRuntime) -or
            $existingActions[0].Arguments -notmatch "-Session $id(?:\s|$)" -or
            $existingActions[0].Arguments -notmatch "-AtLogon -OwnerSid $sid$") {
            throw 'The existing task does not belong to this OpenLDAC installation.'
        }
    }
    if (-not $enable) {
        if ($task) {
            if (-not (Test-Path -LiteralPath $stop)) { throw 'The user stop request is missing.' }
            $scheduler = New-Object -ComObject 'Schedule.Service'
            $scheduler.Connect()
            $folder = $scheduler.GetFolder('\')
            $registered = $folder.GetTask($name)
            $registered.Enabled = $false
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
    if ((Get-FileHash -LiteralPath $script -Algorithm SHA256).Hash -ne $expectedSession -or
        -not (Get-ChildItem -LiteralPath (Join-Path $state 'bonds') -File -Filter "*-$address.key")) {
        throw 'OpenLDAC needs verified playback files and a saved OpenLDAC pairing.'
    }
    if (-not (Test-Path -LiteralPath $control -PathType Container)) { throw 'The user session folder is missing.' }
    if (Test-Path -LiteralPath $stop) { throw 'Clear the stop request before enabling background playback.' }
    $arguments = '-NoLogo -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File "{0}" -Action play -Instance "{1}" -Session {2} -Address {3} -Bitrate {4} -Codec ldac -AtLogon -OwnerSid {5}' -f $script,$instance,$id,$address,$rate,$sid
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
    $action.Path = $shell
    $action.Arguments = $arguments
    $action.WorkingDirectory = $runtime
    [IO.File]::WriteAllText($marker, $id)
    try {
        # Create only, with no extra access rule for the interactive user.
        $folder = $scheduler.GetFolder('\')
        $folder.RegisterTaskDefinition($name, $definition, 0x12, $sid, $null, 3, 'O:BAG:SYD:P(A;;GA;;;SY)(A;;GA;;;BA)') | Out-Null
    } catch {
        [IO.File]::Delete($marker)
        throw
    }
    exit 0
} catch {
    exit 1
}
