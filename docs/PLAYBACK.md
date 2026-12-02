# Playback settings

These controls are in the local development build. The published preview.4
installer still uses the fixed 990 kbps preset. Changing these settings requires
the updated desktop app and playback service; it does not require a new kernel
driver. Installation and driver-signing requirements remain unchanged.

## Sound quality

These quality tiers adapt LDAC only. The local native build also offers
experimental SBC, SBC XQ, AAC-LC, aptX and aptX HD. Switching codec reconnects the audio channel
while Windows retains ownership of the Bluetooth adapter and pairing.

SBC and SBC XQ run at 48 kHz. Their safe preset uses bitpool 27; XQ negotiates
dual channel. A slider and editable number select a custom bitpool. Values are
limited by the receiver's advertised range and media packet size. The explicit
override can request up to 250, subject to SBC's channel-mode limit and packet
size. An accepted configuration does not guarantee audible playback: lower the
bitpool if a receiver becomes silent or distorted. Choosing a quality preset
clears the custom value. Bitpool changes retain queued frames and RTP timing.
Enabling override alone keeps the current channel open. A value above the
agreed range briefly reconnects audio to ask the receiver to accept that range.

AAC-LC uses Windows Media Foundation with 16-bit, 48 kHz stereo encoder input.
It probes the available Windows encoder and chooses the highest supported rate
up to 320 kbps within the receiver's advertised ceiling. Older Windows encoders
can fall back to a lower rate. AAC quality is fixed for a session; adaptive
quality remains LDAC-only. Encoding, independent decoding and packet tests pass.
An XM5 tone test passed after correcting LATM configuration reuse and packet
timestamps. Sustained XM5 music passed at 96 kbps but failed at 192 and 320 kbps.
The receiver negotiated 440-byte media packets; split AAC frames are the main
remaining diagnostic lead. Sending configuration with every frame did not fix
the failure. Clean delivery counters do not prove audible playback.
AAC remains experimental. Receivers that require 44.1 kHz AAC are not supported
by this path yet. The published installer does not yet include these codecs.

Native aptX uses 384 kbps at 48 kHz with 16-bit encoder input. aptX HD uses
576 kbps at 48 kHz with 24-bit encoder input. Both use the bundled libfreeaptx
DLL and require the matching codec in the receiver's advertised capabilities.
They do not enable aptX Adaptive or Low Latency. The XM5 does not advertise
aptX. Native receiver acceptance is pending for both formats.

The desktop app negotiates the control protocol with the service. Older services
retain LDAC, SBC and AAC controls; native aptX choices require the updated
service. Saved preferences migrate from earlier formats without changing
pairings, driver identifiers or the control-pipe name.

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
The connection continues to carry the selected codec's stereo packets with
identical left/right audio. The measured bitrate reports encoded payload.
No microphone, pairing or Windows hands-free setting is changed. Select Off to
restore full stereo.

This comparison is under Settings → Listening experiments. Normal playback
controls, including rate and processing depth, remain on the Playback page.

## Audio path

Settings → Audio path shows the configured Windows endpoint's mix format,
whether WASAPI converts its sample rate, the processing depth and the negotiated
Bluetooth format. These values come from capture and transmission telemetry.
The app does not inspect music files or claim to know a streaming service's
source codec or bitrate. Windows may have already mixed or converted the source
before serein receives it. Reading the path does not require antivirus changes.

## Headphone noise controls

The local app can switch a Sony WH-1000XM5 between ANC, Ambient and Off over its
separate RFCOMM control channel. The app reads the current state before changing
it and checks the headset's reply afterward. ANC and Ambient switching passed
while native LDAC continued playing. Other brands do not use this Sony protocol.
Use Settings → Connect headphone controls to retry a control connection.

## Microphone quality

LDAC carries playback audio to the headphones. It does not carry the XM5
microphone back to Windows. Sony uses HFP/HSP for calls; Windows Classic
Bluetooth voice operates in mono, with CVSD at 8 kHz or mSBC at 16 kHz.
Increasing playback bitrate or upsampling cannot restore microphone detail
discarded by the headset's voice connection. A separate microphone lets LDAC
playback continue without relying on that voice path.

See Microsoft's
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

## Offline AAC checks

`tools/check-aac-transport.ps1 -Ffmpeg <ffmpeg.exe>` generates tone and transient
fixtures at each bitrate accepted by the local Windows encoder. It exercises
440-, 672- and 895-byte RTP packet boundaries, reconstructs the payload, and checks
independent decoding and exact stereo sample counts. It does not use an audio
device, install drivers or send Bluetooth traffic. Fixture files stay in `target`.

These checks passed on the development PC. They do not establish that a physical
receiver accepts the same fragmentation or renders sustained music correctly.
Native packet counters count completed transport sends, including AAC fragments;
throughput excludes RTP and transport headers. Session logs include the negotiated
media packet size to help diagnose receiver failures.

## Offline aptX checks

`tools/check-aptx-fidelity.ps1 -Dll <openldac-aptx.dll> -Ffmpeg <ffmpeg.exe>`
encodes separate left/right tones through the playback encoder and decodes both
classic aptX and aptX HD independently. It checks exact sample counts, tone levels
and channel isolation. The DLL is loaded from an isolated test directory; no
Bluetooth connection or audio output is used. A pass does not establish receiver
compatibility.

Native installer builds include this encoder through `app/native/build.ps1`'s
`-AptxEncoder` option. The package includes its LGPL license and source files.
