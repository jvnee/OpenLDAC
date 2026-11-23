using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Management;
using System.Runtime.InteropServices;
using System.Security.Principal;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

internal sealed class Choice {
    public string Id { get; private set; }
    public string Name { get; private set; }
    public Choice(string id, string name) { Id = id; Name = name; }
}

internal static class OpenLdac {
    internal static readonly string Data = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "OpenLDAC");
    internal static readonly string Bundle = AppDomain.CurrentDomain.BaseDirectory;

    [STAThread]
    private static int Main(string[] args) {
        var application = new Application { ShutdownMode = ShutdownMode.OnMainWindowClose };
        try {
            Window window;
            using (var xaml = typeof(OpenLdac).Assembly.GetManifestResourceStream("Main.xaml"))
                window = (Window)XamlReader.Load(xaml);
            using (var icon = typeof(OpenLdac).Assembly.GetManifestResourceStream("OpenLDAC.ico"))
                window.Icon = BitmapFrame.Create(icon, BitmapCreateOptions.None, BitmapCacheOption.OnLoad);
            MatchCaption(window);
            var controller = new Dashboard(window);
            if (args.Length == 2 && (args[0] == "--snapshot" || args[0] == "--snapshot-stream" || args[0] == "--snapshot-driver")) {
                controller.Snapshot(args[1], args[0]);
                return 0;
            }
            return application.Run(window);
        } catch (Exception error) {
            MessageBox.Show(error.Message, "OpenLDAC", MessageBoxButton.OK, MessageBoxImage.Error);
            return 1;
        }
    }

    internal static void MatchCaption(Window window) {
        const int captionColor = 35, textColor = 36;
        window.SourceInitialized += delegate {
            if (SystemParameters.HighContrast) return;
            var handle = new WindowInteropHelper(window).Handle;
            int background = 0x151515, foreground = 0xEFEFEF;
            DwmSetWindowAttribute(handle, captionColor, ref background, sizeof(int));
            DwmSetWindowAttribute(handle, textColor, ref foreground, sizeof(int));
        };
    }

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(IntPtr window, int attribute, ref int value, int size);
}

internal sealed class Dashboard {
    private readonly Window window;
    private readonly ComboBox adapter, headphones;
    private readonly RadioButton compact, standard, high, depth16, depth24, depth32;
    private readonly CheckBox autoBitrate;
    private readonly Button play, pair, install, restore, refresh, reconnect;
    private readonly Expander driverOptions;
    private readonly DispatcherTimer timer;
    private readonly string preferences = Path.Combine(OpenLdac.Data, "headset.txt");
    private readonly string journal = Path.Combine(OpenLdac.Data, "adapter.json");
    private Process worker;
    private string session, action, activeHeadset, log;
    private string pcmFormat;
    private string livePreset;
    private string linkState;
    private string audioSettingsError;
    private int liveDepth;
    private bool scanning, stopping, closePending, active, restartPending;
    private bool recoveryWasAvailable;
    private int maxBitrate = 990;
    private string recoveryAdapter;

