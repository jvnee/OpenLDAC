[CmdletBinding()]
param([Parameter(Mandatory)][string] $Payload)
$ErrorActionPreference='Stop'
$root=Join-Path ([IO.Path]::GetTempPath()) ('openldac-check-'+[Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $root | Out-Null
try {
    Expand-Archive -LiteralPath $Payload -DestinationPath $root
    foreach ($name in 'Setup.ps1','install-lab-service.ps1') {
        $tokens=$null; $errors=$null
        [void][Management.Automation.Language.Parser]::ParseFile((Join-Path $root $name),[ref]$tokens,[ref]$errors)
        if ($errors.Count) { throw "PowerShell syntax failed: $name" }
    }
    $manifest=Get-Content (Join-Path $root 'manifest.json') -Raw | ConvertFrom-Json
    foreach ($entry in $manifest.files) {
        if ((Get-FileHash -LiteralPath (Join-Path $root $entry.path)).Hash -ne $entry.sha256) { throw "Invalid payload: $($entry.path)" }
    }
    # The corrupt-file check must fail before any native API or machine change.
    Add-Content -LiteralPath (Join-Path $root 'profile-service.exe') -Value 'corrupt'
    $output=& powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'Setup.ps1') -Action Check 2>&1 | Out-String
    if ($LASTEXITCODE -eq 0 -or $output -notmatch 'Package verification failed') { throw 'Setup did not reject a corrupt service binary.' }
    'Package hashes, PowerShell parsing, and corrupt-payload rejection passed. No drivers or certificates were changed.'
} finally {
    $temp=[IO.Path]::GetFullPath([IO.Path]::GetTempPath())
    if ([IO.Path]::GetFullPath($root).StartsWith($temp,[StringComparison]::OrdinalIgnoreCase) -and (Split-Path $root -Leaf) -like 'openldac-check-*') { Remove-Item -LiteralPath $root -Recurse -Force }
}
