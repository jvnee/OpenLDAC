param(
    [Parameter(Mandatory)][ValidateSet('play','pair','restore')][string] $Action,
    [Parameter(Mandatory)][string] $Instance,
    [Parameter(Mandatory)][ValidatePattern('^[a-f0-9]{32}$')][string] $Session,
    [ValidatePattern('^[A-Fa-f0-9]{12}$')][string] $Address,
    [ValidateSet(330,660,990)][int] $Bitrate = 990,
    [ValidateSet('auto','ldac','sbc','sbc-xq','aptx','aptx-hd','opus','opus-pipewire','lhdc-v5')][string] $Codec = 'auto',
    [int] $Owner,
    [long] $OwnerStarted,
    [switch] $AtLogon,
    [Parameter(Mandatory)][ValidatePattern('^S-[0-9-]+$')][string] $OwnerSid
)

$ErrorActionPreference = 'Stop'
if ([Security.Principal.WindowsIdentity]::GetCurrent().User.Value -ne $OwnerSid) { exit 13 }
$env:PSModulePath = Join-Path $PSHOME 'Modules'
$installRoot = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'OpenLDAC'
if ((Split-Path -Parent $PSScriptRoot) -ne $installRoot -or (Split-Path -Leaf $PSScriptRoot) -notmatch '^runtime-[a-f0-9]{32}$') { exit 16 }
$root = Join-Path $installRoot "state/$OwnerSid"
$local = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'OpenLDAC'
$run = Join-Path $root "sessions/$Session"
$control = Join-Path $local "sessions/$Session"
$journal = Join-Path $root 'adapter.json'
$status = Join-Path $run 'status.txt'
$stop = Join-Path $control 'stop'
if ($AtLogon) { $stop = Join-Path $run 'stop' }
$engine = Join-Path $PSScriptRoot 'openldac-engine.exe'
$interfaceGuid = '{f6a2782c-9474-47ff-9798-df1d9e95a6b7}'
$bluetoothClass = [guid]'e0cbf06c-cd8b-4647-bb8a-263b43f0f974'
$usbClass = [guid]'88bae032-5a81-49f0-bc3d-a4ff138216d6'
$windows = [Environment]::GetFolderPath('Windows')
$pnp = Join-Path ([Environment]::SystemDirectory) 'pnputil.exe'
$infRoot = Join-Path $windows 'INF'
$winusb = Join-Path $infRoot 'winusb.inf'
$mutex = [Threading.Mutex]::new($false, 'Global\OpenLDAC-UsbDriver')
$locked = $false
$restore = $false
$errorMessage = $null
$player = $null
$sessionOwner = $null
$stateReady = $false

function Write-State([string]$phase, [string]$detail) {
    [IO.File]::WriteAllText($status, "$phase`n$detail")
}

function Session-Open {
    $null -ne $sessionOwner -and -not $sessionOwner.HasExited -and -not (Test-Path -LiteralPath $stop)
}

function Property([string]$name) {
    (Get-PnpDeviceProperty -InstanceId $Instance -KeyName "DEVPKEY_Device_$name").Data
}

function Test-Driver([string]$inf, [string]$service) {
    try { return (Property DriverInfPath) -eq $inf -and (Property Service) -eq $service -and (Property ProblemCode) -eq 0 }
    catch { return $false }
}

