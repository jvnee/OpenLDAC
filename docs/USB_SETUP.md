# USB playback

These instructions cover the next desktop bundle, which is still being tested.
For the current preview 4 download, use the [published USB guide](USB_FALLBACK.md).

Extract the whole desktop bundle first. Keep its folders together so the mode buttons can find both apps.

1. Open `usb/serein.exe`.
2. Open the gear, then **Connection**. Choose your physical Bluetooth adapter and headphones. Pair the headphones in Windows first if they are not listed. **First time with USB?** opens the same instructions inside the app.
3. Disconnect the headphones in Windows Bluetooth. For your first USB connection, put them in pairing mode and choose **Pair and play**. Approve the Windows administrator prompt for playback setup. The app continues the selected action after installation; if you cancelled a prompt, retry **Pair and play**.
4. Play music through your usual Windows audio output. Start with SBC's safe preset, or choose LDAC if your headphones support it.

USB playback does not require the native test-signed drivers, Windows Test Mode, or disabling Secure Boot. It does need a supported Bluetooth controller and administrator approval to change that controller's driver. Some controllers need firmware initialization that this preview does not yet provide.

The selected adapter belongs to serein while USB playback runs. Other Bluetooth devices using that adapter will disconnect. Closing the window keeps playback in the tray. **Stop playback**, **Restore Windows Bluetooth**, or **Exit and stop USB playback** returns the adapter to Windows.

## Switching modes

In **Settings → Connection → Playback mode**, choose **Use USB** or **Use native**.

Switching from native pauses its service and restores the headphone's Microsoft audio profile. The installed native drivers and audio endpoint remain available for switching back. Windows may require a restart for a driver change; the app stops the handoff if that happens.

Switching back stops USB playback, disables its sign-in playback task if enabled, and verifies adapter recovery before resuming the native service. If native playback has never been installed, the native setup window opens instead. Native mode still requires the test-signing setup described in [the setup guide](https://github.com/jvnee/serein/blob/main/docs/SETUP.md).

USB pairing can replace the headphone's saved Windows key. If Windows cannot reconnect afterward, remove that headphone's old Windows pairing and pair it again. A changed headset entry may need native setup again. Switching modes cannot guarantee that both separate pairing keys remain valid.

If a switch fails, keep both apps installed. Follow the recovery message and use **Restore Windows Bluetooth** before trying native again. Share the app's compatibility report if your controller is not supported.

## Choosing a codec

Start with the safe SBC preset for an unfamiliar headset. The codec list reflects what this app can encode; the receiver must also advertise that format. If the chosen format is rejected, use a supported codec rather than forcing a higher setting.

For LDAC, choose serenecore or Sony AOSP in the playback controls. Both are included in the complete USB bundle. Begin at 48 kHz and Balanced quality before trying higher rates. A higher sample rate cannot restore detail missing from the source.

CMF Buds Pro 2 and the Realtek `13D3:3558` onboard radio still need a physical test together. Their presence in the device list is not a playback pass. USB ANC/Ambient controls for these earbuds are not connected in this build; use the earbuds or Nothing X.

If music is silent or breaks up, return to the safe preset and copy a compatibility report from Settings. Add the headphone model, the selected quality and what you heard. Review the report before sharing it. Keep the entire bundle when sending it to someone else; sending only `serein.exe` leaves out the playback engine and encoders.

See [playback troubleshooting](TROUBLESHOOTING.md) for a short listening check and
the information to include in a report.
