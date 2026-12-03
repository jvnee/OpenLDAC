using System;
using System.Diagnostics;
using System.Globalization;
using System.ServiceProcess;
using System.Text.RegularExpressions;

// Measurements come from completed three-second service windows, not presets.
internal sealed class PlaybackStatus {
    internal bool ServiceRunning;
    internal DateTime MeasuredAt;
    internal double? Kbps, LatenessMs, SendMs;
    internal int? Underruns, ClockResets, SampleRate;
    internal int? MixRate, MixBits, MixChannels, ProcessingBits;
    internal int? SbcBitpool, SbcAdvertisedMaximum;
    internal string Service = "Not installed";
    internal string Error;
    internal string RecoveryMessage;
    internal string Codec = "LDAC";
    internal string Encoder;

    internal static string RecoveryHint(string message) {
        if (message == null) return null;
        if(message.StartsWith("Open native ",StringComparison.Ordinal) && message.Contains("os error 22"))return "The Bluetooth controller rejected the audio channel. Leave the headphones on and reconnect the USB adapter.";
        if (message.Contains("connect exactly one headset")) return "More than one native headset profile is configured. Review playback setup.";
        if (message.Contains("did not advertise LDAC") || message.Contains("did not advertise SBC") || message.Contains("did not advertise AAC") || message.Contains("did not advertise aptX") || message.Contains("did not advertise LHDC")) return "The headphones do not advertise the selected codec and audio format. Choose a supported codec in Playback.";
        if (message.Contains("bundled openldac-sbc.dll")) return "The native SBC encoder is missing. Use LDAC or install a build that includes SBC.";
        if (message.Contains("bundled openldac-aptx.dll")) return "The native aptX encoder is missing. Use LDAC or install a build that includes aptX.";
        if (message.Contains("bundled serein-aac.dll")) return "The peak-limited AAC encoder is missing. Install a build that includes AAC or choose another supported codec.";
        if (message.Contains("bundled serein-sony-ldac.dll")) return "The Sony AOSP encoder is missing. Choose serein in Settings or install a build that includes Sony AOSP.";
        if (message.Contains("bundled serein-lhdc-v5.dll")) return "The experimental LHDC V5 encoder is missing. Install a build that includes it or choose another supported codec.";
        if (message.Contains("Windows audio capture") || message.Contains("WASAPI")) return "The Windows audio output is unavailable. Check Windows Sound.";
        if (message.StartsWith("Open native Bluetooth profile:", StringComparison.Ordinal)) return "The Bluetooth profile is unavailable. Check the adapter and playback setup.";
        return null;
    }

