[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $Inf2Cat,
    [Parameter(Mandatory)][string] $BuildDirectory,
    [Parameter(Mandatory)][string] $OutputDirectory,
    [ValidatePattern('^[A-Z0-9_]+(?:,[A-Z0-9_]+)*$')]
    [string] $WindowsVersions = '10_CO_X64,10_NI_X64,10_GE_X64'
)

$ErrorActionPreference = 'Stop'
$tool = (Resolve-Path -LiteralPath $Inf2Cat).Path
$build = (Resolve-Path -LiteralPath $BuildDirectory).Path
$output = (New-Item -ItemType Directory -Force -Path $OutputDirectory).FullName
$stage = (New-Item -ItemType Directory -Path (Join-Path $output ([Guid]::NewGuid().ToString('N')))).FullName
$cabName = 'OpenLDAC-native-signing.cab'
$packages = 'OpenLdacProfileProbe', 'OpenLdacRender'
$extensions = 'inf', 'sys', 'pdb', 'cat'
$makecab = Join-Path ([Environment]::SystemDirectory) 'makecab.exe'

try {
    $directives = @(
        '.OPTION EXPLICIT'
        ".Set CabinetNameTemplate=$cabName"
        '.Set DiskDirectoryTemplate=.'
        '.Set CompressionType=MSZIP'
        '.Set Cabinet=ON'
        '.Set Compress=ON'
    )
    foreach ($name in $packages) {
        $package = (New-Item -ItemType Directory -Path (Join-Path $stage $name)).FullName
        foreach ($extension in 'inf', 'sys', 'pdb') {
            Copy-Item -LiteralPath (Join-Path $build "$name.$extension") -Destination $package
        }
        & $tool "/driver:$package" "/os:$WindowsVersions" /uselocaltime
        if ($LASTEXITCODE -or -not (Test-Path -LiteralPath (Join-Path $package "$name.cat") -PathType Leaf)) {
            throw "Could not generate a catalog for $name."
        }
        $directives += ".Set DestinationDir=$name"
        foreach ($extension in $extensions) {
            $directives += "$name\$name.$extension"
        }
    }
    Set-Content -LiteralPath (Join-Path $stage 'submission.ddf') -Value $directives -Encoding Ascii
    Push-Location -LiteralPath $stage
    try {
        $log = & $makecab /V1 /F submission.ddf
        if ($LASTEXITCODE) {
            $log | Write-Host
            throw 'Could not create the native signing cabinet.'
        }
    } finally {
        Pop-Location
    }
    $destination = Join-Path $output $cabName
    [IO.File]::Copy((Join-Path $stage $cabName), $destination, $true)
    Get-Item -LiteralPath $destination
} finally {
    # Remove only the files created for this invocation.
    foreach ($name in $packages) {
        $package = Join-Path $stage $name
        if ([IO.Directory]::Exists($package)) {
            foreach ($extension in $extensions) { [IO.File]::Delete((Join-Path $package "$name.$extension")) }
            [IO.Directory]::Delete($package)
        }
    }
    foreach ($file in 'submission.ddf', 'setup.inf', 'setup.rpt', $cabName) {
        [IO.File]::Delete((Join-Path $stage $file))
    }
    [IO.Directory]::Delete($stage)
}
