# Playback settings

These controls are in the local development build. The published preview.4
installer still uses the fixed 990 kbps preset. Changing these settings requires
the updated desktop app and playback service; it does not require a new kernel
driver. Installation and driver-signing requirements remain unchanged.

## Sound quality

**Automatic** starts at the highest tier the media channel permits. Isolated slow
packets are filtered out. Sustained or recurring pressure lowers quality one tier;
frame loss, a clock reset or a severe delivery stall can trigger a downshift in
one active measurement window. Thirty healthy active windows allow an upward
retry. If that retry fails before proving stable, the next wait increases to 60,
then 120 healthy windows. Silence does not count toward recovery. A reconnect
retains the reduced tier for that device. Delivery timeouts also reduce the tier
used on reconnect; unplugging or stopping playback does not.

The service watches send duration, scheduling lateness, dropped encoded frames
and buffer clock resets. These indicate delivery pressure, including a busy PC;
they are not measurements of radio signal strength.

Choose **High**, **Balanced** or **Low** to lock a tier. At 48/96 kHz these are
990, 660 and 330 kbps; at 44.1/88.2 kHz they are 909, 606 and 303 kbps. A media
channel that cannot fit a tier imposes a lower limit. The app shows the effective
encoding tier separately from measured payload throughput.

Quality changes apply at encoding frame boundaries. Existing queued frames keep
their original tier and order. LDAC remains lossy at every setting.

## Latency options

| Preset | Capture reserve | Sender reserve | Use |
| --- | --- | --- | --- |
| Stable (default) | 40 ms | About 32 ms | More protection against PC scheduling stalls |
| Balanced | 25 ms | About 20 ms | A smaller software reserve |
| Responsive | 15 ms | About 10 ms | Less buffering, with less protection against stalls |

These are software buffer targets, not measured end-to-end latency. Windows,
Bluetooth transport and headphone buffering add delay. Changing a latency preset
reconnects playback. Choose Stable if smaller reserves cause interruptions.

## Audio format

Choose the source rate or explicitly select 44.1, 48, 88.2 or 96 kHz. Windows
converts captured audio to the selected rate before LDAC negotiation. The
headphones must advertise that format. Sample-rate changes briefly reconnect
playback; unsupported formats are reported rather than silently relabelled.

PCM processing depth can retain source precision or quantize to a 16-, 24- or
32-bit grid before encoding. This is not the Bluetooth codec's bitstream depth.
Converting a 16-bit source to 24 or 32 bits does not restore missing detail.
Increasing sample rate does not add information to the source either.

## Voice-quality comparison

The narrow and wide previews mix to mono and filter the sound to approximate
the bandwidth associated with 8 kHz and 16 kHz voice playback. They use 16-bit
processing. They are bandwidth comparisons, not CVSD or mSBC codec emulations.
The connection continues to carry LDAC stereo packets with identical left/right
audio, and the measured Bluetooth bitrate still reports LDAC throughput.
No microphone, pairing or Windows hands-free setting is changed. Select Off to
restore full stereo.

Windows Classic Bluetooth hands-free output operates in mono, with CVSD at
8 kHz or mSBC at 16 kHz. See Microsoft's
[communications format guide](https://learn.microsoft.com/windows/win32/coreaudio/communications-audio-format-capabilities).

## Saved settings and recovery

Quality, latency and the playback pause state are saved separately for each
configured headset. They survive an app or service restart. The service stores
validated preferences in a protected machine registry location; the desktop app
can change playback preferences without gaining driver-installation privileges.

**Pause playback** stops automatic audio delivery until **Resume playback** is
selected, including after a restart. It does not remove pairing or drivers.
**Reconnect** requests a fresh audio connection while keeping the headphones on.
Automatic recovery uses bounded retries and Windows device notifications. It
does not repeatedly replace drivers or create new Bluetooth pairings.

Left-click or right-click the tray icon for the compact playback panel. Its
three-dot menu contains reconnect, diagnostics, updates, reports and **Exit app**.
Detailed latency settings remain in the full window.
Closing the desktop app leaves the Windows service running. Playback preferences
continue to apply while the app is closed.

## Compatibility reports

Open **Compatibility report**, enter the product model if needed, and select
what you heard. Review the preview before copying or saving it. The report
includes the app and Windows versions, adapter VID:PID, selected preferences and
available playback measurements. Automatic fields exclude Bluetooth addresses,
pairing data, account names, raw logs and the internal device key. Enter a product
model rather than a personal device name, and review any text you supply.

The report form opens a blank GitHub issue form. Nothing is submitted or uploaded
automatically. A successful packet counter does not prove that audio was audible;
the listening result is supplied by the person testing.
