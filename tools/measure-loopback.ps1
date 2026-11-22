param(
    [ValidateRange(1, 30)] [int] $Seconds = 3,
    [switch] $TestTone
)

$ErrorActionPreference = 'Stop'
if (-not ('OpenLdac.LoopbackProbe' -as [type])) {
    Add-Type -Path (Join-Path $PSScriptRoot 'LoopbackProbe.cs')
}

if (-not $TestTone) {
    [OpenLdac.LoopbackProbe]::Run($Seconds)
    return
}

$wave = [IO.MemoryStream]::new()
$writer = [IO.BinaryWriter]::new($wave)
$player = [System.Media.SoundPlayer]::new($wave)
try {
    $rate = 48000
    $frames = $rate * ($Seconds + 2)
    $samples = [byte[]]::new($frames * 2)
    # The 440 Hz waveform repeats every 1,200 frames at 48 kHz.
    $period = [byte[]]::new(2400)
    for ($frame = 0; $frame -lt 1200; $frame++) {
        $value = [int16](1638 * [Math]::Sin(2 * [Math]::PI * 440 * $frame / $rate))
        [BitConverter]::GetBytes($value).CopyTo($period, $frame * 2)
    }
    for ($offset = 0; $offset -lt $samples.Length; $offset += $period.Length) {
        $period.CopyTo($samples, $offset)
    }

    $writer.Write([Text.Encoding]::ASCII.GetBytes('RIFF'))
    $writer.Write([int](36 + $samples.Length))
    $writer.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt '))
    $writer.Write([int]16)
    $writer.Write([int16]1) # PCM
    $writer.Write([int16]1) # mono
    $writer.Write([int]$rate)
    $writer.Write([int]($rate * 2))
    $writer.Write([int16]2)
    $writer.Write([int16]16)
    $writer.Write([Text.Encoding]::ASCII.GetBytes('data'))
    $writer.Write([int]$samples.Length)
    $writer.Write($samples)
    $writer.Flush()
    $wave.Position = 0

    $player.Load()
    $player.Play()
    Start-Sleep -Milliseconds 250
    [OpenLdac.LoopbackProbe]::Run($Seconds)
} finally {
    $player.Stop()
    $player.Dispose()
    $writer.Dispose()
}