function Wait-Driver([string]$inf, [string]$service) {
    $deadline = [DateTime]::UtcNow.AddSeconds(12)
    do {
        if (Test-Driver $inf $service) { return }
        Start-Sleep -Milliseconds 300
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Windows did not start the adapter with $inf."
}

function Find-WinUsbInterface {
    $lines = & $pnp /enum-devices /instanceid $Instance /interfaces
    foreach ($line in $lines) {
        if ($line -match '(\\\\\?\\USB#[^\r\n]+#\{f6a2782c-9474-47ff-9798-df1d9e95a6b7\})') { return $Matches[1] }
    }
}

function Install-Model($inf, $description, $class) {
    $result = [BarrotBinding]::Select($Instance, (Join-Path $infRoot $inf), $description, $class, $true)
    if (-not $result) { throw "Windows could not select the driver model in $inf." }
    $service = if ($inf -eq 'winusb.inf') { 'WinUSB' } else { 'BTHUSB' }
    if ($result -match 'restart=True$' -and -not (Test-Driver $inf $service)) {
        & $pnp /restart-device $Instance | Out-Null
    }
    Wait-Driver $inf $service
}

function Assert-ProtectedDirectory([string]$path) {
    $entry = Get-Item -LiteralPath $path -Force
    $admins = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-544')
    $system = [Security.Principal.SecurityIdentifier]::new('S-1-5-18')
    if (-not $entry.PSIsContainer -or ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'serein state must be stored in an ordinary directory.'
    }
    $acl = Get-Acl -LiteralPath $entry.FullName
    if ($acl.GetOwner([Security.Principal.SecurityIdentifier]) -notin @($admins, $system)) {
        throw 'serein state is not owned by Windows administrators.'
    }
    $readOnly = [int][Security.AccessControl.FileSystemRights]::ReadAndExecute -bor [int][Security.AccessControl.FileSystemRights]::Synchronize
    foreach ($rule in $acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])) {
        if ($rule.AccessControlType -eq 'Allow' -and $rule.IdentityReference -notin @($admins, $system) -and
            ([int]$rule.FileSystemRights -band (-bnot $readOnly))) {
            throw 'serein state has unexpected write permissions.'
        }
    }
}

function Initialize-State {
    Assert-ProtectedDirectory $installRoot
    Assert-ProtectedDirectory $PSScriptRoot
    $parent = Split-Path -Parent $root
    [IO.Directory]::CreateDirectory($parent) | Out-Null
    Assert-ProtectedDirectory $parent
    if (-not [IO.Directory]::Exists($root)) {
        $admins = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-544')
        $acl = [Security.AccessControl.DirectorySecurity]::new()
        $acl.SetOwner($admins)
        $acl.SetAccessRuleProtection($true, $false)
        foreach ($rule in @(@('S-1-5-32-544','FullControl'), @('S-1-5-18','FullControl'), @($OwnerSid,'ReadAndExecute'), @('S-1-3-4','ReadAndExecute'))) {
            $sid = [Security.Principal.SecurityIdentifier]::new($rule[0])
            $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($sid, $rule[1], 'ContainerInherit,ObjectInherit', 'None', 'Allow'))
        }
        [IO.Directory]::CreateDirectory($root, $acl) | Out-Null
    }
    Assert-ProtectedDirectory $root
    $scratch = Join-Path $root 'compiler'
    $sessions = Split-Path -Parent $run
    $bonds = Join-Path $root 'bonds'
    foreach ($directory in @($scratch, $bonds, $sessions, $run)) {
        [IO.Directory]::CreateDirectory($directory) | Out-Null
        Assert-ProtectedDirectory $directory
    }
    $env:TEMP = $env:TMP = $scratch
    $env:OPENLDAC_BOND_ROOT = $bonds
    $env:OPENLDAC_LEGACY_BONDS = Join-Path $local 'bonds'
}

function Open-DeviceParameters {
    $path = "SYSTEM\CurrentControlSet\Enum\$Instance\Device Parameters"
    $key = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey($path, $true)
    if (-not $key) { throw 'Windows did not expose the adapter interface registry key.' }
    return $key
}

