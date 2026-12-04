# Equalizer in the local development build

serein's parametric EQ processes stereo PCM before Bluetooth encoding. It works
independently of the selected native codec. The published preview installer does
not include this EQ yet.

Open Settings > Equalizer to edit a curve. Ten filters are provided initially;
you can use up to twenty. Each filter has an editable frequency, gain and Q.
Peak, low shelf, high shelf, high-pass and low-pass filters are available.

Edits change the preview first. **Apply to playback** sends the curve to the
updated playback service. **Bypass EQ** returns to unfiltered playback without
erasing the editor curve. **Read from service** retrieves the saved settings for
the configured headphones. Changes fade between filter banks over 30 ms. The
service keeps processing when the desktop window closes.

The headroom option reduces preamp using the estimated combined filter response
with 1 dB margin across all four supported sample rates. It does not raise an already lower preamp. This is a sampled
estimate, not a true-peak limiter or a loudness-normalization system. Lower
overlapping boosts if the curve needs more attenuation than the editor allows.
Start at a comfortable listening volume.

EQ settings are stored by the service for the configured device. Switching to a
different device starts with that device's saved curve or with EQ bypassed. A
failed save leaves the previous active curve unchanged. Older services do not
provide the EQ control channel; the app reports that an update is required.

## Equalizer APO

Use **Import APO preset** and **Export APO preset** to exchange curves with
Equalizer APO. The supported subset is `Preamp` and `PK`, `LSC`, `HSC`, `HPQ`,
and `LPQ` filters with Q. Include files, expressions and device commands are
rejected. Exporting does not install or activate APO.

Choose one processing route for a curve. If APO is already processing the serein
output, bypass serein's own EQ before loading the same preset in APO. Applying
it in both places doubles the effect.

APO must be attached to the intended Windows output to affect playback. Follow
its [installation and configuration documentation](https://sourceforge.net/p/equalizerapo/wiki/Documentation/).
Verify attachment with a small negative preamp change before testing filters.
The editor graph is a calculated response preview, not a headphone measurement.
Its A/B action compares editor curves; it does not change live audio until Apply
is pressed.

## Implementation and testing

Processing uses fixed-capacity stereo biquads. The audio path reads bounded
atomic snapshots; registry access and settings writes happen on the control
thread. The per-sample processor performs no allocation, locking, file access or
network access. Non-finite input is replaced with silence, very small internal
states are flushed, and output samples are bounded to the normalized PCM range.
This final sample bound is not an inter-sample peak guarantee.

Tests cover gain, channel separation, bypass, interrupted fades, malformed
requests, device changes, failed persistence, and allocation counting with all
twenty filters active. The XM5 passed negative-preamp, bypass and 1 kHz filter-cut listening checks. An app-closed service restart preserved EQ and returned steady music at the expected level. Longer listening and Equalizer APO attachment still need acceptance checks.

The independent LDAC encoder is named **serenecore**. **Sony AOSP** remains the
name of the optional upstream encoder. Both still transmit the LDAC codec.
