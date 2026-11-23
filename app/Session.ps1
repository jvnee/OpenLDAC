param(
    [Parameter(Mandatory)][ValidateSet('prepare','play','pair','restore')][string] $Action,
    [Parameter(Mandatory)][string] $Instance,
    [Parameter(Mandatory)][ValidatePattern('^[a-f0-9]{32}$')][string] $Session,
    [ValidatePattern('^[A-Fa-f0-9]{12}$')][string] $Address,
    [ValidateSet(330,660,990)][int] $Bitrate = 990,
    [ValidateSet('ldac','sbc','sbc-xq')][string] $Codec = 'ldac',
    [int] $Owner,
    [Parameter(Mandatory)][ValidatePattern('^S-[0-9-]+$')][string] $OwnerSid
)

$ErrorActionPreference = 'Stop'
if ([Security.Principal.WindowsIdentity]::GetCurrent().User.Value -ne $OwnerSid) { exit 13 }
$root = Join-Path $env:LOCALAPPDATA 'OpenLDAC'
$run = Join-Path $root "sessions/$Session"
$journal = Join-Path $root 'adapter.json'
$status = Join-Path $run 'status.txt'
$stop = Join-Path $run 'stop'
$engine = Join-Path $PSScriptRoot 'openldac-engine.exe'
$interfaceGuid = '{f6a2782c-9474-47ff-9798-df1d9e95a6b7}'
$bluetoothClass = [guid]'e0cbf06c-cd8b-4647-bb8a-263b43f0f974'
$usbClass = [guid]'88bae032-5a81-49f0-bc3d-a4ff138216d6'
$infRoot = Join-Path $env:windir 'INF'
$winusb = Join-Path $infRoot 'winusb.inf'
$mutex = [Threading.Mutex]::new($false, 'Local\OpenLDAC-Barrot')
$locked = $false
$restore = $false
$errorMessage = $null
$player = $null

function Write-State([string]$phase, [string]$detail) {
    [IO.File]::WriteAllText($status, "$phase`n$detail")
}

function Property([string]$name) {
    (Get-PnpDeviceProperty -InstanceId $Instance -KeyName "DEVPKEY_Device_$name").Data
}

