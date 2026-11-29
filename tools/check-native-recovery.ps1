$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$source = Get-Content (Join-Path $root 'app/native/Setup.ps1') -Raw
$ast = [scriptblock]::Create($source).Ast
$bootReader = $ast.Find({ param($node) $node -is [Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq 'Read-NativeBoot' },$true)
. ([scriptblock]::Create($bootReader.Extent.Text))
$remove = $ast.Find({
    param($node)
    $node -is [Management.Automation.Language.IfStatementAst] -and
        $node.Clauses[0].Item1.Extent.Text -eq '$Action -eq ''Remove'''
}, $true)
if (-not $remove) { throw 'Removal action missing.' }
# Replace machine operations with deterministic mock functions.
$body = $remove.Clauses[0].Item2.Extent.Text
$body = $body.Substring(1, $body.Length - 2)
$body = $body.Replace("[OpenLdacDeviceSetup]::BindHeadset", 'Bind-TestHeadset')
$body = $body.Replace("[OpenLdacDeviceSetup]::RemoveRender", 'Remove-TestRender')
$body = $body.Replace('& (Join-Path $PSScriptRoot ''install-lab-service.ps1'') -Remove', 'Remove-TestService')
# Static calls have comma-separated arguments, so use mock scriptblocks.
$body = $body.Replace('Bind-TestHeadset($device.InstanceId,$original)', '& $bind $device.InstanceId $original')
$body = $body.Replace('Remove-TestRender($device.InstanceId)', '& $removeRender $device.InstanceId')
$body = $body.Replace('[void]&', '&')
$existing = $true
$serviceName = 'Mock'
$profiles = @([pscustomobject]@{InstanceId='absent-headset'})
$available = @([pscustomobject]@{Instance='absent-headset'})
$roots = @([pscustomobject]@{InstanceId='mock-render'})
function Test-Path { return $true }
function Get-CimInstance { [pscustomobject]@{LastBootUpTime=[DateTime]::new(2026,1,1)} }
function Get-Service { }
function Get-PnpDeviceProperty {
    param($InstanceId,$KeyName)
    if ($script:restored -and $KeyName -eq 'DEVPKEY_Device_DriverInfPath') { return [pscustomobject]@{Data='microsoft_bluetooth_a2dp_src.inf'} }
    if ($script:restored) { [pscustomobject]@{Data='BthA2dp'} }
    else { [pscustomobject]@{Data='OpenLdacProfileProbe'} }
}
function Remove-TestService { if ($script:failService) { throw 'mock service failure' } }
$bind = { param($instance,$inf) $script:restored=$true }
$removeRender = { param($instance) $script:renderRemoved=$true }
$script:restored=$false
$script:renderRemoved=$false
$script:failService=$false
$output = & ([scriptblock]::Create($body))
if (-not $restored -or -not $renderRemoved -or $output -notmatch 'was removed') { throw 'Successful removal failed.' }
$script:restored=$false
$script:renderRemoved=$false
$script:failService=$true
$caught=$false
try { & ([scriptblock]::Create($body)) } catch { $caught=$_.Exception.Message -match 'Recovery is incomplete' }
if (-not $caught -or -not $restored -or -not $renderRemoved) { throw 'Service failure prevented independent recovery.' }
$script:restored=$false
$script:failService=$false
$available=@()
$caught=$false
try { & ([scriptblock]::Create($body)) } catch { $caught=$_.Exception.Message -match 'Recovery is incomplete' }
if (-not $caught -or $restored) { throw 'An absent device was falsely reported restored.' }
'Mock removal checks passed. No drivers, services or certificates changed.'
