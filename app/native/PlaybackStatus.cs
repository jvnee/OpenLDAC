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
    internal string Service = "Not installed";
    internal string Error;
    internal string RecoveryMessage;

    internal static string RecoveryHint(string message) {
        if (message == null) return null;
        if (message.Contains("connect exactly one headset")) return "More than one native headset profile is configured. Review playback setup.";
        if (message.Contains("did not advertise LDAC")) return "The headphones do not advertise LDAC for this audio format.";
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
        var match = Regex.Match(message, @"\ANative LDAC: ([0-9]+(?:\.[0-9]+)?) kbps codec payload over ([0-9]+(?:\.[0-9]+)?) s, ([0-9]+) packets, ([0-9]+) underruns, ([0-9]+) buffer clock resets, ([0-9]+(?:\.[0-9]+)?) ms peak lateness, ([0-9]+(?:\.[0-9]+)?) ms peak send\.");
        if (!match.Success) return null;
        double rate, window, lateness, send; int underruns, resets;
        if (!Number(match.Groups[1].Value, out rate) || rate > 2000 ||
            !Number(match.Groups[2].Value, out window) || window < 1 || window > 30 ||
            !int.TryParse(match.Groups[4].Value, out underruns) || !int.TryParse(match.Groups[5].Value, out resets) ||
            !Number(match.Groups[6].Value, out lateness) || !Number(match.Groups[7].Value, out send)) return null;
        var result = new PlaybackStatus { MeasuredAt = at, Kbps = rate, Underruns = underruns,
            ClockResets = resets, LatenessMs = lateness, SendMs = send };
        var format = Regex.Match(message, @" Format: (44100|48000|88200|96000) Hz stereo\.");
        if (format.Success) result.SampleRate = int.Parse(format.Groups[1].Value, CultureInfo.InvariantCulture);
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