    internal Dashboard(Window window) {
        this.window = window;
        adapter = View<ComboBox>("Adapter");
        headphones = View<ComboBox>("Headphones");
        compact = View<RadioButton>("Quality330");
        standard = View<RadioButton>("Quality660");
        high = View<RadioButton>("Quality990");
        depth16 = View<RadioButton>("Depth16");
        depth24 = View<RadioButton>("Depth24");
        depth32 = View<RadioButton>("Depth32");
        autoBitrate = View<CheckBox>("AutoBitrate");
        play = View<Button>("Play");
        pair = View<Button>("Pair");
        install = View<Button>("Install");
        restore = View<Button>("Restore");
        refresh = View<Button>("Refresh");
        reconnect = View<Button>("Reconnect");
        driverOptions = View<Expander>("DriverOptions");
        driverOptions.Expanded += AnimateDriverOptions;
        driverOptions.Collapsed += AnimateDriverOptions;
        foreach (var preset in new[] {compact, standard, high, depth16, depth24, depth32}) {
            ObservePreset(preset);
            preset.Checked += delegate { AudioSettingsChanged(); };
        }
        autoBitrate.Checked += delegate { AudioSettingsChanged(); };
        autoBitrate.Unchecked += delegate { AudioSettingsChanged(); };
        timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(350) };
        timer.Tick += delegate { Tick(); };
        window.Loaded += async delegate { await Discover(); timer.Start(); };
        window.Closing += OnClosing;
        refresh.Click += async delegate { await Discover(); };
        install.Click += delegate { Begin("prepare"); };
        restore.Click += delegate { Begin("restore"); };
        play.Click += delegate { if (worker == null) Begin("play"); else Stop(); };
        pair.Click += delegate { Begin("pair"); };
        reconnect.Click += delegate {
            if (!active || stopping) return;
            restartPending = true;
            Stop();
        };
        View<Button>("Defaults").Click += delegate {
            if (high.IsEnabled) high.IsChecked = true;
            else if (standard.IsEnabled) standard.IsChecked = true;
            else compact.IsChecked = true;
            depth24.IsChecked = true;
            autoBitrate.IsChecked = false;
        };
        View<Button>("Logs").Click += delegate { ShowLog(); };
        adapter.SelectionChanged += delegate { UpdateButtons(); };
        headphones.SelectionChanged += delegate { UpdateButtons(); };
        UpdateButtons();
    }

    private void AnimateDriverOptions(object sender, RoutedEventArgs args) {
        if (args.Source != driverOptions || !driverOptions.IsLoaded) return;
        var reveal = (Border)driverOptions.Template.FindName("DriverReveal", driverOptions);
        if (reveal == null || reveal.ActualWidth <= 0) return;
        double from = reveal.ActualHeight;
        double to = 0;
        if (driverOptions.IsExpanded) {
            reveal.Child.Measure(new Size(reveal.ActualWidth, double.PositiveInfinity));
            to = reveal.Child.DesiredSize.Height;
        }
        Animate(reveal, FrameworkElement.HeightProperty, from, to, 185);
    }

    private static void ObservePreset(RadioButton preset) {
        Border highlight = null;
        preset.Loaded += delegate {
            highlight = (Border)preset.Template.FindName("PresetHighlight", preset);
            if (highlight != null) highlight.Opacity = preset.IsChecked == true ? 1 : 0;
        };
        RoutedEventHandler change = delegate {
            if (highlight == null) return;
            double from = highlight.Opacity;
            double to = preset.IsChecked == true ? 1 : 0;
            highlight.Opacity = to;
            Animate(highlight, UIElement.OpacityProperty, from, to, 125);
        };
        preset.Checked += change;
        preset.Unchecked += change;
    }

    private static void Animate(UIElement element, DependencyProperty property, double from, double to, int milliseconds) {
        if (!SystemParameters.ClientAreaAnimation || Math.Abs(from - to) < 0.01) {
            element.BeginAnimation(property, null);
            return;
        }
        element.BeginAnimation(property, new DoubleAnimation(from, to, TimeSpan.FromMilliseconds(milliseconds)) {
            EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }, FillBehavior = FillBehavior.Stop
        }, HandoffBehavior.SnapshotAndReplace);
    }

    private T View<T>(string name) where T : class { return (T)window.FindName(name); }
    private void Text(string control, string value) { View<TextBlock>(control).Text = value; }
    private int Bitrate {
        get {
            if (compact.IsChecked == true) return 330;
            return standard.IsChecked == true ? 660 : 990;
        }
    }

    private int BitDepth {
        get {
            if (depth16.IsChecked == true) return 16;
            return depth32.IsChecked == true ? 32 : 24;
        }
    }

    private async Task Discover() {
        if (worker != null || scanning) return;
        scanning = true;
        UpdateButtons();
        try {
            string device = (adapter.SelectedItem as Choice ?? new Choice("", "")).Id;
            string peer = (headphones.SelectedItem as Choice ?? new Choice("", "")).Id;
            var adapters = await Task.Run(() => Devices.Adapters());
            var peers = await Task.Run(() => Devices.Headphones(OpenLdac.Data));
            if (peer.Length == 0 && File.Exists(preferences)) peer = File.ReadAllText(preferences).Trim();
            recoveryAdapter = RecoveryAdapter();
            if (recoveryAdapter != null) {
                adapters = adapters.Where(item => StringComparer.OrdinalIgnoreCase.Equals(item.Id, recoveryAdapter)).ToList();
            }
            adapter.ItemsSource = adapters;
            headphones.ItemsSource = peers;
            adapter.SelectedItem = adapters.FirstOrDefault(item => StringComparer.OrdinalIgnoreCase.Equals(item.Id, device)) ?? adapters.FirstOrDefault();
            headphones.SelectedItem = peers.FirstOrDefault(item => StringComparer.OrdinalIgnoreCase.Equals(item.Id, peer))
                ?? peers.FirstOrDefault(item => item.Name.IndexOf("WH-1000XM5", StringComparison.OrdinalIgnoreCase) >= 0)
                ?? peers.FirstOrDefault();
            if (adapters.Count == 0 && recoveryAdapter != null) Present("Restore pending", "Reconnect the UGREEN adapter to its original USB port and refresh devices.");
            else if (adapters.Count == 0) Present("Adapter unavailable", "Plug in a compatible UGREEN Barrot USB adapter.");
            else if (peers.Count == 0) Present("Choose headphones", "Pair your headphones in Windows Bluetooth settings, then refresh devices.");
            else if (File.Exists(journal)) Present("Driver installed", "WinUSB is ready. Start playback or restore normal Windows Bluetooth.");
            else Present("Ready to connect", "Turn on your headphones, then start playback.");
        } catch (Exception error) {
            Present("Device check failed", error.Message);
        } finally {
            scanning = false;
            UpdateButtons();
        }
    }

    private string RecoveryAdapter() {
        if (!File.Exists(journal)) return null;
        var entry = Regex.Match(File.ReadAllText(journal), "\"Instance\"\\s*:\\s*\"([^\"]+)\"");
        return entry.Success ? entry.Groups[1].Value.Replace(@"\\", @"\") : "";
    }

    private void Begin(string nextAction) {
        if (worker != null) return;
        var radio = adapter.SelectedItem as Choice;
        var peer = headphones.SelectedItem as Choice;
        if (radio == null || ((nextAction == "pair" || nextAction == "play") && peer == null)) return;
        if (nextAction == "pair" && MessageBox.Show(window,
                "Put your headphones in Bluetooth pairing mode. OpenLDAC will create its own pairing, which can replace the headset’s Windows pairing. Continue?",
                "Pair headphones", MessageBoxButton.YesNo, MessageBoxImage.Warning, MessageBoxResult.No) != MessageBoxResult.Yes)
            return;
        try {
            var id = Guid.NewGuid().ToString("N");
            session = Path.Combine(OpenLdac.Data, "sessions", id);
            pcmFormat = null;
            audioSettingsError = null;
            linkState = null;
            Directory.CreateDirectory(session);
            log = Path.Combine(session, "audio.log");
            action = nextAction;
            activeHeadset = peer == null ? null : peer.Name;
            if (peer != null) File.WriteAllText(preferences, peer.Id);
            WriteAudioSettings();
            var script = Path.Combine(OpenLdac.Bundle, "Session.ps1");
            var arguments = "-NoLogo -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File " + Quote(script)
                + " -Action " + nextAction + " -Instance " + Quote(radio.Id) + " -Session " + id
                + " -Owner " + Process.GetCurrentProcess().Id + " -Bitrate " + Bitrate
                + " -OwnerSid " + WindowsIdentity.GetCurrent().User.Value;
            if (peer != null) arguments += " -Address " + peer.Id;
            worker = Process.Start(new ProcessStartInfo {
                FileName = Path.Combine(Environment.SystemDirectory, @"WindowsPowerShell\v1.0\powershell.exe"),
                Arguments = arguments, Verb = "runas", UseShellExecute = true, WindowStyle = ProcessWindowStyle.Hidden
            });
            if (worker == null) throw new InvalidOperationException("Windows did not start the driver session.");
            Present(nextAction == "restore" ? "Restoring Bluetooth" : "Preparing adapter", "Waiting for Windows to prepare the selected adapter.");
        } catch (Win32Exception error) {
            Present(error.NativeErrorCode == 1223 ? "Permission declined" : "Could not start", error.NativeErrorCode == 1223
                ? "Windows needs administrator approval to change the selected adapter’s driver." : error.Message);
        } catch (Exception error) {
            Present("Could not start", error.Message);
        }
        UpdateButtons();
    }

    private static string Quote(string value) { return "\"" + value + "\""; }

    private void Tick() {
        if (worker == null) return;
        var state = ReadStatus();
        if (worker.HasExited) {
            int exit = worker.ExitCode;
            worker.Dispose();
            worker = null;
            active = false;
            stopping = false;
            bool restored = state.Length > 0 && state[0] == "stopped" && exit == 0;
            bool restart = restartPending && restored && !closePending;
            restartPending = false;
            if (exit == 13) Present("Use your Windows account", "Approve the Windows admin prompt using the account that opened OpenLDAC.");
            else if (state.Length > 0 && state[0] == "error") Present("Session ended", UserError(state[1]));
            else if (state.Length > 0 && state[0] == "installed") Present("Driver installed", state[1]);
            else if (state.Length > 0 && state[0] == "stopped") Present("Ready to connect", state[1]);
            else Present("Session ended", "Windows ended the driver session (exit " + exit + "). Check the session log.");
            UpdateButtons();
            if (closePending) window.Close();
            else if (restart) Begin("play");
            return;
        }
        if (stopping || (state.Length > 0 && state[0] == "restoring")) {
            Present("Restoring Bluetooth", "Stopping playback and returning the adapter to Windows.");
            return;
        }
        var lines = Tail(log);
        var link = lines.LastOrDefault(line => line.StartsWith("OPENLDAC_LINK ", StringComparison.Ordinal));
        if (link != null) linkState = link.Substring("OPENLDAC_LINK ".Length);
        if (pcmFormat == null) {
            foreach (var line in lines) {
                switch (line) {
                    case "OPENLDAC_PCM Signed16": pcmFormat = "16-bit PCM"; break;
                    case "OPENLDAC_PCM Signed24": pcmFormat = "24-bit PCM"; break;
                    case "OPENLDAC_PCM Signed32": pcmFormat = "32-bit PCM"; break;
                    case "OPENLDAC_PCM Float32": pcmFormat = "32-bit float"; break;
                }
                if (pcmFormat != null) break;
            }
        }
        for (int i = lines.Length - 1; i >= 0; i--) {
            var stream = Regex.Match(lines[i], @"^OPENLDAC_STREAM LDAC 48000 Stereo (330|660|990) (330|660|990) (0|16|24|32)(?: ([0-9]{1,4}))?$");
            if (!stream.Success) continue;
            maxBitrate = int.Parse(stream.Groups[2].Value);
            if (Bitrate > maxBitrate) {
                if (maxBitrate == 660) standard.IsChecked = true;
                else compact.IsChecked = true;
            }
            var value = stream.Groups[4].Success ? stream.Groups[4].Value : "—";
            Present("Streaming", "Sending the Windows default audio output to your headphones.", stream.Groups[1].Value, value,
                int.Parse(stream.Groups[3].Value));
            UpdateButtons();
            return;
        }
        if (state.Length > 0 && state[0] == "connecting") Present("Connecting", "Waiting for the headphones to accept the audio connection.");
    }

    private static string UserError(string message) {
        if (message.StartsWith("Already paired", StringComparison.Ordinal))
            return "These headphones already have an OpenLDAC pairing. Choose Start playback.";
        if (message.StartsWith("Playback needs an OpenLDAC bond", StringComparison.Ordinal))
            return "Put the headphones in pairing mode and choose Pair and play.";
        return message;
    }

    private string[] ReadStatus() {
        try {
            string[] lines;
            using (var file = new FileStream(Path.Combine(session, "status.txt"), FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
            using (var reader = new StreamReader(file))
                lines = reader.ReadToEnd().Split('\n');
            return lines.Length < 2 ? new string[0] : lines;
        } catch (IOException) { return new string[0]; }
        catch (UnauthorizedAccessException) { return new string[0]; }
    }

    private static string[] Tail(string path) {
        if (string.IsNullOrEmpty(path)) return new string[0];
        try {
            using (var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
            using (var reader = new StreamReader(file)) {
                if (file.Length > 65536) file.Seek(-65536, SeekOrigin.End);
                return reader.ReadToEnd().Split(new[] {'\r','\n'}, StringSplitOptions.RemoveEmptyEntries);
            }
        } catch (IOException) { return new string[0]; }
        catch (UnauthorizedAccessException) { return new string[0]; }
    }

    private void Stop() {
        if (stopping || worker == null) return;
        try {
            File.WriteAllText(Path.Combine(session, "stop"), "");
            stopping = true;
            UpdateButtons();
        } catch (Exception error) { Text("Footer", error.Message); }
    }

    private void OnClosing(object sender, CancelEventArgs args) {
        if (worker == null) {
            timer.Stop();
            return;
        }
        args.Cancel = true;
        closePending = true;
        Stop();
    }

    private void WriteAudioSettings() {
        var path = Path.Combine(session, "bitrate");
        var settings = Bitrate + " " + BitDepth + (autoBitrate.IsChecked == true ? " auto" : " manual");
        if (!File.Exists(path)) {
            File.WriteAllText(path, settings);
            return;
        }
        var update = path + ".next";
        File.WriteAllText(update, settings);
        File.Replace(update, path, null);
    }

    private void AudioSettingsChanged() {
        audioSettingsError = null;
        if (worker != null) {
            try { WriteAudioSettings(); }
            catch (IOException) { audioSettingsError = "Could not change audio settings. Try another preset."; }
            catch (UnauthorizedAccessException) { audioSettingsError = "Windows blocked the audio settings change."; }
        } else if (!active) {
            Text("Rate", Bitrate.ToString());
        }
        ShowAudioSettingsHint();
    }

    private void Present(string state, string message, string configured = null, string measured = null, int depth = 0) {
        active = configured != null;
        livePreset = configured;
        liveDepth = depth;
        Text("Status", state);
        Text("Explanation", message);
        var peer = headphones.SelectedItem as Choice;
        Text("Destination", (worker != null ? activeHeadset : peer == null ? null : peer.Name) ?? "Bluetooth audio");
        Text("Rate", active ? measured : Bitrate.ToString());
        Text("Format", active ? "Live bitrate / " + configured + " kbps mode" : "Target bitrate");
        Text("Codec", active ? "LDAC" : "—");
        Text("SampleRate", active ? "48 kHz" : "—");
        Text("Channels", active ? "Stereo" : "—");
        Text("ActivePcmDepth", active && liveDepth != 0 ? liveDepth + "-bit" : "—");
        Text("Footer", active && pcmFormat != null ? "Windows default audio / " + pcmFormat : "Windows default audio");
        ShowAudioSettingsHint();
        View<System.Windows.Shapes.Ellipse>("Activity").Fill = new SolidColorBrush(active
            ? Color.FromRgb(232, 232, 232) : Color.FromRgb(158, 158, 158));
    }

    private void ShowAudioSettingsHint() {
        string hint = "PCM bit depth applies before LDAC encoding.";
        bool adaptive = autoBitrate.IsChecked == true;
        bool ratePending = active && (adaptive ? int.Parse(livePreset) > Bitrate : livePreset != Bitrate.ToString());
        bool depthPending = active && liveDepth != BitDepth;
        if (ratePending && depthPending) hint = "Applying bitrate and PCM bit depth…";
        else if (ratePending) hint = "Switching to " + Bitrate + " kbps…";
        else if (depthPending) hint = "Switching to " + BitDepth + "-bit PCM…";
        else if (active && adaptive && int.Parse(livePreset) < Bitrate) hint = "Auto bitrate is using " + livePreset + " kbps.";
        else if (active && adaptive && linkState == "congestion-only") hint = "Auto bitrate is monitoring transmit congestion.";
        else if (adaptive) hint = "Auto bitrate uses your selected preset as the maximum.";
        else if (active && maxBitrate < 990) hint = "This connection supports up to " + maxBitrate + " kbps.";
        Text("SetupHint", audioSettingsError ?? hint);
    }

    private void UpdateButtons() {
        bool busy = worker != null;
        bool selected = adapter.SelectedItem != null;
        bool hasPeer = headphones.SelectedItem != null;
        bool prepared = File.Exists(journal);
        if (!busy) {
            if (prepared && !recoveryWasAvailable) driverOptions.IsExpanded = true;
            recoveryWasAvailable = prepared;
        }
        ShowDriverAction(prepared, busy);
        adapter.IsEnabled = !busy && !scanning && !prepared;
        headphones.IsEnabled = !busy && !scanning;
        refresh.IsEnabled = !busy && !scanning;
        install.IsEnabled = !busy && !scanning && selected && !prepared;
        restore.IsEnabled = !busy && !scanning && selected && prepared;
        pair.IsEnabled = !busy && !scanning && selected && hasPeer;
        pair.Visibility = active ? Visibility.Collapsed : Visibility.Visible;
        reconnect.Visibility = active ? Visibility.Visible : Visibility.Collapsed;
        reconnect.IsEnabled = active && !stopping;
        play.Content = busy ? (stopping ? "Stopping…" : "_Stop playback") : "_Start playback";
        play.IsEnabled = busy ? (!stopping && (action == "play" || action == "pair")) : (!scanning && selected && hasPeer);
        bool canSetBitrate = !busy || (!stopping && (action == "play" || action == "pair"));
        compact.IsEnabled = canSetBitrate;
        standard.IsEnabled = canSetBitrate && (!active || maxBitrate >= 660);
        high.IsEnabled = canSetBitrate && (!active || maxBitrate >= 990);
        depth16.IsEnabled = depth24.IsEnabled = depth32.IsEnabled = canSetBitrate;
        autoBitrate.IsEnabled = canSetBitrate;
        View<Button>("Defaults").IsEnabled = canSetBitrate;
    }

    private void ShowDriverAction(bool prepared, bool busy) {
        install.Visibility = prepared ? Visibility.Collapsed : Visibility.Visible;
        restore.Visibility = prepared ? Visibility.Visible : Visibility.Collapsed;
        Text("DriverHint", busy ? "Stop playback to change the driver."
            : prepared ? "Restore the adapter for Windows Bluetooth."
            : "Playback sets up WinUSB automatically.");
    }

    private void ShowLog() {
        string audio = string.Join(Environment.NewLine, Tail(log ?? ""));
        string errors = session == null ? "" : string.Join(Environment.NewLine, Tail(Path.Combine(session, "error.log")));
        var contents = string.Join(Environment.NewLine, new[] { audio, errors }.Where(text => text.Length != 0));
        if (contents.Length == 0) contents = "Start a session to see driver and audio diagnostics.";
        var display = new TextBox { Text = contents, IsReadOnly = true, Padding = new Thickness(12), FontFamily = new FontFamily("Consolas"),
            TextWrapping = TextWrapping.Wrap, VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            Background = window.Background, Foreground = window.Foreground, BorderThickness = new Thickness(0) };
        var dialog = new Window { Title = "OpenLDAC session log", Owner = window, Width = 720, Height = 500,
            WindowStartupLocation = WindowStartupLocation.CenterOwner, Content = display, Icon = window.Icon };
        OpenLdac.MatchCaption(dialog);
        dialog.ShowDialog();
    }

    internal void Snapshot(string file, string mode) {
        adapter.ItemsSource = new[] { new Choice("fixture", "UGREEN Bluetooth 5.4 · Barrot") };
        headphones.ItemsSource = new[] { new Choice("fixture", "Sony WH-1000XM5") };
        adapter.SelectedIndex = headphones.SelectedIndex = 0;
        if (mode == "--snapshot-stream") {
            pcmFormat = "32-bit float";
            autoBitrate.IsChecked = true;
            Present("Streaming", "Sending the Windows default audio output to your headphones.", "660", "659", 24);
            play.Content = "_Stop playback";
            pair.Visibility = Visibility.Collapsed;
            restore.IsEnabled = install.IsEnabled = refresh.IsEnabled = false;
            adapter.IsEnabled = headphones.IsEnabled = false;
            reconnect.Visibility = Visibility.Visible;
            reconnect.IsEnabled = true;
        } else {
            Present("Ready to connect", "Turn on your headphones, then start playback.");
            if (mode == "--snapshot-driver") {
                driverOptions.IsExpanded = true;
                ShowDriverAction(false, false);
            }
        }
        var content = (FrameworkElement)window.Content;
        ((Grid)content).Background = window.Background;
        var size = new Size((int)window.Width, (int)window.Height);
        content.Measure(size);
        content.Arrange(new Rect(size));
        content.UpdateLayout();
        var bitmap = new RenderTargetBitmap((int)size.Width, (int)size.Height, 96, 96, PixelFormats.Pbgra32);
        bitmap.Render(content);
        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(bitmap));
        using (var output = File.Create(file)) encoder.Save(output);
    }
}

internal static class Devices {
    internal static List<Choice> Adapters() {
        var result = new List<Choice>();
        using (var search = new ManagementObjectSearcher("SELECT Name, PNPDeviceID, Present FROM Win32_PnPEntity WHERE Present = TRUE"))
        using (var devices = search.Get()) {
            foreach (ManagementObject device in devices) {
                using (device) {
                    var id = device["PNPDeviceID"] as string;
                    if (id != null && Regex.IsMatch(id, @"^USB\\VID_33FA&PID_001[02]\\", RegexOptions.IgnoreCase))
                        result.Add(new Choice(id, device["Name"] as string ?? "UGREEN Bluetooth"));
                }
            }
        }
        return result;
    }

    internal static List<Choice> Headphones(string root) {
        var choices = new Dictionary<string, Choice>(StringComparer.OrdinalIgnoreCase);
        var search = new BluetoothSearch { Size = Marshal.SizeOf(typeof(BluetoothSearch)), Remembered = true, Authenticated = true, Connected = true };
        var info = new BluetoothDevice { Size = Marshal.SizeOf(typeof(BluetoothDevice)) };
        var handle = BluetoothFindFirstDevice(ref search, ref info);
        if (handle != IntPtr.Zero) {
            try {
                do {
                    var id = info.Address.ToString("X12");
                    if ((info.Class & 0x1F00) == 0x0400 || (info.Name ?? "").IndexOf("WH-1000XM", StringComparison.OrdinalIgnoreCase) >= 0)
                        choices[id] = new Choice(id, string.IsNullOrEmpty(info.Name) ? "Bluetooth audio device" : info.Name);
                } while (BluetoothFindNextDevice(handle, ref info));
            } finally { BluetoothFindDeviceClose(handle); }
        }
        var bonds = Path.Combine(root, "bonds");
        if (Directory.Exists(bonds)) {
            foreach (var path in Directory.EnumerateFiles(bonds, "*.key")) {
                var match = Regex.Match(Path.GetFileName(path), @"^[0-9A-Fa-f]{12}-([0-9A-Fa-f]{12})\.key$");
                if (match.Success && !choices.ContainsKey(match.Groups[1].Value)) {
                    var id = match.Groups[1].Value;
                    choices.Add(id, new Choice(id, "Saved headphones · " + id.Substring(8)));
                }
            }
        }
        return choices.Values.OrderBy(choice => choice.Name).ToList();
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct BluetoothSearch {
        public int Size;
        public bool Authenticated, Remembered, Unknown, Connected, Inquiry;
        public byte Timeout;
        public IntPtr Radio;
    }
    [StructLayout(LayoutKind.Sequential)]
    private struct SystemTime { public ushort Year, Month, DayOfWeek, Day, Hour, Minute, Second, Millisecond; }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct BluetoothDevice {
        public int Size;
        public ulong Address;
        public uint Class;
        public bool Connected, Remembered, Authenticated;
        public SystemTime LastSeen, LastUsed;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 248)] public string Name;
    }
    [DllImport("bthprops.cpl")] private static extern IntPtr BluetoothFindFirstDevice(ref BluetoothSearch search, ref BluetoothDevice device);
    [DllImport("bthprops.cpl")] private static extern bool BluetoothFindNextDevice(IntPtr find, ref BluetoothDevice device);
    [DllImport("bthprops.cpl")] private static extern bool BluetoothFindDeviceClose(IntPtr find);
}
