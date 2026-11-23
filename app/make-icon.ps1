$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationCore, WindowsBase

[xml]$xaml = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'Main.xaml') -Raw
$mark = $xaml.SelectNodes("//*[local-name()='Path']") | Where-Object {
    $_.GetAttribute('Name', 'http://schemas.microsoft.com/winfx/2006/xaml') -eq 'AppMark'
} | Select-Object -First 1
if (-not $mark) { throw 'Application mark is missing.' }
$geometry = [Windows.Media.Geometry]::Parse($mark.Data)
$pen = [Windows.Media.Pen]::new([Windows.Media.Brushes]::White, 2.6)
$pen.StartLineCap = $pen.EndLineCap = [Windows.Media.PenLineCap]::Round
$pen.LineJoin = [Windows.Media.PenLineJoin]::Round
$sizes = 16, 24, 32, 48, 64, 128, 256
$images = foreach ($size in $sizes) {
    $visual = [Windows.Media.DrawingVisual]::new()
    $drawing = $visual.RenderOpen()
    $drawing.PushTransform([Windows.Media.ScaleTransform]::new($size / 40.0, $size / 40.0))
    $drawing.DrawRoundedRectangle([Windows.Media.SolidColorBrush]::new([Windows.Media.Color]::FromRgb(31,31,31)), $null,
        [Windows.Rect]::new(0, 0, 40, 40), 9, 9)
    $drawing.PushTransform([Windows.Media.TranslateTransform]::new(4, 5))
    $drawing.DrawGeometry($null, $pen, $geometry)
    $drawing.Close()
    $bitmap = [Windows.Media.Imaging.RenderTargetBitmap]::new($size, $size, 96, 96, [Windows.Media.PixelFormats]::Pbgra32)
    $bitmap.Render($visual)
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
