# When playback is silent or breaks up

Keep the headphones on and change one setting at a time. You do not need to
remove a pairing just to test a different quality setting.

## Start with the output

For native playback, select the installed serein output in Windows Sound.
For USB playback, play through your usual Windows output, which serein captures.
Check Windows volume, mute and the music player's progress indicator first.

If the app says a driver must be restored, finish that recovery before starting
another session. A measured bitrate means packets were sent; it does not prove
that the headphones decoded them.

## Find a steady setting

In the next desktop build, try these checks with continuous music:

1. Keep the headphones near the adapter. Pause downloads or other heavy work
   briefly to see whether the problem follows PC load.
2. With LDAC, try Balanced quality at 48 kHz. With SBC, choose its safe preset
   and leave the reported-maximum override off.
3. Listen for a minute after the setting-change gap. Note whether you hear
   repeated cutouts, occasional clicks, distortion or complete silence.
4. Try Stable buffering if the first check still breaks up. Allow its brief
   reconnect, then listen to the same section again.
5. Keep the steadier setting. Use Undo if the change made playback worse.

The published native preview 4 has fixed quality and no buffering selector.
Its available checks are the Windows output, source playback and radio link.

## If a USB adapter is not listed

Open Device Manager and look for the actual Bluetooth radio. Its hardware ID
usually starts with `USB\VID_` and includes a `PID_` value. The RFCOMM Protocol
device and the Wi-Fi side of a combo card are different devices.

Compare that ID with the [controller notes](COMPATIBILITY.md). An onboard radio
can use USB internally even when its Wi-Fi function uses PCIe. Do not choose a
different device just to get past setup.

## Share a useful report

Open Settings > Support and updates and copy the playback or compatibility
report, where available. Review it before sharing. Add:

- The app version, Windows build, headphone model and adapter VID/PID.
- Native or USB playback, codec, sample rate, quality and buffering preset.
- Whether the problem starts immediately, after a reconnect, under PC load or
  farther from the adapter.
- What improved or worsened it during the listening check.

Use the [playback issue form](https://github.com/jvnee/serein/issues/new?template=playback.yml).
Do not include Bluetooth addresses, pairing keys, serial numbers or raw captures.
If the app cannot open, the same details can be entered manually.
