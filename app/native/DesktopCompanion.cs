using System;
using System.Diagnostics;
using System.IO;
using System.Net.Http;
using System.ServiceProcess;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;
using Forms = System.Windows.Forms;

// Desktop-only features stay outside the audio service and never require elevation.
internal sealed class DesktopCompanion : IDisposable {
    readonly Window window;
    readonly Func<bool> installed;
    readonly Forms.NotifyIcon tray;
    readonly DispatcherTimer updateTimer;
    bool quitting, checking, disposed;
    static readonly Uri Releases = new Uri("https://github.com/jvnee/OpenLDAC/releases/latest");

    internal DesktopCompanion(Window window, Func<bool> installed) {
        this.window = window;
        this.installed = installed;
        tray = new Forms.NotifyIcon {
            Text = "OpenLDAC",
            Icon = System.Drawing.Icon.ExtractAssociatedIcon(System.Reflection.Assembly.GetExecutingAssembly().Location),
            Visible = true
        };
        var menu = new Forms.ContextMenuStrip();
        menu.Items.Add("Open OpenLDAC", null, (s, e) => Show());
        menu.Items.Add("Windows sound", null, (s, e) => Open("ms-settings:sound"));
        menu.Items.Add("Diagnostics", null, async (s, e) => await ShowDiagnostics());
        menu.Items.Add("Check for updates", null, async (s, e) => await CheckUpdates(true));
        menu.Items.Add(new Forms.ToolStripSeparator());
        menu.Items.Add("Exit app", null, (s, e) => { quitting = true; window.Close(); });
        tray.ContextMenuStrip = menu;
        tray.DoubleClick += (s, e) => Show();
        window.Closing += Closing;
        window.Closed += (s, e) => Dispose();
        window.StateChanged += (s, e) => { if (window.WindowState == WindowState.Minimized) window.Hide(); };
        ((Button)window.FindName("Diagnostics")).Click += async (s, e) => await ShowDiagnostics();
        ((Button)window.FindName("Updates")).Click += async (s, e) => await CheckUpdates(true);
        updateTimer = new DispatcherTimer { Interval = TimeSpan.FromDays(1) };
        updateTimer.Tick += async (s, e) => await CheckUpdates(false);
        updateTimer.Start();
        window.Loaded += async (s, e) => await CheckUpdates(false);
    }

    void Closing(object sender, System.ComponentModel.CancelEventArgs args) {
        if (quitting || !installed() || args.Cancel) return;
        args.Cancel = true;
        window.Hide();
    }

    void Show() {
        window.Show();
        window.WindowState = WindowState.Normal;
        window.Activate();
    }

    static void Open(string destination) {
        Process.Start(new ProcessStartInfo(destination) { UseShellExecute = true });
    }

    async Task CheckUpdates(bool interactive) {
        if (checking || disposed) return;
        checking = true;
        try {
            var release = await LatestRelease();
            if (disposed) return;
            if (ReleaseUpdates.IsNewer(release, ReleaseVersion.Value)) {
                if (interactive) {
                    if (MessageBox.Show(window, "OpenLDAC " + release + " is available. Open the official download page?", "OpenLDAC update", MessageBoxButton.YesNo) == MessageBoxResult.Yes) Open(Releases.AbsoluteUri);
                } else {
                    tray.BalloonTipTitle = "OpenLDAC update available";
                    tray.BalloonTipText = release + " is available. Choose Check for updates from the tray menu to download it.";
                    tray.ShowBalloonTip(7000);
                }
            } else if (interactive) MessageBox.Show(window, "You have the latest published build.", "OpenLDAC");
        } catch (Exception error) {
            if (interactive && !disposed) MessageBox.Show(window, "Could not check for updates. " + error.Message, "OpenLDAC");
        } finally { checking = false; }
    }

    static async Task<string> LatestRelease() {
        using (var handler = new HttpClientHandler { AllowAutoRedirect = false })
        using (var client = new HttpClient(handler) { Timeout = TimeSpan.FromSeconds(12), MaxResponseContentBufferSize = 256 * 1024 }) {
            client.DefaultRequestHeaders.UserAgent.ParseAdd("OpenLDAC/" + ReleaseVersion.Value);
            client.DefaultRequestHeaders.Accept.ParseAdd("application/vnd.github+json");
            string text = await client.GetStringAsync("https://api.github.com/repos/jvnee/OpenLDAC/releases/latest");
            var json = new JavaScriptSerializer { MaxJsonLength = 256 * 1024 };
            var release = json.Deserialize<System.Collections.Generic.Dictionary<string, object>>(text);
            object tag;
            if (release == null || !release.TryGetValue("tag_name", out tag) || !(tag is string) || !ReleaseUpdates.Valid((string)tag)) throw new InvalidDataException("Unexpected release metadata.");
            return (string)tag;
        }
    }

