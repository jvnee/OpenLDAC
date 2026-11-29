[CmdletBinding()]
param([switch] $History)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$patterns = @{
    'private key' = '-----BEGIN (RSA |OPENSSH |EC |DSA )?PRIVATE KEY-----'
    'GitHub token' = 'gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{30,}'
    'API token' = 'sk-[A-Za-z0-9_-]{24,}|xox[baprs]-[A-Za-z0-9-]{20,}'
    'AWS access key' = 'AKIA[0-9A-Z]{16}'
    'machine path' = '[A-Za-z]:[\\/]Users[\\/][^\\/\s"<>]+'
    'machine name' = 'DESKTOP-[A-Z0-9]{5,15}'
}
$findings = [Collections.Generic.List[string]]::new()
Push-Location $root
try {
    $files = @(git ls-files --cached --others --exclude-standard)
    foreach ($path in $files) {
        if ($path -match '(?i)(^|/)(\.env|id_rsa|id_ed25519)$|\.(pfx|p12|pem|key)$') {
            $findings.Add("Sensitive-looking file: $path")
        }
        $full = Join-Path $root $path
        if (-not (Test-Path -LiteralPath $full -PathType Leaf)) { continue }
        if ($path -match '\.(jpg|jpeg|png|gif|ico|woff2?)$') { continue }
        $content = [IO.File]::ReadAllText($full)
        foreach ($kind in $patterns.Keys) {
            if ($content -cmatch $patterns[$kind]) { $findings.Add("${kind}: $path (value withheld)") }
        }
    }
    if ($History) {
        $publicRefs = @('main') + @(git for-each-ref --format='%(refname)' refs/tags)
        foreach ($kind in $patterns.Keys) {
            $commits = @(git log @publicRefs --format='%h' "-G$($patterns[$kind])" -- .)
            if ($LASTEXITCODE) { throw 'Could not scan Git history.' }
            if ($commits.Count) { $findings.Add("Historical ${kind}: $($commits -join ', ') (values withheld)") }
        }
    }
    if ($findings.Count) { throw ($findings -join [Environment]::NewLine) }
    "Scanned $($files.Count) public source files. No matching credentials, private-key files, machine paths, or desktop names."
    if ($History) { 'The same patterns passed across main-branch and public-tag history.' }
    'Windows API calls, public documentation links, and the GitHub author identity remain part of the project.'
} finally { Pop-Location }
