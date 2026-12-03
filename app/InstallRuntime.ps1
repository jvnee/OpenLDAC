$ErrorActionPreference = 'Stop'
$env:PSModulePath = Join-Path $PSHOME 'Modules'
$root = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'OpenLDAC'
$administrators = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-544')
$system = [Security.Principal.SecurityIdentifier]::new('S-1-5-18')
$users = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-545')
$ownerRights = [Security.Principal.SecurityIdentifier]::new('S-1-3-4')

function Assert-ProtectedDirectory([string]$path) {
    $directory = Get-Item -LiteralPath $path -Force
    if (-not $directory.PSIsContainer -or ($directory.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'serein runtime path must be an ordinary directory.'
    }
    $acl = $directory.GetAccessControl()
    if (-not $acl.AreAccessRulesProtected -or $acl.GetOwner([Security.Principal.SecurityIdentifier]) -ne $administrators) {
        throw 'An existing serein directory has unexpected permissions.'
    }
    $allowedRead = [int][Security.AccessControl.FileSystemRights]::ReadAndExecute -bor [int][Security.AccessControl.FileSystemRights]::Synchronize
    foreach ($rule in $acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])) {
        if ($rule.AccessControlType -eq 'Allow' -and $rule.IdentityReference -notin @($administrators, $system) -and
            ([int]$rule.FileSystemRights -band (-bnot $allowedRead))) {
            throw 'An existing account can change the serein runtime.'
        }
    }
}

function New-ProtectedDirectory([string]$path) {
    $acl = [Security.AccessControl.DirectorySecurity]::new()
    $acl.SetOwner($administrators)
    $acl.SetAccessRuleProtection($true, $false)
    foreach ($sid in @($administrators, $system, $users, $ownerRights)) {
        $rights = if ($sid -in @($users, $ownerRights)) { 'ReadAndExecute' } else { 'FullControl' }
        $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($sid, $rights, 'ContainerInherit,ObjectInherit', 'None', 'Allow'))
    }
    [IO.Directory]::CreateDirectory($path, $acl) | Out-Null
}

try {
    if ($runtimeId -notmatch '^runtime-[a-f0-9]{32}$' -or -not $expected.ContainsKey('Session.ps1') -or
        -not $expected.ContainsKey('BarrotBinding.cs') -or -not $expected.ContainsKey('openldac-engine.exe')) { exit 2 }
    if (-not [IO.Directory]::Exists($root)) { New-ProtectedDirectory $root }
    Assert-ProtectedDirectory $root
    $runtime = Join-Path $root $runtimeId
    $previous = $null
    if ([IO.Directory]::Exists($runtime)) {
        Assert-ProtectedDirectory $runtime
        $valid = $true
        foreach ($name in $expected.Keys) {
            $file = Get-Item -LiteralPath (Join-Path $runtime $name) -ErrorAction SilentlyContinue
            if (-not $file -or $file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                $valid = $false
                break
            }
            $acl = $file.GetAccessControl()
            $allowedRead = [int][Security.AccessControl.FileSystemRights]::ReadAndExecute -bor [int][Security.AccessControl.FileSystemRights]::Synchronize
            foreach ($rule in $acl.GetAccessRules($true,$true,[Security.Principal.SecurityIdentifier])) {
                if ($rule.AccessControlType -eq 'Allow' -and $rule.IdentityReference -notin @($administrators,$system) -and
                    ([int]$rule.FileSystemRights -band (-bnot $allowedRead))) { $valid = $false }
            }
            if ($acl.GetOwner([Security.Principal.SecurityIdentifier]) -ne $administrators -or
                (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash -ne $expected[$name]) { $valid = $false }
        }
        if ($valid) { exit 0 }
    }
    $staging = Join-Path $root ('staging-' + [Guid]::NewGuid().ToString('N'))
    New-ProtectedDirectory $staging
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        foreach ($name in @('Session.ps1','BarrotBinding.cs','OpenLDACBackground.exe','openldac-engine.exe','openldac-sbc.dll','openldac-aptx.dll','openldac-opus.dll','serein-lhdc-v5.dll')) {
            if (-not $expected.ContainsKey($name)) { continue }
            $file = Join-Path $source $name
            $input = [IO.File]::OpenRead($file)
            try {
                if ($input.Length -gt 16MB) { throw 'Unexpected runtime file size.' }
                $buffer = [IO.MemoryStream]::new()
                try { $input.CopyTo($buffer); $bytes = $buffer.ToArray() } finally { $buffer.Dispose() }
            } finally { $input.Dispose() }
            $digest = [BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')
            if ($digest -ne $expected[$name]) { throw 'Runtime file changed after setup started.' }
            $destination = Join-Path $staging $name
            [IO.File]::WriteAllBytes($destination, $bytes)
            $fileAcl = [IO.File]::GetAccessControl($destination)
            $fileAcl.SetOwner($administrators)
            [IO.File]::SetAccessControl($destination, $fileAcl)
        }
        if ([IO.Directory]::Exists($runtime)) {
            # Retain damaged files for recovery. A running process may prevent the rename.
            $previous = Join-Path $root ('damaged-' + [Guid]::NewGuid().ToString('N'))
            [IO.Directory]::Move($runtime, $previous)
        }
        try { [IO.Directory]::Move($staging, $runtime) }
        catch {
            if ($previous -and -not [IO.Directory]::Exists($runtime)) { [IO.Directory]::Move($previous, $runtime) }
            throw
        }
    } finally { $sha.Dispose() }
} catch { exit 1 }