function Restore-Adapter($saved) {
    # Select the original driver before changing the interface registration. If selecting
    # the package fails, the WinUSB interface remains available for recovery.
    $publishedPath = Join-Path $infRoot $saved.Inf
    $recordedInf = @($saved.BackupFiles | Where-Object { $_.Path -like '*.inf' })
    if ($saved.BackupFiles -and $recordedInf.Count -ne 1) { throw 'The recovery record must identify exactly one original driver INF.' }
    $publishedMatches = Test-Path -LiteralPath $publishedPath
    if ($publishedMatches -and $recordedInf.Count -eq 1) {
        $publishedMatches = (Get-FileHash -LiteralPath $publishedPath -Algorithm SHA256).Hash -eq $recordedInf[0].Hash
    }
    if (-not $publishedMatches -or (Property Service) -ne 'BTHUSB' -or (Property DriverInfPath) -ne $saved.Inf) {
        if ($publishedMatches) {
            Install-Model $saved.Inf $saved.Description $bluetoothClass
        } else {
            if (-not $saved.BackupFiles) { throw 'The original driver package is missing and this recovery record has no verified backup.' }
            $backupDirectory = $saved.Inf
            if ($saved.BackupDirectory) {
                if ($saved.BackupDirectory -notmatch '^oem[0-9]+\.inf-[a-f0-9]{32}$') { throw 'Invalid original driver backup directory.' }
                $backupDirectory = $saved.BackupDirectory
            }
            $backup = Join-Path $root ('driver-backup/' + $backupDirectory)
            Assert-ProtectedDirectory $backup
            $backupPrefix = [IO.Path]::GetFullPath($backup) + [IO.Path]::DirectorySeparatorChar
            foreach ($file in $saved.BackupFiles) {
                $path = [IO.Path]::GetFullPath((Join-Path $backup $file.Path))
                if (-not $path.StartsWith($backupPrefix,[StringComparison]::OrdinalIgnoreCase) -or
                    (Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint -or
                    (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $file.Hash) {
                    throw 'The Bluetooth driver backup failed verification.'
                }
            }
            $driver = @($saved.BackupFiles | Where-Object { $_.Path -like '*.inf' })
            if ($driver.Count -ne 1) { throw 'The backup must contain exactly one original INF.' }
            $driverPath = Join-Path $backup $driver[0].Path
            & $pnp /add-driver $driverPath | Out-Null
            if ($LASTEXITCODE) { throw 'Windows could not stage the verified Bluetooth backup.' }
            $result = [BarrotBinding]::Select($Instance,$driverPath,$saved.Description,$bluetoothClass,$true)
            if (-not $result) {
                throw 'Windows could not bind the verified Bluetooth backup.'
            }
            if ($result -match 'restart=True$') { & $pnp /restart-device $Instance | Out-Null }
            $deadline = [DateTime]::UtcNow.AddSeconds(12)
            do {
                $published = Property DriverInfPath
                if ($published -match '^oem[0-9]+\.inf$' -and (Property Service) -eq 'BTHUSB') { break }
                Start-Sleep -Milliseconds 300
            } while ([DateTime]::UtcNow -lt $deadline)
            if ($published -notmatch '^oem[0-9]+\.inf$' -or
                (Get-FileHash -LiteralPath (Join-Path $infRoot $published) -Algorithm SHA256).Hash -ne $driver[0].Hash) {
                throw 'Windows did not publish the expected Bluetooth driver.'
            }
            Wait-Driver $published 'BTHUSB'
        }
    }
    else { Wait-Driver $saved.Inf 'BTHUSB' }
    $key = Open-DeviceParameters
    try {
        if ($saved.Legacy) {
            $remaining = @($key.GetValue('DeviceInterfaceGUIDs', [string[]]@()) | Where-Object { $_ -ne $interfaceGuid })
            if ($remaining.Count) { $key.SetValue('DeviceInterfaceGUIDs', [string[]]$remaining, [Microsoft.Win32.RegistryValueKind]::MultiString) }
            else { $key.DeleteValue('DeviceInterfaceGUIDs', $false) }
        } elseif ($saved.HadInterfaces) {
            $key.SetValue('DeviceInterfaceGUIDs', [string[]]@($saved.Interfaces), [Microsoft.Win32.RegistryValueKind]::MultiString)
        } else {
            $key.DeleteValue('DeviceInterfaceGUIDs', $false)
        }
    } finally { $key.Dispose() }
    [IO.File]::Delete($journal)
}

try {
    Initialize-State
    $stateReady = $true
    if ($Instance -notmatch '^USB\\(?:VID_33FA&PID_001[02]|VID_0A12&PID_0001|VID_8087&PID_00(?:26|29|32|33))\\[A-Za-z0-9&_.-]+$') {
        throw 'Select a supported Bluetooth USB adapter.'
    }
    try { $locked = $mutex.WaitOne(0) }
    catch [Threading.AbandonedMutexException] { $locked = $true }
    if (-not $locked) { throw 'Another serein session is using the adapter.' }
    if ($AtLogon -and $Action -ne 'play') {
        throw 'Background playback requires its own scheduled process.'
    }
    if ($Action -ne 'restore') {
        if (Get-Service -Name 'OpenLDACNativeLab' -ErrorAction SilentlyContinue) {
            throw 'Remove native playback before using USB playback. Restore Windows Bluetooth remains available.'
        }
        $nativeBindings = @(Get-PnpDevice | Where-Object {
            $_.InstanceId -like 'BTHENUM\*' -and
            (Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName DEVPKEY_Device_Service -ErrorAction Stop).Data -eq 'OpenLdacProfileProbe'
        })
        if ($nativeBindings.Count) { throw 'Native headset recovery must finish before USB playback can take this adapter.' }
        # The hidden scheduled launcher supplies its own lifetime. Older direct
        # scheduled PowerShell actions keep running until the protected stop file.
        if ($AtLogon -and $Owner -eq 0 -and $OwnerStarted -eq 0) {
            $Owner = $PID
            $OwnerStarted = (Get-Process -Id $PID).StartTime.ToFileTimeUtc()
        }
        if ($Owner -le 0 -or $OwnerStarted -le 0) { throw 'serein playback requires the launching app.' }
        $sessionOwner = [Diagnostics.Process]::GetProcessById($Owner)
        # Keep the native handle so an unrelated process cannot inherit the session on PID reuse.
        [void]$sessionOwner.Handle
        if ($sessionOwner.StartTime.ToFileTimeUtc() -ne $OwnerStarted -or -not (Session-Open)) {
            throw 'The serein session closed before the adapter was prepared.'
        }
    }
    $deadline = [DateTime]::UtcNow.AddSeconds(12)
    while (-not (Get-PnpDevice -PresentOnly -InstanceId $Instance -ErrorAction SilentlyContinue)) {
        if ($Action -ne 'restore' -and -not (Session-Open)) { return }
        if ([DateTime]::UtcNow -ge $deadline) {
            throw 'Windows could not find the selected USB Bluetooth adapter. Check that it is plugged into the same port.'
        }
        Start-Sleep -Milliseconds 400
    }
    Add-Type -Path (Join-Path $PSScriptRoot 'BarrotBinding.cs')

    $saved = $null
    if (Test-Path -LiteralPath $journal) {
        $saved = Get-Content -LiteralPath $journal -Raw | ConvertFrom-Json
        if ($saved.Instance -ne $Instance -or $saved.Inf -notmatch '^(?:oem[0-9]+|bth)\.inf$' -or -not $saved.Description) {
            throw 'The saved adapter recovery record belongs to another device or is invalid.'
        }
    }
    if ($Action -eq 'restore') {
        if (-not $saved -and $Instance -match '^USB\\VID_33FA&PID_001[02]\\' -and
            (Property Service) -eq 'WinUSB') {
            $package = Get-WindowsDriver -Online | Where-Object {
                $_.Driver -match '^oem[0-9]+\.inf$' -and $_.ClassName -eq 'Bluetooth' -and
                [IO.Path]::GetFileName($_.OriginalFileName) -eq 'brbtusb_54.inf' -and
                $_.ProviderName -like 'Barrot Technology*'
            } | Sort-Object Date, Version -Descending | Select-Object -First 1
            if ($package) {
                $saved = @{ Inf = $package.Driver; Description = 'BARROT Bluetooth 5.4 Adapter'; Legacy = $true }
            }
        }
        if (-not $saved) { throw 'There is no serein driver installation to restore.' }
        $restore = $true
    } else {
        if (-not $Address -or -not (Test-Path -LiteralPath $engine)) {
            throw 'Select headphones and rebuild the application bundle if the audio engine is missing.'
        }
        if ($Action -in @('play','pair')) {
            if($Codec -eq 'lhdc-v5' -and -not(Test-Path -LiteralPath (Join-Path $PSScriptRoot 'serein-lhdc-v5.dll'))){throw 'This bundle does not contain LHDC V5. Rebuild with -IncludeLhdc.'}
            if ($Codec -in @('opus','opus-pipewire') -and -not (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'openldac-opus.dll'))) {
                throw 'This bundle does not contain the Opus encoder. Rebuild with -IncludeOpus.'
            }
            if ($Codec -in @('sbc','sbc-xq') -and -not (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'openldac-sbc.dll'))) {
                throw 'The Windows bundle is missing the SBC encoder.'
            }
            if ($Codec -in @('aptx','aptx-hd') -and -not (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'openldac-aptx.dll'))) {
                throw 'The Windows bundle is missing the aptX encoder.'
            }
            $mix = & $engine --audio-format
            if ($LASTEXITCODE -or $mix -notlike '*supported (*') {
                throw 'Choose a 48 kHz stereo output in Windows Sound settings before starting playback.'
            }
        }
        Write-State 'preparing' 'Preparing the selected Bluetooth adapter…'
        if ($saved -and (Test-Driver $saved.Inf 'BTHUSB')) {
            # A previous session can leave its journal when Windows has already rebound the stock driver.
            $restore = $true
            Restore-Adapter $saved
            $restore = $false
            $saved = $null
        }
        if (-not $saved) {
            $originalInf = Property DriverInfPath
            $description = Property DriverDesc
            if ($originalInf -notmatch '^(?:oem[0-9]+|bth)\.inf$' -or (Property Service) -ne 'BTHUSB') {
                throw 'The adapter needs a restorable Windows Bluetooth driver before serein can use it.'
            }
            if ((Get-AuthenticodeSignature (Join-Path $windows 'System32/drivers/winusb.sys')).Status -ne 'Valid' -or
                -not [BarrotBinding]::Select($Instance, (Join-Path $infRoot $originalInf), $description, $bluetoothClass, $false)) {
                throw 'Windows could not verify the driver and its restore model.'
            }
            if ($originalInf -ne 'bth.inf') {
                $backupRoot = Join-Path $root 'driver-backup'
                [IO.Directory]::CreateDirectory($backupRoot) | Out-Null
                Assert-ProtectedDirectory $backupRoot
                # OEM INF numbers can be reused after package removal. Keep each
                # transaction's export separate from earlier retained backups.
                $backupDirectory = $originalInf + '-' + $Session
                $backup = Join-Path $backupRoot $backupDirectory
                [IO.Directory]::CreateDirectory($backup) | Out-Null
                Assert-ProtectedDirectory $backup
                & $pnp /export-driver $originalInf $backup | Out-Null
                if ($LASTEXITCODE -or -not (Get-ChildItem -LiteralPath $backup -Filter '*.inf' -Recurse -File)) {
                    throw 'Windows could not back up the original Bluetooth driver.'
                }
            }
            $key = Open-DeviceParameters
            try {
                $hadInterfaces = $key.GetValueNames() -contains 'DeviceInterfaceGUIDs'
                if ($hadInterfaces -and $key.GetValueKind('DeviceInterfaceGUIDs') -ne 'MultiString') {
                    throw 'The adapter has an unexpected interface registry format.'
                }
                $before = @($key.GetValue('DeviceInterfaceGUIDs', [string[]]@()))
                $backupFiles = @()
                if ($originalInf -ne 'bth.inf') {
                    $backupFiles = @(Get-ChildItem -LiteralPath $backup -Recurse -File | ForEach-Object {
                        @{ Path = $_.FullName.Substring($backup.Length + 1); Hash = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash }
                    })
                }
                $saved = @{ Instance = $Instance; Inf = $originalInf; Description = $description; HadInterfaces = $hadInterfaces; Interfaces = $before; BackupFiles = $backupFiles; BackupDirectory = $backupDirectory }
                $temp = "$journal.$Session.tmp"
                [IO.File]::WriteAllText($temp, ($saved | ConvertTo-Json -Compress))
                [IO.File]::Move($temp, $journal)
                $restore = $true
                $key.SetValue('DeviceInterfaceGUIDs', [string[]]@($before + $interfaceGuid | Select-Object -Unique), [Microsoft.Win32.RegistryValueKind]::MultiString)
            } finally { $key.Dispose() }
            try { Install-Model 'winusb.inf' 'WinUsb Device' $usbClass }
            catch { throw "Windows could not switch the adapter to serein. Disconnect Bluetooth audio devices in Windows and try again. $($_.Exception.Message)" }
        } else {
            $restore = $true
            Wait-Driver 'winusb.inf' 'WINUSB'
        }
        $path = Find-WinUsbInterface
        if (-not $path) { throw 'Windows did not register the serein WinUSB interface.' }
        $quote = { param($s) '"' + $s + '"' }
        $options = @('--loopback', $Bitrate, '--codec', $Codec, '--diag', '--stop-file', (&$quote $stop), '--bitrate-file', (&$quote (Join-Path $control 'bitrate')))
        $arguments = if ($Action -eq 'pair') { @('--pair',$Address,'--yes','--replace-bond') } else { @('--avdtp',$Address) }
        $audioLog = Join-Path $run 'audio.log'
        $errorLog = Join-Path $run 'error.log'
        $keepWaiting = $Action -eq 'play'
        $pairRetryUntil = $null
        $usbRetries = 0
        Write-State 'connecting' 'Connecting to the selected headphones…'
        while (Session-Open) {
            $player = Start-Process -FilePath $engine -WorkingDirectory $PSScriptRoot -ArgumentList (@((&$quote $path)) + $arguments + $options) -WindowStyle Hidden -PassThru -RedirectStandardOutput $audioLog -RedirectStandardError $errorLog
            # Windows PowerShell can lose the exit code unless the handle is opened before waiting.
            [void]$player.Handle
            $stopAt = $null
            while (-not $player.WaitForExit(250)) {
                if (-not (Session-Open)) {
                    if (-not $stopAt) {
                        $seconds = if (Test-Path -LiteralPath $stop) { 35 } else { 3 }
                        $stopAt = [DateTime]::UtcNow.AddSeconds($seconds)
                    }
                    if ([DateTime]::UtcNow -ge $stopAt) { $player.Kill(); $player.WaitForExit(); break }
                }
            }
            $engineExit = $player.ExitCode
            $identityLine = Select-String -LiteralPath $audioLog -Pattern '^OPENLDAC_CONTROLLER ([a-fA-F0-9]{12})$' | Select-Object -Last 1
            if ($identityLine) {
                $identityPath = Join-Path $root 'controllers.json'
                $identities = @{}
                if (Test-Path -LiteralPath $identityPath) {
                    $record = Get-Content -LiteralPath $identityPath -Raw | ConvertFrom-Json
                    foreach ($property in $record.PSObject.Properties) { $identities[$property.Name] = $property.Value }
                }
                $identities[$Instance] = $identityLine.Matches[0].Groups[1].Value.ToLowerInvariant()
                $identityTemp = Join-Path $root ('controllers-' + $Session + '.tmp')
                [IO.File]::WriteAllText($identityTemp, ($identities | ConvertTo-Json -Compress))
                if ([IO.File]::Exists($identityPath)) { [IO.File]::Replace($identityTemp,$identityPath,$null) }
                else { [IO.File]::Move($identityTemp,$identityPath) }
            }
            $player.Dispose()
            $player = $null
            if (-not $engineExit -or -not (Session-Open)) { break }
            $message = Get-Content -LiteralPath $errorLog -Tail 1
            if (-not $keepWaiting -and
                (Select-String -LiteralPath $audioLog -Pattern '^OPENLDAC_BOND_SAVED$' -Quiet)) {
                $keepWaiting = $true
                $arguments = @('--avdtp',$Address)
            }
            $headsetUnavailable = Select-String -LiteralPath $audioLog -Pattern '^OPENLDAC_HEADSET_UNAVAILABLE$' -Quiet
            $adapterUnavailable = Select-String -LiteralPath $audioLog -Pattern '^OPENLDAC_ADAPTER_UNAVAILABLE$' -Quiet
            $adapterUnavailable = $adapterUnavailable -or ($keepWaiting -and
                $message -eq 'Create BR/EDR ACL link: timed out waiting for controller response')
            if (Select-String -LiteralPath $audioLog -Pattern '^OPENLDAC_(HEADSET_UNAVAILABLE$|STREAM )' -Quiet) { $usbRetries = 0 }
            $linkLost = $message -match 'Classic link disconnected \(reason 0x(?:08|13|14|15|16|22)\)|controller ACL transmit credit'
            $pairRejected = -not $keepWaiting -and $message -match '^Classic Bluetooth pairing: Controller\([56]\)$'
            if ($pairRejected -and -not $pairRetryUntil) { $pairRetryUntil = [DateTime]::UtcNow.AddSeconds(90) }
            $retryPair = $pairRejected -and [DateTime]::UtcNow -lt $pairRetryUntil
            $retryAdapter = $adapterUnavailable -and $usbRetries -lt 3
            if (-not ($headsetUnavailable -or ($keepWaiting -and $linkLost) -or $retryPair -or $retryAdapter)) {
                if ($message) { throw $message }
                throw "The audio engine stopped with error $engineExit."
            }
            Clear-Content -LiteralPath $audioLog
            $detail = if ($retryAdapter) { 'Reopening the Bluetooth adapter…' }
                elseif ($keepWaiting) { 'serein will connect when your headphones are on and in range.' }
                else { 'Put your headphones in pairing mode. serein will connect when they are ready.' }
            Write-State 'waiting' $detail
            for ($pause = 0; $pause -lt 8 -and (Session-Open); $pause++) { Start-Sleep -Milliseconds 250 }
            if ($retryAdapter -and (Session-Open)) {
                $usbRetries += 1
                if ($usbRetries -eq 2 -and (Test-Driver 'winusb.inf' 'WinUSB')) {
                    & $pnp /restart-device $Instance | Out-Null
                }
                $currentPath = Find-WinUsbInterface
                if ($currentPath) { $path = $currentPath }
            }
        }
    }
} catch {
    $errorMessage = $_.Exception.Message
} finally {
    try {
        if ($null -ne $player) {
            try {
                if (-not $player.HasExited) {
                    $player.Kill()
                    $player.WaitForExit()
                }
            } finally { $player.Dispose() }
        }
    } catch {
        $errorMessage = "The audio engine did not stop cleanly. $($_.Exception.Message)"
    } finally {
        if ($restore -and $saved) {
            try { Write-State 'restoring' 'Restoring Windows Bluetooth…' } catch {}
            try { Restore-Adapter $saved }
            catch {
                $recoveryError = "Windows Bluetooth needs recovery. $($_.Exception.Message)"
                $errorMessage = if ($errorMessage) { "$errorMessage $recoveryError" } else { $recoveryError }
            }
        }
        try {
            if ($stateReady) {
                if ($errorMessage) { Write-State 'error' $errorMessage }
                else { Write-State 'stopped' 'Windows Bluetooth is ready.' }
            }
        } finally {
            if ($null -ne $sessionOwner) { $sessionOwner.Dispose() }
            if ($locked) { $mutex.ReleaseMutex() }
            $mutex.Dispose()
        }
    }
}
if ($errorMessage) {
    if (-not $stateReady) { exit 17 }
    exit 1
}