    async Task ShowDiagnostics() {
        string report = await Task.Run(() => NativeDiagnostics.Read());
        if (disposed) return;
        var dialog = new Window {
            Title = "OpenLDAC diagnostics", Owner = window, Width = 760, Height = 580,
            Resources = window.Resources,
            MinWidth = 560, MinHeight = 400, Background = new SolidColorBrush(Color.FromRgb(20, 20, 20)),
            Foreground = Brushes.WhiteSmoke, WindowStartupLocation = WindowStartupLocation.CenterOwner
        };
        var panel = new DockPanel { Margin = new Thickness(24) };
        var copy = new Button { Content = "Copy report", Padding = new Thickness(14, 8, 14, 8), Margin = new Thickness(0, 14, 0, 0), HorizontalAlignment = HorizontalAlignment.Left };
        copy.Click += (s, e) => { Clipboard.SetText(report); copy.Content = "Copied"; };
        DockPanel.SetDock(copy, Dock.Bottom);
        panel.Children.Add(copy);
        panel.Children.Add(new TextBox {
            Text = report, IsReadOnly = true, TextWrapping = TextWrapping.Wrap,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto, Background = Brushes.Transparent,
            Foreground = Brushes.WhiteSmoke, BorderThickness = new Thickness(0), FontFamily = new FontFamily("Consolas"), FontSize = 13
        });
        dialog.Content = panel;
        dialog.ShowDialog();
    }

    public void Dispose() {
        if (disposed) return;
        disposed = true;
        window.Closing -= Closing;
        updateTimer.Stop();
        tray.Visible = false;
        var icon = tray.Icon;
        var menu = tray.ContextMenuStrip;
        tray.Dispose();
        if (icon != null) icon.Dispose();
        if (menu != null) menu.Dispose();
    }
}

internal static class ReleaseUpdates {
    internal static bool Valid(string tag) { return tag != null && Regex.IsMatch(tag, @"\Av?\d{1,5}\.\d{1,5}\.\d{1,5}(?:-preview\.\d{1,5})?\z"); }
    internal static bool IsNewer(string candidate, string current) {
        if (!Valid(candidate) || !Valid(current)) return false;
        string[] next = candidate.TrimStart('v').Split('-'), old = current.TrimStart('v').Split('-');
        int comparison = new Version(next[0]).CompareTo(new Version(old[0]));
        if (comparison != 0) return comparison > 0;
        if (next.Length == 1 || old.Length == 1) return next.Length == 1 && old.Length != 1;
        return int.Parse(next[1].Substring(8)) > int.Parse(old[1].Substring(8));
    }
}

internal static class NativeDiagnostics {
    internal static string Redact(string text) {
        text = Regex.Replace(text ?? "", @"(?i)(?:[0-9a-f]{2}[:-]){5}[0-9a-f]{2}|(?<=DEV_)[0-9a-f]{12}", "[address removed]");
        text = Regex.Replace(text, @"(?i)[A-Z]:[\\/]Users[\\/][^\\/\s]+", "[user folder]");
        return text;
    }

    internal static string Read() {
        var report = new StringBuilder("OpenLDAC " + ReleaseVersion.Value + "\r\nNative Windows Bluetooth path\r\n\r\n");
        try { using (var service = new ServiceController("OpenLDACNativeLab")) report.AppendLine("Playback service: " + service.Status); }
        catch (InvalidOperationException) { report.AppendLine("Playback service: not installed"); }
        report.AppendLine("Codec preset: LDAC 990 kbps (configuration, not measured throughput)");
        report.AppendLine("Pairing, link radio metrics and AFH: managed by Windows Bluetooth");
        report.AppendLine("HCI capture: not exposed by this native profile; this is a profile-level log");
        report.AppendLine("Headset playback gestures: awaiting validation through Windows AVRCP");
        report.AppendLine("\r\nRecent connection and playback events (latest first, UTC):");
        try {
            using (var log = new EventLog("Application")) {
                int found = 0, count = log.Entries.Count;
                for (int i = count - 1; i >= Math.Max(0, count - 4000) && found < 40; i--) {
                    var entry = log.Entries[i];
                    if (entry.Source != "OpenLDACNativeLab") continue;
                    report.AppendLine(entry.TimeGenerated.ToUniversalTime().ToString("u") + " " + entry.EntryType);
                    foreach (string line in entry.ReplacementStrings) report.AppendLine(Redact(line));
                    found++;
                }
                if (found == 0) report.AppendLine("No recent OpenLDAC events found.");
            }
        } catch (Exception error) { report.AppendLine("Could not read events: " + Redact(error.Message)); }
        report.AppendLine("\r\nReview the report before sharing it. No report is uploaded automatically.");
        return report.ToString();
    }
}