    internal bool Current(DateTime now) {
        TimeSpan age = now - MeasuredAt;
        return ServiceRunning && Kbps.HasValue && age >= TimeSpan.FromSeconds(-2) && age <= TimeSpan.FromSeconds(12);
    }
    internal string Rate(DateTime now) {
        return Current(now) ? Kbps.Value.ToString("0", CultureInfo.CurrentCulture) : "—";
    }
    internal string Timing(DateTime now) {
        if (!Current(now)) return "Waiting for a measurement";
        return Underruns > 0 || ClockResets > 0 ? "Playback recovered" : "No buffer interruptions";
    }
    internal static PlaybackStatus Parse(string message, DateTime at) {
        if (message == null || message.Length > 4096) return null;
        string codec = "LDAC";
        foreach(string name in new[] { "SBC XQ", "SBC", "AAC", "aptX HD", "aptX", "LHDC V5" }) {
            string prefix = "Native " + name + ":";
            if (message.StartsWith(prefix, StringComparison.Ordinal)) { codec = name; message = "Native LDAC:" + message.Substring(prefix.Length); break; }
        }
        var match = Regex.Match(message, @"\ANative LDAC: ([0-9]+(?:\.[0-9]+)?) kbps codec payload over ([0-9]+(?:\.[0-9]+)?) s, ([0-9]+) packets, ([0-9]+) underruns, ([0-9]+) buffer clock resets, ([0-9]+(?:\.[0-9]+)?) ms peak lateness, ([0-9]+(?:\.[0-9]+)?) ms peak send\.");
        if (!match.Success) return null;
        double rate, window, lateness, send; int underruns, resets;
        if (!Number(match.Groups[1].Value, out rate) || rate > 2000 ||
            !Number(match.Groups[2].Value, out window) || window < 1 || window > 30 ||
            !int.TryParse(match.Groups[4].Value, out underruns) || !int.TryParse(match.Groups[5].Value, out resets) ||
            !Number(match.Groups[6].Value, out lateness) || !Number(match.Groups[7].Value, out send)) return null;
        var result = new PlaybackStatus { MeasuredAt = at, Kbps = rate, Underruns = underruns,
            ClockResets = resets, LatenessMs = lateness, SendMs = send, Codec = codec };
        var encoder = Regex.Match(message, @" Encoder: (Sony AOSP|serein experimental)\.");
        if (codec == "LDAC" && encoder.Success) result.Encoder = encoder.Groups[1].Value;
        var format = Regex.Match(message, @" Format: (44100|48000|88200|96000) Hz stereo\.");
        if (format.Success) result.SampleRate = int.Parse(format.Groups[1].Value, CultureInfo.InvariantCulture);
        var path = Regex.Match(message, @" Windows mix: ([0-9]{4,6}) Hz (16|24|32)-bit ([0-9]{1,2}) channels\. Processing: (16|24|32)-bit\.");
        if(path.Success) {
            int mixRate=int.Parse(path.Groups[1].Value,CultureInfo.InvariantCulture), channels=int.Parse(path.Groups[3].Value,CultureInfo.InvariantCulture);
            if(mixRate>=8000 && mixRate<=384000 && channels>=1 && channels<=32) {
                result.MixRate=mixRate;result.MixBits=int.Parse(path.Groups[2].Value,CultureInfo.InvariantCulture);result.MixChannels=channels;result.ProcessingBits=int.Parse(path.Groups[4].Value,CultureInfo.InvariantCulture);
            }
        }
        var sbc=Regex.Match(message,@" SBC bitpool: ([0-9]{1,3})\. Advertised maximum: ([0-9]{1,3})\.");
        if(sbc.Success && (codec=="SBC" || codec=="SBC XQ")) {
            int pool=int.Parse(sbc.Groups[1].Value,CultureInfo.InvariantCulture), maximum=int.Parse(sbc.Groups[2].Value,CultureInfo.InvariantCulture);
            if(pool>=2 && pool<=250 && maximum>=2 && maximum<=250){result.SbcBitpool=pool;result.SbcAdvertisedMaximum=maximum;}
        }
        return result;
    }
    static bool Number(string text, out double value) {
        return double.TryParse(text, NumberStyles.AllowDecimalPoint, CultureInfo.InvariantCulture, out value) && !double.IsNaN(value) && !double.IsInfinity(value);
    }

    internal static PlaybackStatus Read() {
        var result = new PlaybackStatus();
        try {
            using (var service = new ServiceController("OpenLDACNativeLab")) {
                result.Service = service.Status.ToString();
                result.ServiceRunning = service.Status == ServiceControllerStatus.Running;
            }
            if (!result.ServiceRunning) return result;
            using (var log = new EventLog("Application")) {
                int count = log.Entries.Count;
                PlaybackStatus measurement = null;
                for (int i = count - 1; i >= Math.Max(0, count - 2000); i--) {
                    var entry = log.Entries[i];
                    if (entry.Source != "OpenLDACNativeLab") continue;
                    DateTime at = entry.TimeGenerated.ToUniversalTime();
                    if (measurement == null && DateTime.UtcNow - at > TimeSpan.FromMinutes(1)) break;
                    foreach (string line in entry.ReplacementStrings) {
                        if (measurement == null) {
                            // A later failure or new session invalidates an old rate.
                            measurement = Parse(line, at);
                            if (measurement == null) { result.RecoveryMessage = RecoveryHint(line); return result; }
                        }
                        var format = Regex.Match(line, @"\AReady for buffered native LDAC at (44100|48000|88200|96000) Hz ");
                        if (format.Success) measurement.SampleRate = int.Parse(format.Groups[1].Value, CultureInfo.InvariantCulture);
                    }
                    if (measurement != null && measurement.SampleRate.HasValue) break;
                }
                if (measurement != null) {
                    measurement.Service = result.Service; measurement.ServiceRunning = true;
                    return measurement;
                }
            }
        } catch (InvalidOperationException) { result.Error = "Windows playback status is unavailable."; }
        catch (System.ComponentModel.Win32Exception) { result.Error = "Windows playback status is unavailable."; }
        catch (System.Security.SecurityException) { result.Error = "Windows has restricted access to the playback log."; }
        return result;
    }
}
