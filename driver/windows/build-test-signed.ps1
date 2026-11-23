#Requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $SignTool,
    [Parameter(Mandatory)][string] $Inf2Cat,
    [Parameter(Mandatory)][string] $BuildDirectory,
    [Parameter(Mandatory)][string] $OutputArchive
)

$ErrorActionPreference = 'Stop'
$sign = (Resolve-Path -LiteralPath $SignTool).Path
$catalog = (Resolve-Path -LiteralPath $Inf2Cat).Path
$build = (Resolve-Path -LiteralPath $BuildDirectory).Path
$archive = [IO.Path]::GetFullPath($OutputArchive, $PWD.ProviderPath)
$parent = (Get-Item -LiteralPath ([IO.Path]::GetDirectoryName($archive))).FullName
if ([IO.Path]::GetExtension($archive) -ne '.zip') { throw 'Specify a ZIP output file.' }
$work = (New-Item -ItemType Directory -Path (Join-Path $parent ([Guid]::NewGuid().ToString('N')))).FullName
$packages = 'OpenLdacProfileProbe', 'OpenLdacRender'
$clients = 'profile-service.exe', 'profile-tone.exe', 'install-lab-service.ps1', 'read-probe.ps1'
$keyFile = Join-Path $work 'temporary-key.pfx'
$publicFile = Join-Path $work 'OpenLDAC-Lab-Test.cer'
$zipFile = Join-Path $work 'OpenLDAC-test-signed.zip'
$key = [Security.Cryptography.RSA]::Create(3072)
$certificate = $null

try {
    # Create a fresh test certificate in memory. The signing PC's trust stores are untouched.
    $request = [Security.Cryptography.X509Certificates.CertificateRequest]::new(
        'CN=OpenLDAC Lab Test', $key, [Security.Cryptography.HashAlgorithmName]::SHA256,
        [Security.Cryptography.RSASignaturePadding]::Pkcs1)
    $usage = [Security.Cryptography.OidCollection]::new()
    $null = $usage.Add([Security.Cryptography.Oid]::new('1.3.6.1.5.5.7.3.3'))
    $request.CertificateExtensions.Add(
        [Security.Cryptography.X509Certificates.X509EnhancedKeyUsageExtension]::new($usage, $true))
    $request.CertificateExtensions.Add(
        [Security.Cryptography.X509Certificates.X509KeyUsageExtension]::new('DigitalSignature', $true))
    $now = [DateTimeOffset]::UtcNow
    $certificate = $request.CreateSelfSigned($now.AddMinutes(-10), $now.AddMonths(6))
    $password = [Convert]::ToHexString([Security.Cryptography.RandomNumberGenerator]::GetBytes(32))
    [IO.File]::WriteAllBytes($keyFile, $certificate.Export('Pfx', $password))
    [IO.File]::WriteAllBytes($publicFile, $certificate.Export('Cert'))

    foreach ($name in $packages) {
        $directory = (New-Item -ItemType Directory -Path (Join-Path $work $name)).FullName
        foreach ($extension in 'inf', 'sys', 'pdb') {
            Copy-Item -LiteralPath (Join-Path $build "$name.$extension") -Destination $directory
        }

        # Catalog hashes must be generated from the already signed driver image.
        $driver = Join-Path $directory "$name.sys"
        $catFile = Join-Path $directory "$name.cat"
        & $sign sign /fd SHA256 /f $keyFile /p $password $driver
        if ($LASTEXITCODE) { throw "Could not test-sign $name.sys." }
        & $catalog "/driver:$directory" '/os:10_CO_X64,10_NI_X64,10_GE_X64' /uselocaltime
        if ($LASTEXITCODE -or -not [IO.File]::Exists($catFile)) { throw "Could not catalog $name." }
        & $sign sign /fd SHA256 /f $keyFile /p $password $catFile
        if ($LASTEXITCODE) { throw "Could not test-sign $name.cat." }

        foreach ($file in $driver, $catFile) {
            $signature = Get-AuthenticodeSignature -LiteralPath $file
            if ($signature.SignerCertificate.Thumbprint -ne $certificate.Thumbprint -or
                $signature.Status -notin @('Valid', 'NotTrusted', 'UnknownError')) {
                throw "The test signature could not be verified on $file."
            }
            Write-Output "$([IO.Path]::GetFileName($file)): $($signature.StatusMessage)"
        }
        $cms = [Security.Cryptography.Pkcs.SignedCms]::new()
        $cms.Decode([IO.File]::ReadAllBytes($catFile))
        $cms.CheckSignature($true)
    }

    foreach ($client in $clients) {
        Copy-Item -LiteralPath (Join-Path $build $client) -Destination $work
    }
    $contents = @($packages + $clients | ForEach-Object { Join-Path $work $_ }) + $publicFile
    Compress-Archive -LiteralPath $contents -DestinationPath $zipFile -ErrorAction Stop
    [IO.File]::Copy($zipFile, $archive, $true)
    Write-Output "Test certificate SHA-256: $($certificate.GetCertHashString('SHA256'))"
    Get-Item -LiteralPath $archive
} finally {
    # No private key is published or retained for this test build.
    [IO.File]::Delete($keyFile)
    if ($null -ne $certificate) { $certificate.Dispose() }
    $key.Dispose()
    foreach ($name in $packages) {
        $directory = Join-Path $work $name
        if ([IO.Directory]::Exists($directory)) {
            foreach ($extension in 'inf', 'sys', 'pdb', 'cat') {
                [IO.File]::Delete((Join-Path $directory "$name.$extension"))
            }
            [IO.Directory]::Delete($directory)
        }
    }
    foreach ($file in $clients) { [IO.File]::Delete((Join-Path $work $file)) }
    [IO.File]::Delete($publicFile)
    [IO.File]::Delete($zipFile)
    [IO.Directory]::Delete($work)
}
