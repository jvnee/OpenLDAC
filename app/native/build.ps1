[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $ProfilePackage,
    [Parameter(Mandatory)][string] $RenderPackage,
    [Parameter(Mandatory)][string] $ServiceBinary,
    [string] $SbcEncoder,
    [string] $AptxEncoder,
    [string] $SonyEncoder,
    [string] $AacEncoder,
    [string] $LhdcEncoder,
    [string] $OutputDirectory = 'target/release-native',
    [string] $Version = '0.1.0-preview.4'
)
$ErrorActionPreference='Stop'
if ($Version -notmatch '^\d+\.\d+\.\d+(-[a-z0-9.]+)?$') { throw 'Use a release version.' }
$repo=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$profile=(Resolve-Path -LiteralPath $ProfilePackage).Path
$render=(Resolve-Path -LiteralPath $RenderPackage).Path
$service=(Resolve-Path -LiteralPath $ServiceBinary).Path
$output=[IO.Path]::GetFullPath($OutputDirectory,$PWD.ProviderPath)
New-Item -ItemType Directory -Force -Path $output | Out-Null
$stage=Join-Path $output ('payload-'+[Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stage | Out-Null
try {
    foreach ($pair in @(@('OpenLdacProfileProbe',$profile),@('OpenLdacRender',$render))) {
        $name=$pair[0]; $source=$pair[1]
        $destination=New-Item -ItemType Directory -Path (Join-Path $stage $name)
        foreach ($extension in 'inf','sys','cat') {
            Copy-Item -LiteralPath (Join-Path $source "$name/$name.$extension") -Destination $destination
        }
        Copy-Item -LiteralPath (Join-Path $source 'OpenLDAC-Lab-Test.cer') -Destination (Join-Path $destination 'test.cer')
    }
    Copy-Item -LiteralPath $service -Destination (Join-Path $stage 'profile-service.exe')
    if($SbcEncoder){Copy-Item -LiteralPath (Resolve-Path -LiteralPath $SbcEncoder).Path -Destination (Join-Path $stage 'openldac-sbc.dll');Copy-Item -LiteralPath (Join-Path $repo 'vendor/sbc/LICENSE') -Destination (Join-Path $stage 'SBC-LICENSE.txt')}
    if($AptxEncoder){
        Copy-Item -LiteralPath (Resolve-Path -LiteralPath $AptxEncoder).Path -Destination (Join-Path $stage 'openldac-aptx.dll')
        Copy-Item -LiteralPath (Join-Path $repo 'vendor/aptx/COPYING') -Destination (Join-Path $stage 'APTX-LICENSE.txt')
        $aptxSource=New-Item -ItemType Directory -Path (Join-Path $stage 'aptx-source')
        foreach($name in 'freeaptx.c','freeaptx.h','exports.def','COPYING','README.md'){Copy-Item -LiteralPath (Join-Path $repo ('vendor/aptx/'+$name)) -Destination $aptxSource}
    }
    if($SonyEncoder){
        $sony=(Resolve-Path -LiteralPath $SonyEncoder).Path
        Copy-Item -LiteralPath $sony -Destination (Join-Path $stage 'serein-sony-ldac.dll')
        foreach($name in 'SONY-LDAC-LICENSE.txt','SONY-LDAC-SOURCE.txt','sony-ldac-upstream-source.zip','serein_ldac.c') {
            Copy-Item -LiteralPath (Join-Path (Split-Path -Parent $sony) $name) -Destination $stage
        }
        $sonyNotice=Join-Path (Split-Path -Parent $sony) 'SONY-LDAC-NOTICE.txt'
        if(Test-Path -LiteralPath $sonyNotice){Copy-Item -LiteralPath $sonyNotice -Destination $stage}
    }
    if($AacEncoder){
        $aac=(Resolve-Path -LiteralPath $AacEncoder).Path
        $aacBundle=Split-Path -Parent $aac
        foreach($required in 'AAC-LICENSE.txt','aac-source'){
            if(-not(Test-Path -LiteralPath (Join-Path $aacBundle $required))){throw 'The AAC encoder requires its license and complete source bundle.'}
        }
        Copy-Item -LiteralPath $aac -Destination (Join-Path $stage 'serein-aac.dll')
        Copy-Item -LiteralPath (Join-Path $aacBundle 'AAC-LICENSE.txt') -Destination $stage
        Copy-Item -LiteralPath (Join-Path $aacBundle 'aac-source') -Destination $stage -Recurse
    }
    if($LhdcEncoder){
        $lhdc=(Resolve-Path -LiteralPath $LhdcEncoder).Path
        Copy-Item -LiteralPath $lhdc -Destination (Join-Path $stage 'serein-lhdc-v5.dll')
        foreach($name in 'LHDC-V5-LICENSE.txt','LHDC-V5-NOTICE.txt','LHDC-V5-SOURCE.txt','lhdc-v5-upstream-source.zip','serein_lhdc.c'){
            Copy-Item -LiteralPath (Join-Path (Split-Path -Parent $lhdc) $name) -Destination $stage
        }
    }
    Copy-Item -LiteralPath (Join-Path $repo 'driver/windows/install-lab-service.ps1') -Destination $stage
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Setup.ps1'),(Join-Path $PSScriptRoot 'DeviceSetup.cs') -Destination $stage
    & (Join-Path $repo 'tools/check-release-privacy.ps1') -Directory $stage
    $files=@(Get-ChildItem $stage -Recurse -File | Sort-Object FullName | ForEach-Object {
        [ordered]@{path=$_.FullName.Substring($stage.Length+1).Replace('\','/');sha256=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash}
    })
    [ordered]@{version=$Version;platform='windows-x64';profile='A2DP Audio Sink';files=$files} | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $stage 'manifest.json') -Encoding UTF8
    $payload=Join-Path $output 'payload.zip'
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $payload -Force
    $framework=Join-Path $env:windir 'Microsoft.NET/Framework64/v4.0.30319'
    $references=@('System.Xaml.dll','System.ServiceProcess.dll','System.IO.Compression.dll','System.IO.Compression.FileSystem.dll','System.Windows.Forms.dll','System.Drawing.dll','System.Net.Http.dll','System.Web.Extensions.dll') | ForEach-Object { "/reference:$(Join-Path $framework $_)" }
    $references+=@('WindowsBase.dll','PresentationCore.dll','PresentationFramework.dll') | ForEach-Object { "/reference:$(Join-Path $framework "WPF/$_")" }
    $exe=Join-Path $output "serein-Setup-$Version.exe"
    $notices = Join-Path $repo 'release/THIRD_PARTY_NOTICES.txt'
    $versionSource = Join-Path $output 'ReleaseVersion.cs'
    'internal static class ReleaseVersion {{ public const string Value = "{0}"; }}' -f $Version | Set-Content -LiteralPath $versionSource -Encoding UTF8
    $sources = @('SetupApp.cs', 'SetupRunner.cs', 'DeviceSetup.cs', 'DesktopCompanion.cs', 'OutputSwitching.cs', 'DesktopPreferences.cs', 'DesktopShortcuts.cs', 'DesktopStartup.cs', 'DesktopActivation.cs', 'DesktopSettingsPanel.cs','StabilityTuner.cs','StabilityTunerPanel.cs', 'PlaybackStatus.cs', 'PlaybackControl.cs', 'PlaybackPanel.cs', 'SonyControl.cs', 'CompatibilityReport.cs' | ForEach-Object { Join-Path $PSScriptRoot $_ }) + $versionSource
    $sources += Join-Path $repo 'app/branding/BrandMotion.cs'
    $sources += Join-Path $repo 'app/HeadphoneBattery.cs'
    & (Join-Path $framework 'csc.exe') /nologo /target:winexe /platform:x64 /optimize+ @references "/out:$exe" "/resource:$payload,payload.zip" "/resource:$PSScriptRoot/Setup.xaml,Setup.xaml" "/resource:$repo/LICENSE,LICENSE.txt" "/resource:$notices,THIRD_PARTY_NOTICES.txt" "/win32icon:$repo/app/serein.ico" @sources
    if ($LASTEXITCODE) { throw 'The native setup build failed.' }
    $check=Start-Process -FilePath $exe -ArgumentList '--verify' -PassThru -Wait
    if ($check.ExitCode) { throw 'The embedded package verification failed.' }
    Copy-Item -LiteralPath (Join-Path $repo 'docs/SETUP.md') -Destination (Join-Path $output 'SETUP.md')
    Copy-Item -LiteralPath (Join-Path $repo 'LICENSE') -Destination $output
    Get-FileHash -LiteralPath $exe -Algorithm SHA256 | ForEach-Object { '{0}  {1}' -f $_.Hash.ToLowerInvariant(),[IO.Path]::GetFileName($_.Path) } | Set-Content (Join-Path $output 'SHA256SUMS.txt') -Encoding ASCII
    Get-Item -LiteralPath $exe
} finally {
    if ([IO.Path]::GetFullPath($stage).StartsWith($output+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)) { Remove-Item -LiteralPath $stage -Recurse -Force }
}
