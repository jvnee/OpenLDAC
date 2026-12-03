using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Management;
using System.Runtime.InteropServices;
using System.Security.Principal;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Interop;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

internal sealed class Choice {
    public string Id { get; private set; }
    public string Name { get; private set; }
    public string Family { get; private set; }
    public string DriverService { get; set; }
    public Choice(string id, string name, string family = null) { Id = id; Name = name; Family = family; }
}

internal static class OpenLdac {
    internal static readonly string Data = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "OpenLDAC");
    internal static readonly string Bundle = Path.GetDirectoryName(typeof(OpenLdac).Assembly.Location);

    [STAThread]
    private static int Main(string[] args) {
        var application = new Application { ShutdownMode = ShutdownMode.OnMainWindowClose };
        try {
            Window window;
            using (var xaml = typeof(OpenLdac).Assembly.GetManifestResourceStream("Main.xaml"))
                window = (Window)XamlReader.Load(xaml);
            using (var icon = typeof(OpenLdac).Assembly.GetManifestResourceStream("serein.ico"))
                window.Icon = BitmapFrame.Create(icon, BitmapCreateOptions.None, BitmapCacheOption.OnLoad);
            MatchCaption(window);
            var brand = new BrandMotion(window);
            var controller = new Dashboard(window);
            if (args.Length == 2 && (args[0] == "--snapshot" || args[0] == "--snapshot-stream" || args[0] == "--snapshot-driver" || args[0] == "--snapshot-windows" || args[0] == "--snapshot-sbc")) {
                controller.Snapshot(args[1], args[0]);
                return 0;
            }
            return application.Run(window);
        } catch (Exception error) {
            MessageBox.Show(error.Message, "serein", MessageBoxButton.OK, MessageBoxImage.Error);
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
    private readonly ComboBox adapter, headphones, codecPicker;
    private readonly RadioButton compact, standard, high, depth16, depth24, depth32;
    private readonly CheckBox autoBitrate, autoConnect;
    private readonly Button play, pair, install, restore, refresh, reconnect, backgroundPlayback;
    private readonly Expander driverOptions;
    private readonly DispatcherTimer timer;
    private readonly string preferences = Path.Combine(OpenLdac.Data, "headset.txt");
    private readonly PlaybackRuntime runtime;
    private readonly string journal, legacyJournal = Path.Combine(OpenLdac.Data, "adapter.json");
    private readonly string autoPreference = Path.Combine(OpenLdac.Data, "auto-connect.txt");
    private Process worker;
    private string session, brokerSession, action, activeHeadset, log;
    private string pcmFormat;
    private string livePreset;
    private string liveCodec = "LDAC";
    private string linkState;
    private string audioSettingsError;
    private int liveDepth;
    private bool scanning, stopping, closePending, active, restartPending;
    private bool recoveryWasAvailable, restoreAfterSetup;
    private int maxBitrate = 990;
    private List<Choice> discoveredAdapters = new List<Choice>();
    private string automaticPair, watchedPeer;
    private DateTime nextDeviceCheck, nextBatteryCheck;
    private int? reportedBattery;
    private DateTime reportedBatteryAt, lastBatterySave;
    private int connectedSamples, disconnectedSamples;
    private bool watching, autoAttempted, closed, windowsConnected;
    private bool runtimeReady;
    private const string WindowsOutput = "windows-bluetooth";

    internal Dashboard(Window window) {
        this.window = window;
        runtime = new PlaybackRuntime(OpenLdac.Bundle);
        runtimeReady = runtime.Ready;
        journal = Path.Combine(runtime.StatePath, "adapter.json");
        adapter = View<ComboBox>("Adapter");
        headphones = View<ComboBox>("Headphones");
        codecPicker = View<ComboBox>("CodecPicker");
        var codecs = new List<Choice> { new Choice("auto", "Auto (prefer LDAC)", "Automatic"), new Choice("ldac", "LDAC", "Sony") };
        if(File.Exists(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"serein-lhdc-v5.dll")))codecs.Add(new Choice("lhdc-v5","LHDC V5 · experimental","LHDC"));
        if (File.Exists(Path.Combine(OpenLdac.Bundle, "openldac-aptx.dll"))) {
            codecs.Add(new Choice("aptx", "aptX", "aptX family"));
            codecs.Add(new Choice("aptx-hd", "aptX HD", "aptX family"));
        }
        if (File.Exists(Path.Combine(OpenLdac.Bundle, "openldac-opus.dll"))) {
            codecs.Add(new Choice("opus", "Opus (Android)", "Opus family"));
            codecs.Add(new Choice("opus-pipewire", "Opus (PipeWire)", "Opus family"));
        }
        if (File.Exists(Path.Combine(OpenLdac.Bundle, "openldac-sbc.dll"))) {
            codecs.Add(new Choice("sbc", "SBC", "SBC family"));
            codecs.Add(new Choice("sbc-xq", "SBC XQ", "SBC family"));
        }
        var groupedCodecs = new ListCollectionView(codecs);
        groupedCodecs.GroupDescriptions.Add(new PropertyGroupDescription("Family"));
        codecPicker.ItemsSource = groupedCodecs;
        codecPicker.SelectedIndex = 0;
        compact = View<RadioButton>("Quality330");
        standard = View<RadioButton>("Quality660");
        high = View<RadioButton>("Quality990");
        depth16 = View<RadioButton>("Depth16");
        depth24 = View<RadioButton>("Depth24");
        depth32 = View<RadioButton>("Depth32");
        autoBitrate = View<CheckBox>("AutoBitrate");
        autoConnect = View<CheckBox>("AutoConnect");
        try { if (File.Exists(autoPreference)) automaticPair = File.ReadAllText(autoPreference).Trim(); }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
        play = View<Button>("Play");
        pair = View<Button>("Pair");
        install = View<Button>("Install");
        restore = View<Button>("Restore");
        backgroundPlayback = View<Button>("BackgroundPlayback");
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
        autoConnect.Click += delegate { SaveAutoConnect(); };
        install.Click += delegate { InstallRuntime(); };
        restore.Click += delegate { Begin("restore"); };
        backgroundPlayback.Click += delegate { ChangeStartup(); };
        play.Click += delegate { if (WindowsManaged) LaunchSettings("ms-settings:sound"); else if (worker == null) Begin("play"); else Stop(); };
        pair.Click += delegate { if (WindowsManaged) LaunchSettings("ms-settings:bluetooth"); else Begin("pair"); };
        reconnect.Click += delegate {
            if (!active || stopping) return;
            restartPending = true;
            Stop();
        };
        View<Button>("Defaults").Click += delegate {
            View<ComboBox>("SbcBlocks").SelectedIndex = 3;
            View<ComboBox>("SbcSubbands").SelectedIndex = 1;
            View<ComboBox>("SbcAllocation").SelectedIndex = 0;
            View<CheckBox>("SbcOverride").IsChecked = false;
            View<Slider>("SbcBitpool").Value = SelectedCodec == "sbc-xq" ? 38 : 51;
            if (worker == null) codecPicker.SelectedIndex = 0;
            if (high.IsEnabled) high.IsChecked = true;
            else if (standard.IsEnabled) standard.IsChecked = true;
            else compact.IsChecked = true;
            depth24.IsChecked = true;
            autoBitrate.IsChecked = false;
        };
        View<Button>("Logs").Click += delegate { ShowLog(); };
        codecPicker.SelectionChanged += delegate {
            if (worker == null && HasSbcSettings) View<Slider>("SbcBitpool").Value = SelectedCodec == "sbc-xq" ? 38 : 51;
            AudioSettingsChanged(); UpdateButtons();
        };
        foreach (var name in new[] {"SbcBlocks", "SbcSubbands", "SbcAllocation"}) View<ComboBox>(name).SelectionChanged += delegate { SbcSettingsChanged(); };
        var bitpoolInteraction = new BitpoolInteraction(View<Slider>("SbcBitpool"), delegate { SbcSettingsChanged(true); }, AudioSettingsChanged);
        window.Closed += delegate { bitpoolInteraction.Dispose(); };
        View<CheckBox>("SbcOverride").Checked += delegate { SbcSettingsChanged(); };
        View<CheckBox>("SbcOverride").Unchecked += delegate { SbcSettingsChanged(); };
        adapter.SelectionChanged += delegate {
            if (!scanning && worker == null) {
                if (WindowsManaged) Present("Windows Bluetooth", "Choose your headphones in Windows Sound settings.");
                else if (adapter.SelectedItem != null) Present("Ready to connect", "Turn on your headphones, then start playback.");
            }
            UpdateButtons();
        };
        headphones.SelectionChanged += delegate {
            SetWatchedPeer();
            UpdateButtons();
        };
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

    private void UpdateBadge(string control, string value) {
        var label = View<TextBlock>(control);
        if (label.Text == value) return;
        label.Text = value;
        if (label.IsLoaded) Animate(label, UIElement.OpacityProperty, Math.Min(label.Opacity, .72), 1, 140);
    }

    private void ShowBattery(bool cached) {
        string detail = "No battery reading from Windows yet.";
        if (reportedBattery.HasValue) {
            detail = "Headphone battery: " + reportedBattery + "%";
            if (cached && reportedBatteryAt != DateTime.MinValue)
                detail = "Last battery reading: " + reportedBattery + "% · " + reportedBatteryAt.ToLocalTime().ToString("g");
        }
        var badge = View<Border>("BatteryBadge");
        badge.ToolTip = detail;
        System.Windows.Automation.AutomationProperties.SetName(badge, detail);
        View<Border>("BatteryFill").Width = (reportedBattery ?? 0) * .35;
        UpdateBadge("BatteryStatus", reportedBattery.HasValue ? reportedBattery.Value.ToString() : "—");
    }

    private static string BatteryFile(string id) {
        return id != null && Regex.IsMatch(id, "^[0-9a-fA-F]{12}$")
            ? Path.Combine(OpenLdac.Data, "battery-" + id.ToUpperInvariant() + ".txt") : null;
    }

    private void LoadBatteryReading(string id) {
        reportedBattery = null;
        reportedBatteryAt = lastBatterySave = DateTime.MinValue;
        string path = BatteryFile(id);
        if (path == null) return;
        try {
            if (!File.Exists(path) || new FileInfo(path).Length > 64) return;
            var fields = File.ReadAllText(path).Split(' ');
            int level;
            DateTime time;
            if (fields.Length == 2 && int.TryParse(fields[0], out level) && level >= 0 && level <= 100
                && DateTime.TryParseExact(fields[1], "O", CultureInfo.InvariantCulture, DateTimeStyles.RoundtripKind, out time)
                && time <= DateTime.UtcNow) {
                reportedBattery = level;
                reportedBatteryAt = lastBatterySave = time;
            }
        } catch (IOException) { } catch (UnauthorizedAccessException) { }
    }

    private void RecordBatteryReading(string id, int level, DateTime time) {
        bool save = reportedBattery != level || time - lastBatterySave >= TimeSpan.FromMinutes(15);
        reportedBattery = level;
        reportedBatteryAt = time;
        string path = BatteryFile(id);
        if (!save || path == null) return;
        try {
            Directory.CreateDirectory(OpenLdac.Data);
            File.WriteAllText(path, level.ToString(CultureInfo.InvariantCulture) + " " + time.ToString("O", CultureInfo.InvariantCulture));
            lastBatterySave = time;
        } catch (IOException) { } catch (UnauthorizedAccessException) { }
    }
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

    private string SelectedCodec { get { return ((Choice)codecPicker.SelectedItem).Id; } }
    private bool HasLdacSettings { get { return SelectedCodec == "ldac" || (SelectedCodec == "auto" && (!active || liveCodec == "LDAC")); } }
    private bool HasSbcSettings { get { return SelectedCodec == "sbc" || SelectedCodec == "sbc-xq"; } }
    private bool sbcUpdatingBounds;
    private string sbcNegotiation, sbcChannel = "Stereo";
    private int sbcAdvertisedMaximum = 53, sbcConnectionMaximum = 53;
    private int SbcNumber(string name) { return int.Parse(((ComboBoxItem)View<ComboBox>(name).SelectedItem).Content.ToString(), CultureInfo.InvariantCulture); }
    private int SbcBitpool { get { return (int)Math.Round(View<Slider>("SbcBitpool").Value, MidpointRounding.AwayFromZero); } }
    private void SbcSettingsChanged(bool previewOnly = false) {
        if (sbcUpdatingBounds) return;
        var slider = View<Slider>("SbcBitpool");
        bool over = View<CheckBox>("SbcOverride").IsChecked == true;
        View<TextBlock>("SbcWarning").Visibility = over ? Visibility.Visible : Visibility.Collapsed;
        if (worker == null) slider.Maximum = over ? Math.Min(250, (SelectedCodec == "sbc-xq" ? 16 : 32) * SbcNumber("SbcSubbands")) : 53;
        else if (sbcNegotiation != null) slider.Maximum = over ? sbcConnectionMaximum : Math.Min(sbcConnectionMaximum, sbcAdvertisedMaximum);
        Text("SbcBitpoolValue", SbcBitpool.ToString(CultureInfo.InvariantCulture));
        if (!previewOnly) AudioSettingsChanged();
    }
    private bool WindowsManaged { get { var choice = adapter.SelectedItem as Choice; return choice != null && choice.Id == WindowsOutput; } }

    private void LaunchSettings(string uri) {
        try { Process.Start(new ProcessStartInfo(uri) { UseShellExecute = true }); }
        catch (Win32Exception error) { Text("Footer", error.Message); }
    }

    private string SelectedPair {
        get {
            var radio = adapter.SelectedItem as Choice;
            var peer = headphones.SelectedItem as Choice;
            return radio == null || peer == null ? null : radio.Id + "\n" + peer.Id;
        }
    }

    private void SaveAutoConnect() {
        try {
            if (autoConnect.IsChecked == true) {
                Directory.CreateDirectory(OpenLdac.Data);
                File.WriteAllText(autoPreference, SelectedPair);
                automaticPair = SelectedPair;
                autoAttempted = false;
                nextDeviceCheck = DateTime.MinValue;
            } else {
                File.Delete(autoPreference);
                automaticPair = null;
            }
        } catch (IOException) { Text("Footer", "Could not save the automatic connection setting."); }
        catch (UnauthorizedAccessException) { Text("Footer", "Windows blocked the automatic connection setting."); }
        UpdateButtons();
    }

    private async void SetWatchedPeer() {
        var peer = headphones.SelectedItem as Choice;
        string id = peer == null ? null : peer.Id;
        if (id == watchedPeer) return;
        watchedPeer = id;
        LoadBatteryReading(id);
        windowsConnected = false;
        autoAttempted = false;
        connectedSamples = disconnectedSamples = 0;
        nextDeviceCheck = nextBatteryCheck = DateTime.MinValue;
        ShowBattery(true);
        if (id == null || reportedBattery.HasValue) return;
        var cached = await Task.Run(() => Devices.BatteryFromWindows(id, true));
        if (!closed && watchedPeer == id && !reportedBattery.HasValue && cached.HasValue) {
            RecordBatteryReading(id, cached.Value, DateTime.UtcNow);
            ShowBattery(true);
        }
    }

    private async void WatchWindowsConnection() {
        var now = DateTime.UtcNow;
        if (watching || scanning || watchedPeer == null || now < nextDeviceCheck) return;
        watching = true;
        nextDeviceCheck = now.AddSeconds(2);
        string id = watchedPeer;
        bool readBattery = now >= nextBatteryCheck;
        try {
            var status = await Task.Run(() => Devices.Status(id, readBattery));
            if (closed || watchedPeer != id || worker != null) return;
            if (!status.Connected) {
                connectedSamples = 0;
                disconnectedSamples = Math.Min(disconnectedSamples + 1, 3);
                if (disconnectedSamples == 3) {
                    if (windowsConnected) Text("Status", "Disconnected");
                    windowsConnected = false;
                    autoAttempted = false;
                    nextBatteryCheck = DateTime.MinValue;
                    ShowBattery(true);
                }
                return;
            }
            if (!windowsConnected && RecoveryAdapter() == null) Text("Status", "Connected in Windows");
            windowsConnected = true;
            connectedSamples = Math.Min(connectedSamples + 1, 2);
            if (status.Battery.HasValue) RecordBatteryReading(id, status.Battery.Value, now);
            if (readBattery && status.Connected) nextBatteryCheck = now.AddSeconds(20);
            ShowBattery(!status.Battery.HasValue);
            disconnectedSamples = 0;
            if (connectedSamples < 2 || !runtimeReady || automaticPair == null || SelectedPair != automaticPair || autoAttempted || RecoveryAdapter() != null) return;
            autoAttempted = true;
            if (Devices.HasAnyOpenLdacBond(runtime.StatePath, id) || Devices.HasAnyOpenLdacBond(OpenLdac.Data, id))
                Present("Connected in Windows", "Disconnect these headphones in Windows Bluetooth settings, then start serein playback.");
            else Present("Pair once in serein", "Use Pair and play to set up automatic playback for these headphones.");
        } catch (IOException) { }
        catch (UnauthorizedAccessException) { }
        finally { watching = false; }
    }

    private async Task Discover(bool announce = true) {
        if (worker != null || scanning) return;
        scanning = true;
        UpdateButtons();
        try {
            string device = (adapter.SelectedItem as Choice ?? new Choice("", "")).Id;
            string peer = (headphones.SelectedItem as Choice ?? new Choice("", "")).Id;
            discoveredAdapters = await Task.Run(() => Devices.Adapters());
            var peers = await Task.Run(() => Devices.Headphones(OpenLdac.Data, runtime.StatePath));
            if (peer.Length == 0 && automaticPair != null) {
                var savedPair = automaticPair.Split('\n');
                if (savedPair.Length == 2) {
                    peer = savedPair[1];
                    if (device.Length == 0) device = savedPair[0];
                }
            }
            if (peer.Length == 0 && File.Exists(preferences)) peer = File.ReadAllText(preferences).Trim();
            string recoveryAdapter = RecoveryAdapter();
            var adapters = recoveryAdapter == null
                ? discoveredAdapters.Where(item => IsService(item, "BTHUSB")).ToList()
                : discoveredAdapters.Where(item => SameId(item.Id, recoveryAdapter)).ToList();
            if (recoveryAdapter == null)
                adapters.Insert(0, new Choice(WindowsOutput, "Windows Bluetooth (built-in or USB)"));
            adapter.ItemsSource = adapters;
            headphones.ItemsSource = peers;
            var rememberedAdapter = automaticPair == null ? null : automaticPair.Split('\n')[0];
            adapter.SelectedItem = adapters.FirstOrDefault(item => StringComparer.OrdinalIgnoreCase.Equals(item.Id, device))
                ?? adapters.FirstOrDefault(item => StringComparer.OrdinalIgnoreCase.Equals(item.Id, rememberedAdapter)) ?? adapters.FirstOrDefault();
            headphones.SelectedItem = peers.FirstOrDefault(item => StringComparer.OrdinalIgnoreCase.Equals(item.Id, peer))
                ?? peers.FirstOrDefault();
            if (!announce) return;
            if (adapters.Count == 0 && recoveryAdapter != null) Present("Restore pending", "Reconnect the adapter to its original USB port and refresh devices.");
            else if (adapters.Count == 0) Present("Adapter unavailable", "Plug in a compatible USB Bluetooth adapter.");
            else if (recoveryAdapter != null) Present("Restore pending", "Restore the adapter to Windows Bluetooth in Driver options.");
            else if (WindowsManaged) Present("Windows Bluetooth", "Choose your headphones in Windows Sound settings.");
            else if (peers.Count == 0) Present("Choose headphones", "Pair your headphones in Windows Bluetooth settings, then refresh devices.");
            else Present("Ready to connect", "Turn on your headphones, then start playback.");
        } catch (Exception error) {
            Present("Device check failed", error.Message);
        } finally {
            scanning = false;
            UpdateButtons();
        }
    }

    private string RecoveryAdapter() {
        var protectedRecord = ReadRecoveryAdapter(journal);
        if (protectedRecord != null) return protectedRecord;

        var legacy = ReadRecoveryAdapter(legacyJournal);
        if (legacy != null) {
            var device = discoveredAdapters.FirstOrDefault(item => SameId(item.Id, legacy));
            if (device == null || IsService(device, "WinUSB")) return legacy;
        }

        var barrot = discoveredAdapters.FirstOrDefault(item => Devices.BarrotUsb(item.Id) && IsService(item, "WinUSB"));
        return barrot == null ? null : barrot.Id;
    }

    private static bool SameId(string first, string second) {
        return StringComparer.OrdinalIgnoreCase.Equals(first, second);
    }

    private static bool IsService(Choice adapter, string service) {
        return StringComparer.OrdinalIgnoreCase.Equals(adapter.DriverService, service);
    }

    private static string ReadRecoveryAdapter(string path) {
        try {
            using (var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete)) {
                if (file.Length > 8192) return null;
                using (var reader = new StreamReader(file)) {
                    var data = new JavaScriptSerializer { RecursionLimit = 8 }.DeserializeObject(reader.ReadToEnd())
                        as Dictionary<string, object>;
                    object value;
                    string id = data != null && data.TryGetValue("Instance", out value) ? value as string : null;
                    return Devices.SupportedUsb(id) ? id : null;
                }
            }
        } catch (IOException) { return null; }
        catch (UnauthorizedAccessException) { return null; }
        catch (ArgumentException) { return null; }
        catch (InvalidOperationException) { return null; }
    }

    private void InstallRuntime() {
        if (worker != null) return;
        try {
            action = "install";
            brokerSession = null;
            worker = runtime.Install();
            if (worker == null) throw new InvalidOperationException("Windows did not start playback setup.");
            Present("Setting up playback", "Approve Windows setup to install the protected playback files.");
        } catch (Win32Exception error) {
            Present("Setup stopped", error.NativeErrorCode == 1223 ? "Windows approval was cancelled." : error.Message);
        } catch (Exception error) {
            Present("Setup stopped", error.Message);
        }
        UpdateButtons();
    }

    private async void Begin(string nextAction) {
        if (worker != null || scanning) return;
        if (WindowsManaged && nextAction != "restore") return;
        var radio = adapter.SelectedItem as Choice;
        var peer = headphones.SelectedItem as Choice;
        var instance = nextAction == "restore" ? RecoveryAdapter() : radio == null ? null : radio.Id;
        if (instance == null || (nextAction != "restore" && peer == null)) return;
        if (nextAction != "restore") {
            scanning = true;
            UpdateButtons();
            bool connected;
            try { connected = await Task.Run(() => Devices.Status(peer.Id, false).Connected); }
            catch (Exception error) {
                if (!closed) Present("Could not check Bluetooth", error.Message);
                return;
            }
            finally { scanning = false; UpdateButtons(); }
            if (closed) return;
            if (connected) {
                Present("Connected in Windows", "Disconnect these headphones in Windows or turn them off, then start serein playback.");
                return;
            }
        }
        runtimeReady = runtime.Ready;
        if (!runtimeReady) {
            restoreAfterSetup = nextAction == "restore";
            InstallRuntime();
            if (worker == null) restoreAfterSetup = false;
            return;
        }
        if (nextAction == "pair" && MessageBox.Show(window,
                "Put your headphones in Bluetooth pairing mode. A successful pairing replaces any saved serein key and may require you to pair again in Windows. Continue?",
                "Pair headphones", MessageBoxButton.YesNo, MessageBoxImage.Warning, MessageBoxResult.No) != MessageBoxResult.Yes)
            return;
        if (nextAction == "play" || nextAction == "pair") autoAttempted = true;
        try {
            var id = Guid.NewGuid().ToString("N");
            session = Path.Combine(OpenLdac.Data, "sessions", id);
            brokerSession = Path.Combine(runtime.StatePath, "sessions", id);
            pcmFormat = null;
            sbcNegotiation = null;
            audioSettingsError = null;
            linkState = null;
            Directory.CreateDirectory(session);
            log = Path.Combine(brokerSession, "audio.log");
            action = nextAction;
            activeHeadset = peer == null ? null : peer.Name;
            if (peer != null) File.WriteAllText(preferences, peer.Id);
            WriteAudioSettings();
            var script = Path.Combine(runtime.DirectoryPath, "Session.ps1");
            string owner;
            using (var process = Process.GetCurrentProcess()) {
                owner = process.Id.ToString(CultureInfo.InvariantCulture) + " -OwnerStarted "
                    + process.StartTime.ToFileTimeUtc().ToString(CultureInfo.InvariantCulture);
            }
            var arguments = "-NoLogo -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File " + Quote(script)
                + " -Action " + nextAction + " -Instance " + Quote(instance) + " -Session " + id
                + " -Owner " + owner + " -Bitrate " + Bitrate
                + " -Codec " + SelectedCodec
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

    private void ChangeStartup() {
        if (worker != null || scanning) return;
        var radio = adapter.SelectedItem as Choice;
        var peer = headphones.SelectedItem as Choice;
        bool enable = !runtime.StartsAtLogon;
        if (enable) {
            if (!runtime.Ready || radio == null || peer == null) return;
            if (!Devices.HasOpenLdacBond(runtime.StatePath, radio.Id, peer.Id)) {
                Present("serein pairing required", "Pair and play once before enabling playback at sign-in.");
                return;
            }
            if (MessageBox.Show(window, "At sign-in serein will take over this USB adapter and wait for these headphones. Windows Bluetooth on this adapter is restored when you turn off background playback. Continue?",
                    "Start LDAC at sign-in", MessageBoxButton.YesNo, MessageBoxImage.Information, MessageBoxResult.No) != MessageBoxResult.Yes)
                return;
        }
        try {
            worker = runtime.ConfigureStartup(enable, radio == null ? null : radio.Id, peer == null ? null : peer.Id, Bitrate);
            if (worker == null) throw new InvalidOperationException("Windows did not start playback setup.");
            action = "startup";
            Present(enable ? "Setting up background playback" : "Stopping background playback", "Waiting for Windows.");
            UpdateButtons();
        } catch (Exception error) {
            Present("Could not change background playback", error.Message);
        }
    }

    private async void Tick() {
        if (worker == null) { WatchWindowsConnection(); return; }
        if (action == "startup") {
            if (!worker.HasExited) return;
            int exit = worker.ExitCode;
            worker.Dispose();
            worker = null;
            if (!closePending) await Discover(false);
            Present(exit == 0 ? (runtime.StartsAtLogon ? "Background playback enabled" : "Background playback disabled") : "Background playback setup needs attention",
                exit == 0 ? (runtime.StartsAtLogon ? "serein is starting now and will also start at Windows sign-in."
                : RecoveryAdapter() != null ? "Use Restore Windows Bluetooth to finish returning the adapter." : "Windows Bluetooth is available again.")
                : exit == 18 ? "The stop request is still pending. Try turning off background playback again after the adapter is restored."
                : exit == 19 ? "The task is saved for your next sign-in. Windows could not start it in this session."
                : "Check that setup was approved using the same Windows account and that the selected headphones are paired with serein.");
            UpdateButtons();
            if (closePending) window.Close();
            return;
        }
        if (action == "install") {
            if (!worker.HasExited) return;
            int setupExit = worker.ExitCode;
            worker.Dispose();
            worker = null;
            runtimeReady = setupExit == 0 && runtime.Ready;
            bool restoreNow = runtimeReady && restoreAfterSetup && !closePending;
            restoreAfterSetup = false;
            Present(runtimeReady ? "Playback setup ready" : "Playback setup failed", runtimeReady
                ? "Choose Restore Windows Bluetooth or start playback when ready."
                : "Windows could not install or verify the protected playback files.");
            UpdateButtons();
            if (closePending) window.Close();
            else if (restoreNow) Begin("restore");
            return;
        }
        var state = ReadStatus();
        if (worker.HasExited) {
            int exit = worker.ExitCode;
            worker.Dispose();
            worker = null;
            active = false;
            stopping = false;
            nextDeviceCheck = DateTime.UtcNow.AddSeconds(8);
            nextBatteryCheck = DateTime.MinValue;
            bool restored = state.Length > 0 && state[0] == "stopped" && exit == 0;
            bool restoringDriver = action == "restore";
            if (restored && restoringDriver && !File.Exists(journal)) {
                try { File.Delete(legacyJournal); } catch (IOException) { } catch (UnauthorizedAccessException) { }
            }
            bool restart = restartPending && restored && !closePending;
            restartPending = false;
            if (!closePending && (restoringDriver || restored)) await Discover(false);
            if (exit == 13) Present("Use your Windows account", "Approve the Windows admin prompt using the account that opened serein.");
            else if (exit == 17) Present("Playback setup needs attention", "serein could not verify its protected driver files or session storage.");
            else if (state.Length > 0 && state[0] == "error") Present("Session ended", UserError(state[1]));
            else if (state.Length > 0 && state[0] == "installed") Present("Driver installed", state[1]);
            else if (state.Length > 0 && state[0] == "stopped") Present("Ready to connect", state[1]);
            else Present("Session ended", "Windows ended the driver session (exit " + exit + "). Check the session log.");
            UpdateButtons();
            if (closePending) window.Close();
            else if (restart) Begin("play");
            return;
        }
        if (state.Length > 0 && state[0] == "restoring") {
            stopping = true;
            Present("Restoring Bluetooth", "Stopping playback and returning the adapter to Windows.");
            UpdateButtons();
            return;
        }
        if (stopping) {
            Present("Stopping playback", "Waiting for the audio stream to close.");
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
        foreach (var line in lines) {
            if (line == sbcNegotiation) continue;
            var limits = Regex.Match(line, @"^OPENLDAC_SBC ([0-9]{1,3}) ([0-9]{1,3}) ([0-9]{1,3}) (4|8|12|16) (4|8) (snr|loudness) ([123])$");
            if (!limits.Success) continue;
            int minimum = int.Parse(limits.Groups[1].Value), maximum = int.Parse(limits.Groups[2].Value);
            if (minimum < 2 || maximum > 250 || minimum > maximum) continue;
            sbcNegotiation = line;
            sbcAdvertisedMaximum = int.Parse(limits.Groups[3].Value);
            sbcConnectionMaximum = maximum;
            sbcChannel = limits.Groups[7].Value == "1" ? "Dual channel" : limits.Groups[7].Value == "2" ? "Stereo" : "Joint stereo";
            var slider = View<Slider>("SbcBitpool");
            sbcUpdatingBounds = true;
            try { slider.Minimum = 2; slider.Maximum = maximum; slider.Minimum = minimum; }
            finally { sbcUpdatingBounds = false; }
            Text("SbcBitpoolValue", SbcBitpool.ToString(CultureInfo.InvariantCulture));
            Text("SbcLimit", "Device maximum " + limits.Groups[3].Value + "; encoder range " + minimum + "–" + maximum + ". Higher values require a listening test.");
            AudioSettingsChanged();
        }
        for (int i = lines.Length - 1; i >= 0; i--) {
            if (lines[i] == "OPENLDAC_PAUSED") {
                Present("Paused", "Playback is paused by your headphones.");
                UpdateButtons();
                return;
            }
            var stream = Regex.Match(lines[i], @"^OPENLDAC_STREAM (LDAC|SBC|SBC-XQ|aptX|aptX-HD|Opus|Opus-PipeWire|LHDC-V5) 48000 Stereo ([0-9]{1,4}) ([0-9]{1,4}) (0|16|24|32)(?: ([0-9]{1,4}))?$");
            if (!stream.Success) continue;
            liveCodec = stream.Groups[1].Value.Replace('-', ' ');
            maxBitrate = int.Parse(stream.Groups[3].Value);
            var value = stream.Groups[5].Success ? stream.Groups[5].Value : "—";
            Present("Streaming", "Sending the Windows default audio output to your headphones.", stream.Groups[2].Value, value,
                int.Parse(stream.Groups[4].Value));
            UpdateButtons();
            return;
        }
        if (state.Length > 0 && state[0] == "waiting") {
            pcmFormat = null;
            linkState = null;
            Present("Waiting for headphones", state[1]);
            UpdateButtons();
        } else if (state.Length > 0 && state[0] == "connecting") Present("Connecting", "Turn on the headphones if they are off. serein will connect directly.");
    }

    private static string UserError(string message) {
        if (message.StartsWith("Already paired", StringComparison.Ordinal))
            return "These headphones already have an serein pairing. Choose Start playback.";
        if (message.StartsWith("Playback needs an serein bond", StringComparison.Ordinal))
            return "Put the headphones in pairing mode and choose Pair and play.";
        if (message.StartsWith("Classic Bluetooth pairing: Controller(5)", StringComparison.Ordinal)
            || message.StartsWith("Classic Bluetooth pairing: Controller(6)", StringComparison.Ordinal))
            return "The headset rejected the saved pairing. Put it in pairing mode and choose Pair and play.";
        return message;
    }

    private string[] ReadStatus() {
        try {
            string[] lines;
            using (var file = new FileStream(Path.Combine(brokerSession, "status.txt"), FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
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
        if (stopping || worker == null || action == "install") return;
        try {
            File.WriteAllText(Path.Combine(session, "stop"), "");
            stopping = true;
            UpdateButtons();
        } catch (Exception error) { Text("Footer", error.Message); }
    }

    private void OnClosing(object sender, CancelEventArgs args) {
        if (worker == null) {
            closed = true;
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
        if (HasSbcSettings) settings += " sbc " + SbcNumber("SbcBlocks") + " " + SbcNumber("SbcSubbands") + " "
            + (View<ComboBox>("SbcAllocation").SelectedIndex == 1 ? "snr" : "loudness") + " "
            + SbcBitpool.ToString(CultureInfo.InvariantCulture) + " " + (View<CheckBox>("SbcOverride").IsChecked == true ? "1" : "0");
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
            Text("Rate", HasLdacSettings ? Bitrate.ToString() : "—");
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
        Text("Rate", active ? measured : !stopping && !WindowsManaged && HasLdacSettings ? Bitrate.ToString() : "—");
        Text("Format", WindowsManaged ? "Playback managed by Windows" : active ? "3-second send rate / " + configured + " kbps mode" : stopping ? "" : HasLdacSettings ? "Target LDAC bitrate" : "Bitrate set on connection");
        Text("Codec", active ? liveCodec : "—");
        Text("SampleRate", active ? "48 kHz" : "—");
        Text("Channels", active ? (liveCodec.StartsWith("SBC", StringComparison.Ordinal) ? sbcChannel : "Stereo") : "—");
        Text("ActivePcmDepth", active && liveDepth != 0 ? liveDepth + "-bit" : "—");
        string signal = !active ? "—" : linkState == "good" ? "Good"
            : linkState == "weak" ? "Weak" : linkState == "congested" ? "Congested" : "—";
        var signalBadge = View<Border>("SignalBadge");
        string signalDetail = signal == "—" ? "Bluetooth link quality unavailable" : "Bluetooth link quality: " + signal;
        signalBadge.ToolTip = signalDetail;
        System.Windows.Automation.AutomationProperties.SetName(signalBadge, signalDetail);
        UpdateBadge("SignalStatus", signal);
        if (active) ShowBattery(true);
        Text("Footer", active && pcmFormat != null ? "Windows default audio / " + pcmFormat : "Windows default audio");
        ShowAudioSettingsHint();
        View<System.Windows.Shapes.Ellipse>("Activity").Fill = new SolidColorBrush(active
            ? Color.FromRgb(232, 232, 232) : Color.FromRgb(158, 158, 158));
    }

    private void ShowAudioSettingsHint() {
        if (WindowsManaged) {
            Text("SetupHint", "Windows selects the codec supported by your adapter and headphones.");
            return;
        }
        if (!HasLdacSettings) {
            string mode = active ? liveCodec : ((Choice)codecPicker.SelectedItem).Name;
            Text("SetupHint", mode == "SBC XQ" || mode == "SBC-XQ" ? "Experimental dual-channel SBC. If playback is silent or distorted, stop and choose SBC."
                : mode == "aptX HD" ? "24-bit PCM at 48 kHz." : "16-bit PCM at 48 kHz.");
            return;
        }
        string hint = "PCM bit depth applies before LDAC encoding.";
        bool adaptive = autoBitrate.IsChecked == true;
        int supportedPreset = Math.Min(Bitrate, maxBitrate);
        bool ratePending = active && (adaptive ? int.Parse(livePreset) > supportedPreset : livePreset != supportedPreset.ToString());
        bool depthPending = active && liveDepth != BitDepth;
        if (ratePending && depthPending) hint = "Applying bitrate and PCM bit depth…";
        else if (ratePending) hint = "Switching to " + supportedPreset + " kbps…";
        else if (depthPending) hint = "Switching to " + BitDepth + "-bit PCM…";
        else if (active && adaptive && int.Parse(livePreset) < supportedPreset) hint = "Auto bitrate is using " + livePreset + " kbps.";
        else if (active && maxBitrate < Bitrate) hint = "The " + Bitrate + " kbps preset is limited to " + maxBitrate + " kbps on this connection.";
        else if (active && adaptive && linkState == "congestion-only") hint = "Auto bitrate is monitoring transmit congestion.";
        else if (adaptive) hint = "Auto bitrate uses your selected preset as the maximum.";
        else if (active && maxBitrate < 990) hint = "This connection supports up to " + maxBitrate + " kbps.";
        Text("SetupHint", audioSettingsError ?? hint);
    }

    private void UpdateButtons() {
        bool busy = worker != null;
        bool selected = adapter.SelectedItem != null;
        bool hasPeer = headphones.SelectedItem != null;
        bool prepared = RecoveryAdapter() != null;
        bool native = WindowsManaged;
        bool startup = runtime.StartsAtLogon;
        var radio = adapter.SelectedItem as Choice;
        bool barrot = radio != null && radio.Id.StartsWith(@"USB\VID_33FA", StringComparison.OrdinalIgnoreCase);
        if (!busy) {
            if (prepared && !recoveryWasAvailable) driverOptions.IsExpanded = true;
            recoveryWasAvailable = prepared;
        }
        ShowDriverAction(prepared, busy);
        adapter.IsEnabled = !busy && !scanning && !prepared;
        headphones.IsEnabled = !busy && !scanning;
        refresh.IsEnabled = !busy && !scanning;
        codecPicker.IsEnabled = !busy && !scanning;
        View<DockPanel>("CodecSettings").Visibility = native ? Visibility.Collapsed : Visibility.Visible;
        View<StackPanel>("RatePanel").Visibility = !native && (active || HasLdacSettings) ? Visibility.Visible : Visibility.Collapsed;
        View<Grid>("StreamDetails").Visibility = !native && active ? Visibility.Visible : Visibility.Collapsed;
        View<StackPanel>("LdacSettings").Visibility = !native && HasLdacSettings ? Visibility.Visible : Visibility.Collapsed;
        View<StackPanel>("SbcSettings").Visibility = !native && HasSbcSettings ? Visibility.Visible : Visibility.Collapsed;
        driverOptions.Visibility = native && !prepared && !startup ? Visibility.Collapsed : Visibility.Visible;
        install.IsEnabled = !busy && !scanning && !runtimeReady && !native;
        restore.IsEnabled = !busy && !scanning && prepared && !startup;
        pair.IsEnabled = !busy && !scanning && (native || (selected && hasPeer && !prepared && !startup));
        backgroundPlayback.Content = startup ? "Turn off background playback" : "Start LDAC at Windows sign-in";
        backgroundPlayback.Visibility = startup || barrot ? Visibility.Visible : Visibility.Collapsed;
        backgroundPlayback.IsEnabled = !busy && !scanning && (startup || (runtimeReady && hasPeer && !prepared));
        pair.Content = native ? "Bluetooth _settings" : "_Pair and play";
        pair.Visibility = active ? Visibility.Collapsed : Visibility.Visible;
        reconnect.Visibility = active ? Visibility.Visible : Visibility.Collapsed;
        reconnect.IsEnabled = active && !stopping;
        play.Content = native ? "Windows _sound" : busy ? (stopping ? "Disconnecting…" : active ? "_Disconnect" : "_Stop") : "_Start playback";
        play.IsEnabled = busy ? (!stopping && (action == "play" || action == "pair")) : (!scanning && (native || (selected && hasPeer && !prepared && !startup)));
        bool canSetBitrate = !busy || (!stopping && (action == "play" || action == "pair"));
        View<StackPanel>("SbcSettings").IsEnabled = canSetBitrate && !scanning;
        compact.IsEnabled = canSetBitrate;
        standard.IsEnabled = canSetBitrate && (!active || maxBitrate >= 660);
        high.IsEnabled = canSetBitrate && (!active || maxBitrate >= 990);
        depth16.IsEnabled = depth24.IsEnabled = depth32.IsEnabled = canSetBitrate;
        autoBitrate.IsEnabled = canSetBitrate;
        autoConnect.Visibility = native ? Visibility.Collapsed : Visibility.Visible;
        autoConnect.IsEnabled = !native && !busy && !scanning && selected && hasPeer;
        autoConnect.IsChecked = automaticPair != null && SelectedPair == automaticPair;
        View<Button>("Defaults").Visibility = native ? Visibility.Collapsed : Visibility.Visible;
        View<Button>("Defaults").IsEnabled = canSetBitrate && (!busy || HasLdacSettings);
    }

    private void ShowDriverAction(bool prepared, bool busy) {
        install.Visibility = prepared || runtimeReady ? Visibility.Collapsed : Visibility.Visible;
        restore.Visibility = prepared ? Visibility.Visible : Visibility.Collapsed;
        Text("DriverHint", busy ? "Stop playback to change the driver."
            : runtime.StartsAtLogon ? "The USB adapter is reserved for serein after sign-in."
            : prepared ? "Restore the adapter for Windows Bluetooth."
            : runtimeReady ? "WinUSB is used only while playback is active." : "Set up the protected playback files. This leaves the driver in place.");
    }

    private void ShowLog() {
        string audio = string.Join(Environment.NewLine, Tail(log ?? ""));
        string errors = brokerSession == null ? "" : string.Join(Environment.NewLine, Tail(Path.Combine(brokerSession, "error.log")));
        var contents = string.Join(Environment.NewLine, new[] { audio, errors }.Where(text => text.Length != 0));
        if (contents.Length == 0) contents = "Start a session to see driver and audio diagnostics.";
        var display = new TextBox { Text = contents, IsReadOnly = true, Padding = new Thickness(12), FontFamily = new FontFamily("Consolas"),
            TextWrapping = TextWrapping.Wrap, VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            Background = window.Background, Foreground = window.Foreground, BorderThickness = new Thickness(0) };
        var dialog = new Window { Title = "serein session log", Owner = window, Width = 720, Height = 500,
            WindowStartupLocation = WindowStartupLocation.CenterOwner, Content = display, Icon = window.Icon };
        OpenLdac.MatchCaption(dialog);
        dialog.ShowDialog();
    }

    internal void Snapshot(string file, string mode) {
        adapter.ItemsSource = mode == "--snapshot-windows" ? new[] { new Choice(WindowsOutput, "Windows Bluetooth (built-in or USB)") }
            : new[] { new Choice("fixture", "UGREEN Bluetooth 5.4 · Barrot") };
        headphones.ItemsSource = new[] { new Choice("fixture", "Sony WH-1000XM5") };
        adapter.SelectedIndex = headphones.SelectedIndex = 0;
        if (mode == "--snapshot-sbc") {
            codecPicker.SelectedItem = codecPicker.Items.Cast<Choice>().First(choice => choice.Id == "sbc");
            Present("SBC settings preview", "Interface preview — no Bluetooth session is running.");
            UpdateButtons();
        } else if (mode == "--snapshot-stream") {
            pcmFormat = "32-bit float";
            reportedBattery = 82;
            linkState = "good";
            autoBitrate.IsChecked = true;
            Present("Streaming", "Sending the Windows default audio output to your headphones.", "660", "659", 24);
            play.Content = "_Disconnect";
            pair.Visibility = Visibility.Collapsed;
            restore.IsEnabled = install.IsEnabled = refresh.IsEnabled = false;
            adapter.IsEnabled = headphones.IsEnabled = codecPicker.IsEnabled = autoConnect.IsEnabled = false;
            reconnect.Visibility = Visibility.Visible;
            reconnect.IsEnabled = true;
        } else if (mode == "--snapshot-windows") {
            Present("Connected in Windows", "Choose your headphones in Windows Sound settings.");
        } else {
            Present("Ready to connect", "Turn on your headphones, then start playback.");
            if (mode == "--snapshot-driver") {
                Present("Restore pending", "Restore the adapter to Windows Bluetooth in Driver options.");
                play.IsEnabled = pair.IsEnabled = false;
                driverOptions.IsExpanded = true;
                ShowDriverAction(true, false);
                restore.IsEnabled = true;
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

internal static partial class Devices {
    internal static bool BarrotUsb(string id) {
        return id != null && Regex.IsMatch(id, @"^USB\\VID_33FA&PID_0010\\[A-Za-z0-9&_.-]+$", RegexOptions.IgnoreCase);
    }

    internal static bool SupportedUsb(string id) {
        return id != null && Regex.IsMatch(id, @"^USB\\(?:VID_33FA&PID_001[02]|VID_0A12&PID_0001|VID_8087&PID_00(?:26|29|32|33))\\[A-Za-z0-9&_.-]+$", RegexOptions.IgnoreCase);
    }

    internal static List<Choice> Adapters() {
        var result = new List<Choice>();
        using (var search = new ManagementObjectSearcher("SELECT Name, PNPDeviceID, Service, Present FROM Win32_PnPEntity WHERE Present = TRUE"))
        using (var devices = search.Get()) {
            foreach (ManagementObject device in devices) {
                using (device) {
                    var id = device["PNPDeviceID"] as string;
                    if (!SupportedUsb(id)) continue;
                    var name = device["Name"] as string ?? "USB Bluetooth adapter";
                    if (!id.StartsWith(@"USB\VID_33FA", StringComparison.OrdinalIgnoreCase)) name += " (experimental)";
                    result.Add(new Choice(id, name) { DriverService = device["Service"] as string });
                }
            }
        }
        return result;
    }

    internal static List<Choice> Headphones(params string[] roots) {
        var choices = new Dictionary<string, Choice>(StringComparer.OrdinalIgnoreCase);
        var search = new BluetoothSearch { Size = Marshal.SizeOf(typeof(BluetoothSearch)), Remembered = true, Authenticated = true, Connected = true };
        var info = new BluetoothDevice { Size = Marshal.SizeOf(typeof(BluetoothDevice)) };
        var handle = BluetoothFindFirstDevice(ref search, ref info);
        if (handle != IntPtr.Zero) {
            try {
                do {
                    var id = info.Address.ToString("X12");
                    if ((info.Class & 0x1F00) == 0x0400 || (info.Class & 0x200000) != 0)
                        choices[id] = new Choice(id, string.IsNullOrEmpty(info.Name) ? "Bluetooth audio device" : info.Name);
                } while (BluetoothFindNextDevice(handle, ref info));
            } finally { BluetoothFindDeviceClose(handle); }
        }
        foreach (var root in roots) {
            var bonds = Path.Combine(root, "bonds");
            if (!Directory.Exists(bonds)) continue;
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

    internal static bool HasAnyOpenLdacBond(string root, string address) {
        var bonds = Path.Combine(root, "bonds");
        return Directory.Exists(bonds) && Directory.EnumerateFiles(bonds, "*-" + address + ".key").Any();
    }

    internal static bool HasOpenLdacBond(string root, string instance, string address) {
        var bonds = Path.Combine(root, "bonds");
        try {
            var identities = new JavaScriptSerializer().Deserialize<Dictionary<string, string>>(File.ReadAllText(Path.Combine(root, "controllers.json")));
            string controller;
            return identities != null && identities.TryGetValue(instance, out controller) && controller != null && Regex.IsMatch(controller, "^[a-fA-F0-9]{12}$")
                && Regex.IsMatch(address, "^[a-fA-F0-9]{12}$") && File.Exists(Path.Combine(bonds, controller + "-" + address + ".key"));
        } catch (IOException) { return false; }
        catch (UnauthorizedAccessException) { return false; }
        catch (ArgumentException) { return false; }
        catch (InvalidOperationException) { return false; }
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