function Wait-Driver([string]$inf, [string]$service) {
    $deadline = [DateTime]::UtcNow.AddSeconds(12)
    do {
        try {
            if ((Property DriverInfPath) -eq $inf -and (Property Service) -eq $service -and (Property ProblemCode) -eq 0) {
                return
            }
        } catch {}
        Start-Sleep -Milliseconds 300
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Windows did not start the adapter with $inf."
}

function Install-Model($inf, $description, $class) {
    $result = [BarrotBinding]::Select($Instance, (Join-Path $infRoot $inf), $description, $class, $true)
    if (-not $result) { throw "Windows could not select the driver model in $inf." }
    if ($result -match 'restart=True$') {
        pnputil /restart-device $Instance | Out-Null
        if ($LASTEXITCODE) { throw 'Windows could not restart the Bluetooth adapter.' }
    }
}

function Open-DeviceParameters {
    $path = "SYSTEM\CurrentControlSet\Enum\$Instance\Device Parameters"
    $key = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey($path, $true)
    if (-not $key) { throw 'Windows did not expose the adapter interface registry key.' }
    return $key
}

function Restore-Adapter($saved) {
    $key = Open-DeviceParameters
    try {
        if ($saved.HadInterfaces) {
            $key.SetValue('DeviceInterfaceGUIDs', [string[]]@($saved.Interfaces), [Microsoft.Win32.RegistryValueKind]::MultiString)
        } else {
            $key.DeleteValue('DeviceInterfaceGUIDs', $false)
        }
    } finally { $key.Dispose() }
    Install-Model $saved.Inf $saved.Description $bluetoothClass
    Wait-Driver $saved.Inf 'BTHUSB'
    [IO.File]::Delete($journal)
}

try {
    New-Item -ItemType Directory -Path $run -Force | Out-Null
    if ($Instance -notmatch '^USB\\(?:VID_33FA&PID_001[02]|VID_0A12&PID_0001)\\[A-Za-z0-9&_.-]+$') {
        throw 'Select a supported Bluetooth USB adapter.'
    }
    try { $locked = $mutex.WaitOne(0) }
    catch [Threading.AbandonedMutexException] { $locked = $true }
    if (-not $locked) { throw 'Another OpenLDAC session is using the adapter.' }
    $null = Get-PnpDevice -PresentOnly -InstanceId $Instance
    Add-Type -Path (Join-Path $PSScriptRoot 'BarrotBinding.cs')

    $saved = $null
    if (Test-Path -LiteralPath $journal) {
        $saved = Get-Content -LiteralPath $journal -Raw | ConvertFrom-Json
        if ($saved.Instance -ne $Instance -or $saved.Inf -notmatch '^(?:oem[0-9]+|bth)\.inf$' -or -not $saved.Description) {
            throw 'The saved adapter recovery record belongs to another device or is invalid.'
        }
    }
    if ($Action -eq 'restore') {
        if (-not $saved) { throw 'There is no OpenLDAC driver installation to restore.' }
        $restore = $true
    } else {
        if ($Action -ne 'prepare' -and (-not $Address -or -not (Test-Path -LiteralPath $engine))) {
            throw 'Select headphones and rebuild the application bundle if the audio engine is missing.'
        }
        if ($Action -ne 'prepare') {
            if ($Codec -ne 'ldac' -and -not (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'openldac-sbc.dll'))) {
                throw 'The Windows bundle is missing the SBC encoder.'
            }
            $mix = & $engine --audio-format
            if ($LASTEXITCODE -or $mix -notlike '*supported (*') {
                throw 'Choose a 48 kHz stereo output in Windows Sound settings before starting playback.'
            }
        }
        Write-State 'preparing' 'Preparing the selected Bluetooth adapter…'
        if (-not $saved) {
            $originalInf = Property DriverInfPath
            $description = Property DriverDesc
            if ($originalInf -notmatch '^(?:oem[0-9]+|bth)\.inf$' -or (Property Service) -ne 'BTHUSB') {
                throw 'The adapter needs a restorable Windows Bluetooth driver before OpenLDAC can use it.'
            }
            if ((Get-AuthenticodeSignature (Join-Path $env:windir 'System32/drivers/winusb.sys')).Status -ne 'Valid' -or
                -not [BarrotBinding]::Select($Instance, (Join-Path $infRoot $originalInf), $description, $bluetoothClass, $false)) {
                throw 'Windows could not verify the driver and its restore model.'
            }
            if ($originalInf -ne 'bth.inf') {
                $backup = Join-Path $root "driver-backup/$originalInf"
                New-Item -ItemType Directory -Path $backup -Force | Out-Null
                pnputil /export-driver $originalInf $backup | Out-Null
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
                $saved = @{ Instance = $Instance; Inf = $originalInf; Description = $description; HadInterfaces = $hadInterfaces; Interfaces = $before }
                $temp = "$journal.$Session.tmp"
                [IO.File]::WriteAllText($temp, ($saved | ConvertTo-Json -Compress))
                [IO.File]::Move($temp, $journal)
                $restore = $true
                $key.SetValue('DeviceInterfaceGUIDs', [string[]]@($before + $interfaceGuid | Select-Object -Unique), [Microsoft.Win32.RegistryValueKind]::MultiString)
            } finally { $key.Dispose() }
            Install-Model 'winusb.inf' 'WinUsb Device' $usbClass
        } else {
            $restore = $true
        }
        Wait-Driver 'winusb.inf' 'WINUSB'
        if ($Action -eq 'prepare') {
            $restore = (Test-Path -LiteralPath $stop) -or -not (Get-Process -Id $Owner -ErrorAction SilentlyContinue)
        } else {
            $lines = pnputil /enum-devices /instanceid $Instance /interfaces
            $path = foreach ($line in $lines) {
                if ($line -match '(\\\\\?\\USB#[^\r\n]+#\{f6a2782c-9474-47ff-9798-df1d9e95a6b7\})') { $Matches[1]; break }
            }
            if (-not $path) { throw 'Windows did not register the OpenLDAC WinUSB interface.' }
            $quote = { param($s) '"' + $s + '"' }
            $arguments = if ($Action -eq 'pair') { @((&$quote $path),'--pair',$Address,'--yes') } else { @((&$quote $path),'--avdtp',$Address) }
            $arguments += @('--loopback', $Bitrate, '--codec', $Codec, '--stop-file', (&$quote $stop), '--bitrate-file', (&$quote (Join-Path $run 'bitrate')))
            if (-not (Test-Path -LiteralPath $stop) -and (Get-Process -Id $Owner -ErrorAction SilentlyContinue)) {
                Write-State 'connecting' 'Connecting to the selected headphones…'
                $player = Start-Process -FilePath $engine -ArgumentList $arguments -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $run 'audio.log') -RedirectStandardError (Join-Path $run 'error.log')
                $stopAt = $null
                while (-not $player.WaitForExit(250)) {
                    if ((Test-Path -LiteralPath $stop) -or -not (Get-Process -Id $Owner -ErrorAction SilentlyContinue)) {
                        if (-not $stopAt) {
                            $stopAt = [DateTime]::UtcNow.AddSeconds(70)
                            if (-not (Test-Path -LiteralPath $stop)) { [IO.File]::WriteAllText($stop, '') }
                        }
                        if ([DateTime]::UtcNow -ge $stopAt) { $player.Kill(); $player.WaitForExit(); break }
                    }
                }
                if ($player.ExitCode -and -not $stopAt) {
                    $message = Get-Content -LiteralPath (Join-Path $run 'error.log') -Tail 1
                    if ($message) { throw $message }
                    throw "The audio engine stopped with error $($player.ExitCode)."
                }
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
                    try {
                        if (-not (Test-Path -LiteralPath $stop)) { [IO.File]::WriteAllText($stop, '') }
                    } catch {}
                    if (-not $player.WaitForExit(70000)) { $player.Kill(); $player.WaitForExit() }
                }
            } finally { $player.Dispose() }
        }
    } catch {
        $errorMessage = "The audio engine did not stop cleanly. $($_.Exception.Message)"
    } finally {
        if ($restore -and $saved) {
            try { Write-State 'restoring' 'Restoring Windows Bluetooth…' } catch {}
            try { Restore-Adapter $saved }
            catch { $errorMessage = "Windows Bluetooth needs recovery. $($_.Exception.Message)" }
        }
        try {
            if ($errorMessage) { Write-State 'error' $errorMessage }
            elseif ($Action -eq 'prepare' -and -not $restore) { Write-State 'installed' 'WinUSB is installed on the selected adapter.' }
            else { Write-State 'stopped' 'Windows Bluetooth is ready.' }
        } finally {
            if ($locked) { $mutex.ReleaseMutex() }
            $mutex.Dispose()
        }
    }
}
if ($errorMessage) { exit 1 }
