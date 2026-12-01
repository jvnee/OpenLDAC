using System;
using System.IO;
using System.Reflection;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Windows.Threading;
internal static class ReleaseVersion { internal const string Value = "0.1.0-preview.4"; }
internal static class CheckDesktopCompanion {
    [STAThread] static int Main(string[] args) {
        Assert(ReleaseUpdates.IsNewer("v0.1.0-preview.10", "0.1.0-preview.4"));
        Assert(ReleaseUpdates.IsNewer("v0.1.0", "0.1.0-preview.4"));
        Assert(!ReleaseUpdates.IsNewer("v0.1.0-preview.4", "0.1.0"));
        Assert(!ReleaseUpdates.IsNewer("v0.1.0-preview.4", "0.1.0-preview.4"));
        Assert(!ReleaseUpdates.IsNewer("v0.0.9", "0.1.0-preview.4"));
        Assert(!ReleaseUpdates.IsNewer("https://untrusted.invalid/update.exe", "0.1.0"));
        Assert(!ReleaseUpdates.Valid("v1.2.3\n"));
        string address = "01:23:45:67:89:ab";
        string path = "C:" + @"\Users\example\Documents\report.txt";
        string report = NativeDiagnostics.Redact(address + " " + path + " BTHENUM\\DEV_0123456789AB");
        Assert(!report.Contains(address) && !report.Contains("example") && !report.Contains("0123456789AB"));
        string spacedPath = "C:" + @"\Users\Two Names\Documents\report.txt";
        Assert(!NativeDiagnostics.Redact(spacedPath).Contains("Two Names"));
        Assert(!NativeDiagnostics.Redact(spacedPath.Replace('\\', '/')).Contains("Two Names"));
        Assert(NativeDiagnostics.Redact("LDAC 990 kbps")=="LDAC 990 kbps");
        Assert(NativeDiagnostics.Read().Contains("Playback service:"));
        CheckBattery();
        CheckMeasurements();
        if (args.Length == 1 && File.Exists(args[0])) CheckView(args[0]);
        if (args.Length == 1 && args[0] == "--live") {
            var headset = OpenLdacDeviceSetup.BoundHeadset();
            Console.WriteLine(headset == null ? "No native headset is configured." :
                "Configured headset: connected=" + HeadphoneBattery.Connected(headset.Instance) +
                "; Windows battery=" + (HeadphoneBattery.Read(headset.Instance).ToString() ?? "unavailable"));
        }
        Console.WriteLine("Release ordering, untrusted metadata rejection, and diagnostic redaction passed.");
        return 0;
    }
    static void CheckView(string path) {
        Window window;
        using (var stream = File.OpenRead(path)) window = (Window)XamlReader.Load(stream);
        var companion = new DesktopCompanion(window, () => true);
        var flags = BindingFlags.Instance | BindingFlags.NonPublic;
        var type = typeof(DesktopCompanion);
        var sample = PlaybackStatus.Parse("Native LDAC: 990.2 kbps codec payload over 3.0 s, 563 packets, 0 underruns, 0 buffer clock resets, 1.7 ms peak lateness, 1.2 ms peak send. Format: 48000 Hz stereo.", DateTime.UtcNow);
        sample.ServiceRunning = true;
        type.GetField("snapshot", flags).SetValue(companion, sample);
        type.GetField("connected", flags).SetValue(companion, true);
        type.GetField("battery", flags).SetValue(companion, (int?)90);
        var paint = type.GetMethod("PaintStatus", flags);
        paint.Invoke(companion, null);
        Assert(((TextBlock)window.FindName("BatteryValue")).Text == "90");
        Assert(((TextBlock)window.FindName("ConnectionState")).Text == "Streaming");
        Assert(((TextBlock)window.FindName("CurrentFormat")).Text.Contains("48"));
        Assert(System.Windows.Automation.AutomationProperties.GetName((Border)window.FindName("BatteryBadge")).Contains("90 percent"));
        sample.MeasuredAt = DateTime.UtcNow.AddMinutes(-1);
        paint.Invoke(companion, null);
        Assert(((TextBlock)window.FindName("MeasuredRate")).Text == "—");
        sample.MeasuredAt = DateTime.UtcNow;
        type.GetField("connected", flags).SetValue(companion, false);
        type.GetField("battery", flags).SetValue(companion, null);
        paint.Invoke(companion, null);
        Assert(((TextBlock)window.FindName("CurrentCodec")).Text == "—");
        Assert(((TextBlock)window.FindName("BatteryValue")).Text == "—");
        var timer = (DispatcherTimer)type.GetField("statusTimer", flags).GetValue(companion);
        companion.Dispose(); companion.Dispose();
        Assert(!timer.IsEnabled);
        window.Close();
        Console.WriteLine("Actual window battery accessibility, stale/disconnected readings and tray timer cleanup passed.");
    }
    static void CheckBattery() {
        const string first = "0123456789AB", other = "1023456789AB";
        Guid a = Guid.NewGuid(), b = Guid.NewGuid();
        var nodes = new[] {
            new HeadphoneBattery.Node { Instance = "BTHENUM\\DEV_" + first + "\\test", Container = a, Present = true },
            new HeadphoneBattery.Node { Instance = "BTHHFENUM\\profile", Container = a, Level = 60, Present = true },
            new HeadphoneBattery.Node { Instance = "BTHENUM\\DEV_" + other + "\\test", Container = b, Level = 90, Present = true }
        };
        Assert(HeadphoneBattery.Select(nodes, first, false) == 60);
        Assert(HeadphoneBattery.Select(nodes, other, false) == 90);
        Assert(HeadphoneBattery.Select(nodes, "FFFFFFFFFFFF", false) == null);
        nodes[1].Present = false;
        Assert(HeadphoneBattery.Select(nodes, first, false) == null);
        Assert(HeadphoneBattery.Select(nodes, first, true) == 60);
        nodes[1].Level = 101;
        Assert(HeadphoneBattery.Select(nodes, first, true) == null);
        nodes[0].Level = 0;
        Assert(HeadphoneBattery.Select(nodes, first, false) == 0);
        Assert(HeadphoneBattery.Address("BTHENUM\\{service}\\7&00&0&" + first + "_C00000000") == first);
        Assert(HeadphoneBattery.Address("bad" + first + "input") == null);
        Assert(HeadphoneBattery.Decode(3, new byte[] { 100 }, 1) == 100);
        Assert(HeadphoneBattery.Decode(3, new byte[] { 255 }, 1) == null);
        Assert(HeadphoneBattery.Decode(7, BitConverter.GetBytes((uint)100), 4) == 100);
        Assert(HeadphoneBattery.Decode(7, BitConverter.GetBytes((uint)256), 4) == null);
        Assert(HeadphoneBattery.Decode(7, new byte[] { 60 }, 4) == null);
        Assert(HeadphoneBattery.Decode(18, new byte[] { 60 }, 1) == null);
    }
    static void CheckMeasurements() {
        DateTime now = DateTime.UtcNow;
        const string line = "Native LDAC: 990.2 kbps codec payload over 3.0 s, 563 packets, 0 underruns, 0 buffer clock resets, 1.7 ms peak lateness, 1.2 ms peak send. Format: 48000 Hz stereo.";
        var sample = PlaybackStatus.Parse(line, now);
        Assert(sample != null && sample.Kbps == 990.2 && sample.SampleRate == 48000);
        Assert(!sample.Current(now)); // A stopped service cannot have live telemetry.
        sample.ServiceRunning = true;
        Assert(sample.Current(now) && sample.Rate(now) != "—");
        Assert(!sample.Current(now.AddSeconds(13)) && sample.Rate(now.AddSeconds(13)) == "—");
        Assert(!sample.Current(now.AddSeconds(-10)));
        Assert(PlaybackStatus.Parse(line.Replace("990.2", "NaN"), now) == null);
        Assert(PlaybackStatus.Parse(line.Replace("990.2", "999999"), now) == null);
        Assert(PlaybackStatus.Parse(line.Replace("3.0 s", "0.0 s"), now) == null);
        Assert(PlaybackStatus.Parse("Configured bitrate 990 kbps", now) == null);
        Assert(PlaybackStatus.Parse(line.Replace("0 underruns", "1 underruns"), now).Underruns == 1);
        Console.WriteLine("Battery identity isolation, hands-free siblings, invalid values, stale measurements and service state passed.");
    }
    static void Assert(bool condition) { if (!condition) throw new Exception("Desktop companion regression"); }
}
