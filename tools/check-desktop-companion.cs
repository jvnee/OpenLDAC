using System;
internal static class ReleaseVersion { internal const string Value = "0.1.0-preview.4"; }
internal static class CheckDesktopCompanion {
    [STAThread] static int Main() {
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
        Assert(NativeDiagnostics.Redact("LDAC 990 kbps")=="LDAC 990 kbps");
        Assert(NativeDiagnostics.Read().Contains("Playback service:"));
        Console.WriteLine("Release ordering, untrusted metadata rejection, and diagnostic redaction passed.");
        return 0;
    }
    static void Assert(bool condition) { if (!condition) throw new Exception("Desktop companion regression"); }
}
