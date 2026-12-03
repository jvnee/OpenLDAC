using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using Microsoft.Win32;

internal sealed class CompatibilityFacts {
    internal string HeadphoneModel, AdapterId, WindowsBuild, ListeningResult;
    internal int? Battery;
}
internal static class CompatibilityReport {
    static readonly string[] Results = { "Not assessed", "Steady", "Clicks or cutouts", "No audio", "Connection did not return" };
    internal static string SuggestedModel(string name) { return name != null && Regex.IsMatch(name, @"\A(?:WH|WF)-[A-Z0-9-]{3,24}\z") ? name : ""; }
    static string Safe(string text, string pattern) { return text != null && text.Length <= 80 && Regex.IsMatch(text, pattern) ? text : "Unspecified"; }
    static string Model(string text) {
        if (text != null && Regex.IsMatch(text, @"(?i)(?:\b[0-9a-f]{12}\b|\b(?:[0-9a-f]{2}[:-]){5}[0-9a-f]{2}\b)")) return "Unspecified";
        return Safe(text, @"\A[\p{L}\p{N} ._()/+&-]{1,80}\z");
    }
    internal static string Build(CompatibilityFacts facts, PlaybackStatus status, PlaybackControlReply controls) {
        bool current = status.Current(DateTime.UtcNow) && (!controls.Available || (controls.Phase == 2 && controls.Preferences.Enabled));
        var report = new StringBuilder("serein compatibility report\r\n\r\n");
        report.AppendLine("App version: " + ReleaseVersion.Value);
        report.AppendLine("Windows build: " + Safe(facts.WindowsBuild, @"\A[0-9]{4,6}(?:\.[0-9]{1,6})?\z"));
        report.AppendLine("Headphone model: " + Model(facts.HeadphoneModel));
        report.AppendLine("Adapter VID:PID: " + Safe(facts.AdapterId, @"\A[0-9A-Fa-f]{4}:[0-9A-Fa-f]{4}\z"));
        report.AppendLine("Transport: native Windows Bluetooth");
        report.AppendLine("Battery reporting: " + (facts.Battery >= 0 && facts.Battery <= 100 ? "Available" : "Unavailable"));
        report.AppendLine("Listening result: " + (Array.IndexOf(Results, facts.ListeningResult) >= 0 ? facts.ListeningResult : Results[0]));
        report.AppendLine("Measured codec: " + (current ? status.Codec : "Unavailable"));
        if(current && status.Codec=="LDAC") report.AppendLine("Measured LDAC encoder: "+(status.Encoder ?? "Unavailable"));
        report.AppendLine("Measured payload: " + (current ? status.Kbps.Value.ToString("0.0", CultureInfo.InvariantCulture) + " kbps (three-second average)" : "Unavailable"));
        report.AppendLine("Sample rate: " + (current && status.SampleRate.HasValue ? status.SampleRate + " Hz stereo" : "Unavailable"));
        if (current) {
            if(status.SbcBitpool.HasValue)report.AppendLine("Measured SBC bitpool: "+status.SbcBitpool.Value);
            if(status.SbcAdvertisedMaximum.HasValue)report.AppendLine("Advertised SBC maximum: "+status.SbcAdvertisedMaximum.Value);
            report.AppendLine("Buffer underruns in measured window: " + status.Underruns);
            report.AppendLine("Clock resets in measured window: " + status.ClockResets);
        }
        if (controls.Available) {
            report.AppendLine("Requested codec: "+new[] {"LDAC","SBC","SBC XQ","AAC","aptX","aptX HD","LDAC","LHDC V5"}[controls.Preferences.Codec]);
            if(controls.Preferences.IsLdac) report.AppendLine("Requested LDAC encoder: "+(controls.Preferences.Codec==6 ? "Sony AOSP" : "serein experimental"));
            if(controls.Preferences.Codec==1 || controls.Preferences.Codec==2) {
                report.AppendLine("Requested SBC bitpool: "+(controls.Preferences.Bitpool==0 ? "Quality preset" : controls.Preferences.Bitpool.ToString(CultureInfo.InvariantCulture)));
                report.AppendLine("SBC override: "+(controls.Preferences.SbcOverride ? "Enabled" : "Disabled"));
            }
            report.AppendLine("Quality preference: " + new[] { "Automatic", "High", "Balanced", "Low" }[controls.Preferences.Mode]);
            report.AppendLine("Latency preference: " + new[] { "Stable", "Balanced", "Responsive" }[controls.Preferences.Latency]);
            report.AppendLine("Automatic playback: " + (controls.Preferences.Enabled ? "Enabled" : "Paused"));
            report.AppendLine("PCM processing depth: " + new[] { "Source", "16-bit", "24-bit", "32-bit" }[controls.Preferences.Depth]);
            report.AppendLine("Requested sample rate: " + new[] { "Source", "44100 Hz", "48000 Hz", "88200 Hz", "96000 Hz" }[controls.Preferences.Rate]);
            report.AppendLine("Voice bandwidth simulation: " + new[] { "Off", "Narrow mono", "Wide mono" }[controls.Preferences.Comparison]);
        }
        report.AppendLine("\r\nRadio signal strength and end-to-end latency were not measured.");
        return report.ToString();
    }
    static string WindowsBuild() {
        try {
            const string path = @"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion";
            return Convert.ToString(Registry.GetValue(path, "CurrentBuildNumber", ""), CultureInfo.InvariantCulture) + "." + Convert.ToString(Registry.GetValue(path, "UBR", ""), CultureInfo.InvariantCulture);
        } catch (System.Security.SecurityException) { return ""; }
        catch (UnauthorizedAccessException) { return ""; }
    }
    internal static void Show(Window owner, OpenLdacDeviceSetup.Headset headset, int? battery, PlaybackStatus snapshot, PlaybackControlReply controls) {
        var dialog = new Window { Title = "serein compatibility report", Width = 720, Height = 760, MinWidth = 600, MinHeight = 600, Owner = owner, Resources = owner.Resources, FontFamily = owner.FontFamily, Background = new SolidColorBrush(Color.FromRgb(21, 21, 21)), Foreground = Brushes.WhiteSmoke, WindowStartupLocation = WindowStartupLocation.CenterOwner };
        dialog.SourceInitialized += (s, e) => BrandMotion.StyleCaption(dialog);
        var facts = new CompatibilityFacts { AdapterId = headset == null ? "" : headset.AdapterHardwareId, WindowsBuild = WindowsBuild(), Battery = battery, ListeningResult = Results[0] };
        var root = new DockPanel { Margin = new Thickness(28) };
        var buttons = new WrapPanel { Margin = new Thickness(0, 18, 0, 0) }; DockPanel.SetDock(buttons, Dock.Bottom); root.Children.Add(buttons);
        var copy = new Button { Content = "Copy report" }; var save = new Button { Content = "Save report" }; var issue = new Button { Content = "Open report form" };
        buttons.Children.Add(copy); buttons.Children.Add(save); buttons.Children.Add(issue);
        var body = new StackPanel(); body.Children.Add(new TextBlock { Text = "Help improve compatibility", FontSize = 24, FontWeight = FontWeights.SemiBold });
        body.Children.Add(new TextBlock { Text = "Review the report before sharing. It contains selected hardware and playback details. No addresses, account names or raw logs are added, and nothing is uploaded automatically.", Foreground = Brushes.Silver, FontSize = 13, TextWrapping = TextWrapping.Wrap, LineHeight = 21, Margin = new Thickness(0, 9, 0, 18) });
        body.Children.Add(new TextBlock { Text = "Headphone model (optional)", FontSize = 12, Foreground = Brushes.Silver, Margin = new Thickness(0, 0, 0, 6) });
        var model = new TextBox { Text = headset == null ? "" : SuggestedModel(headset.Name), MaxLength = 80, FontSize = 14, Foreground = Brushes.WhiteSmoke, CaretBrush = Brushes.WhiteSmoke, Background = Brushes.Transparent, BorderThickness = new Thickness(0) };
        body.Children.Add(new Border { CornerRadius = new CornerRadius(10), Background = new SolidColorBrush(Color.FromRgb(37, 37, 37)), BorderBrush = Brushes.DimGray, BorderThickness = new Thickness(1), Padding = new Thickness(12), Child = model });
        body.Children.Add(new TextBlock { Text = "How did playback sound?", FontSize = 12, Foreground = Brushes.Silver, Margin = new Thickness(0, 14, 0, 6) });
        var result = new ComboBox { ItemsSource = Results, SelectedIndex = 0, FontSize = 13 }; body.Children.Add(result);
        body.Children.Add(new TextBlock { Text = "Report preview", FontSize = 13, Margin = new Thickness(0, 20, 0, 9) });
        var preview = new TextBox { IsReadOnly = true, AcceptsReturn = true, TextWrapping = TextWrapping.Wrap, Foreground = Brushes.WhiteSmoke, Background = Brushes.Transparent, BorderThickness = new Thickness(0), FontFamily = new FontFamily("Consolas"), FontSize = 12, Height = 250, VerticalScrollBarVisibility = ScrollBarVisibility.Hidden };
        body.Children.Add(new Border { CornerRadius = new CornerRadius(14), Background = new SolidColorBrush(Color.FromRgb(28, 28, 28)), Padding = new Thickness(16), Child = preview });
        Action refresh = () => { facts.HeadphoneModel = model.Text; facts.ListeningResult = result.SelectedItem as string; preview.Text = Build(facts, snapshot, controls); };
        model.TextChanged += (s, e) => refresh(); result.SelectionChanged += (s, e) => refresh(); refresh();
        copy.Click += (s, e) => { try { Clipboard.SetText(preview.Text); copy.Content = "Copied"; } catch (System.Runtime.InteropServices.ExternalException) { copy.Content = "Clipboard busy; try again"; } };
        save.Click += (s, e) => {
            var picker = new SaveFileDialog { FileName = "serein-compatibility.txt", DefaultExt = ".txt", Filter = "Text files (*.txt)|*.txt", OverwritePrompt = true };
            if (picker.ShowDialog(dialog) == true) { try { File.WriteAllText(picker.FileName, preview.Text, new UTF8Encoding(false)); save.Content = "Saved"; } catch (IOException) { MessageBox.Show(dialog, "Could not save the report. Choose a writable folder.", "serein"); } catch (UnauthorizedAccessException) { MessageBox.Show(dialog, "Could not save the report. Choose a writable folder.", "serein"); } }
        };
        issue.Click += (s, e) => Process.Start(new ProcessStartInfo("https://github.com/jvnee/serein/issues/new?template=compatibility.yml") { UseShellExecute = true });
        root.Children.Add(new ScrollViewer { Content = body, VerticalScrollBarVisibility = ScrollBarVisibility.Hidden, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled });
        dialog.Content = root; dialog.ShowDialog();
    }
}
