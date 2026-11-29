$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationCore, PresentationFramework, WindowsBase
$framework = Join-Path $env:windir 'Microsoft.NET/Framework64/v4.0.30319'
$references = @('System.dll', 'System.Xaml.dll') | ForEach-Object { Join-Path $framework $_ }
$references += @('PresentationCore.dll','PresentationFramework.dll','WindowsBase.dll') | ForEach-Object { Join-Path $framework "WPF/$_" }
Add-Type -Path (Join-Path $PSScriptRoot 'branding/BrandMotion.cs') -ReferencedAssemblies $references
$type = [AppDomain]::CurrentDomain.GetAssemblies() | ForEach-Object { $_.GetType('BrandVisuals', $false) } | Where-Object { $null -ne $_ } | Select-Object -First 1
if (-not $type) { throw 'Brand vector renderer could not be loaded.' }
$flags = [Reflection.BindingFlags]'Static,NonPublic'
$signal = $type.GetMethod('Signal', $flags).Invoke($null, @([double]0))
$sizes = 16, 24, 32, 48, 64, 128, 256
$images = foreach ($size in $sizes) {
    $bitmap = $type.GetMethod('Icon', $flags).Invoke($null, @($signal, [int]$size))
    $encoder = [Windows.Media.Imaging.PngBitmapEncoder]::new()
    $encoder.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bitmap))
    $memory = [IO.MemoryStream]::new()
    try { $encoder.Save($memory); ,$memory.ToArray() }
    finally { $memory.Dispose() }
}
$file = [IO.File]::Create((Join-Path $PSScriptRoot 'OpenLDAC.ico'))
$writer = [IO.BinaryWriter]::new($file)
try {
    $writer.Write([uint16]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]$sizes.Length)
    $offset = 6 + 16 * $sizes.Length
    for ($index = 0; $index -lt $sizes.Length; $index++) {
        $edge = [byte]($sizes[$index] % 256)
        $writer.Write($edge)
        $writer.Write($edge)
        $writer.Write([uint16]0)
        $writer.Write([uint16]1)
        $writer.Write([uint16]32)
        $writer.Write([uint32]$images[$index].Length)
        $writer.Write([uint32]$offset)
        $offset += $images[$index].Length
    }
    foreach ($bytes in $images) { $writer.Write([byte[]]$bytes) }
} finally { $writer.Dispose() }
