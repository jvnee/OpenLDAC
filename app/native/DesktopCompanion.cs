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
using System.Windows.Media.Animation;
using System.Windows.Threading;
using Forms = System.Windows.Forms;

// Desktop-only features stay outside the audio service and never require elevation.
internal sealed class DesktopCompanion : IDisposable {
    readonly Window window;
    readonly Func<bool> installed;
    readonly Func<bool> setupBusy;
    readonly Forms.NotifyIcon tray;
    readonly DispatcherTimer updateTimer;
    readonly DispatcherTimer statusTimer;
    readonly PlaybackPanel playbackPanel;
    readonly DesktopSettingsPanel desktopSettings;
    readonly StabilityTuner tuner;
    readonly StabilityTunerPanel tunerPanel;
    readonly DesktopShortcuts shortcuts;
    readonly OutputSwitching outputSwitching;
    readonly bool isolated;
    DesktopPreferences desktopPreferences;
    string nativeOutputId;
    DateTime outputsReadAt;
    bool outputBusy;
    PlaybackPanel compactPanel;
    Window flyout;
    Rect flyoutArea;
    Point flyoutAnchor;
    TextBlock flyoutName, flyoutStatus, flyoutBattery, flyoutRate, flyoutUpdate;
    string updateMessage;
    ContextMenu flyoutMenu;
    bool showDownloads;
    PlaybackControlReply controls = new PlaybackControlReply { Error = "Waiting for playback controls." };
    bool controlBusy;
    bool nativeReady;
    string controlMessage;
    DateTime retryRequestedAt;
    bool retryPending;
    Border flyoutBatteryFill, flyoutBatteryBadge;
    PlaybackStatus snapshot = new PlaybackStatus();
    DateTime nextBattery, nextPoll;
    string peerIdentity;
    int? battery;
    bool connected, polling;
    SonyControl.State noiseState;
    bool noiseBusy;
    bool quitting, checking, disposed;
    static readonly Uri Releases = new Uri("https://github.com/jvnee/serein/releases/latest");

    internal DesktopCompanion(Window window, Func<bool> installed, Func<bool> setupBusy = null, bool isolated = false) {
        this.window = window;
        this.installed = installed;
        this.setupBusy = setupBusy ?? (() => false);
        this.isolated=isolated;
        desktopPreferences=isolated ? new DesktopPreferences() : DesktopPreferences.Load();
        outputSwitching=new OutputSwitching(new WindowsAudioOutputs());
        shortcuts=new DesktopShortcuts(window,OnShortcut);
        desktopSettings=new DesktopSettingsPanel(desktopPreferences,SaveDesktopPreferences,ReadOutputs);
        ((Border)window.FindName("DesktopSettingsHost")).Child=desktopSettings.View;
        tuner=new StabilityTuner(()=>controls,async value=>{
            if(controlBusy || disposed || setupBusy() || !controls.Available)return false;
            ulong key=controls.Key;
            await SavePreferences(value);
            return !disposed && controls.Available && controls.Key==key && StabilityTuner.Same(controls.Preferences,value);
        });
        tunerPanel=new StabilityTunerPanel(tuner);
        ((Border)window.FindName("TuningHost")).Child=tunerPanel.View;
        playbackPanel = new PlaybackPanel(SavePreferences, RetryPlayback, false);
        playbackPanel.NoiseSelection = mode => RefreshNoise(mode);
        ((Button)window.FindName("NoiseRefresh")).Click += async (s,e) => await RefreshNoise(null);
        ((Border)window.FindName("SettingsHost")).Child = playbackPanel.View;
        ((Border)window.FindName("AdvancedSettingsHost")).Child = playbackPanel.SettingsView;
        ((Button)window.FindName("PlaybackTab")).Click += (s,e) => Navigate(false);
        ((Button)window.FindName("SettingsTab")).Click += async (s,e) => { Navigate(true); await desktopSettings.RefreshOutputs(); };
        Navigate(false);
        tray = new Forms.NotifyIcon {
            Text = "serein",
            Icon = System.Drawing.Icon.ExtractAssociatedIcon(System.Reflection.Assembly.GetExecutingAssembly().Location),
            Visible = true
        };
        tray.MouseUp += (s, e) => { if (e.Button == Forms.MouseButtons.Left || e.Button == Forms.MouseButtons.Right) ShowFlyout(); };
        window.Closing += Closing;
        window.Closed += (s, e) => Dispose();
        window.StateChanged += (s, e) => { if (window.WindowState == WindowState.Minimized) window.Hide(); };
        ((Button)window.FindName("Diagnostics")).Click += async (s, e) => await ShowDiagnostics();
        ((Button)window.FindName("Updates")).Click += async (s, e) => await CheckUpdates(true);
        ((Button)window.FindName("ReleasePage")).Click += (s, e) => Open(Releases.AbsoluteUri);
        ((Button)window.FindName("Compatibility")).Click += (s, e) => ShowCompatibility();
        ((Button)window.FindName("MinimizeTray")).Click += (s, e) => window.Hide();
        ((Button)window.FindName("Refresh")).Click += async (s, e) => { nextBattery = nextPoll = DateTime.MinValue; await RefreshStatus(); };
        ((ComboBox)window.FindName("Headphones")).SelectionChanged += async (s, e) => {
            battery = null; nextBattery = nextPoll = DateTime.MinValue; PaintStatus(); await RefreshStatus();
        };
        statusTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        statusTimer.Tick += async (s, e) => await RefreshStatus();
        statusTimer.Start();
        updateTimer = new DispatcherTimer { Interval = TimeSpan.FromDays(1) };
        updateTimer.Tick += async (s, e) => await CheckUpdates(false);
        updateTimer.Start();
        window.Loaded += async (s, e) => {
            if(!isolated && desktopPreferences.Hotkeys && !shortcuts.SetEnabled(true,desktopPreferences.Keys))desktopSettings.OutputStatus("Some shortcuts are unavailable. Choose different keys in Settings.");
            await RefreshStatus(); await CheckUpdates(false);
        };
    }

    async Task RefreshStatus() {
        if (polling || disposed || DateTime.UtcNow < nextPoll) return;
        polling = true;
        try {
            var selected = ((ComboBox)window.FindName("Headphones")).SelectedItem as OpenLdacDeviceSetup.Headset;
            string selectedIdentity = selected == null ? null : selected.Instance;
            string previousIdentity = peerIdentity;
            bool readBattery = DateTime.UtcNow >= nextBattery;
            var result = await Task.Run(() => {
                var playback = PlaybackStatus.Read();
                var bound = OpenLdacDeviceSetup.BoundHeadset();
                string identity = bound != null ? bound.Instance : selectedIdentity;
                bool linked = HeadphoneBattery.Connected(identity);
                bool ready = bound != null && OpenLdacDeviceSetup.HasRenderOutput();
                if (!linked || !ready) { playback.Kbps = null; playback.SampleRate = null; }
                int? level = (readBattery || identity != previousIdentity) && linked ? HeadphoneBattery.Read(identity) : null;
                return Tuple.Create(playback, identity, linked, level, bound, ready);
            });
            if (disposed) return;
            var current = ((ComboBox)window.FindName("Headphones")).SelectedItem as OpenLdacDeviceSetup.Headset;
            if ((current == null ? null : current.Instance) != selectedIdentity) { nextPoll = DateTime.MinValue; return; }
            snapshot = result.Item1;
            nativeReady = result.Item6;
            bool identityChanged = peerIdentity != result.Item2;
            if (identityChanged) { battery = null; nextBattery = DateTime.MinValue; noiseState=null;playbackPanel.UpdateNoise(null,false,null); }
            peerIdentity = result.Item2;
            connected = result.Item3;
            if (readBattery || identityChanged || !connected) { battery = result.Item4; nextBattery = DateTime.UtcNow.AddSeconds(20); }
            if (result.Item5 != null) {
                ((TextBlock)window.FindName("InstalledHeadphones")).Text = result.Item5.Name;
                ((TextBlock)window.FindName("Adapter")).Text = "Adapter: " + result.Item5.Adapter + ". Windows manages this radio.";
            }
            if (!controlBusy && nativeReady) {
                controls = await PlaybackControlClient.Exchange(0, PlaybackControlClient.DeviceKey(peerIdentity), new PlaybackPreferences());
                if (controls.Available && (!retryPending || (controls.Phase == 2 && snapshot.MeasuredAt >= retryRequestedAt))) { controlMessage = null; retryPending = false; }
            }
            else if (!nativeReady) controls = new PlaybackControlReply { Error = "Native playback setup is not ready. Review playback setup below." };
            if (disposed) return;
            PaintStatus();
            await RefreshAutomaticOutput();
            if(identityChanged && connected && result.Item5!=null && result.Item5.Name.IndexOf("WH-1000XM5",StringComparison.OrdinalIgnoreCase)>=0) await RefreshNoise(null);
        } catch (Exception) {
            // A removed adapter or restricted log must not crash the desktop app.
            snapshot = new PlaybackStatus { Error = "Could not read Windows playback status." };
            connected = false; battery = null; PaintStatus();
        } finally {
            polling = false;
            // Leave margin for the timer tick; a full three-second gate on a
            // three-second timer would skip every other tick after the read.
            nextPoll = DateTime.UtcNow.AddSeconds(desktopPreferences.AutoOutput || window.IsVisible || (flyout != null && flyout.IsVisible) ? 2.5 : 11.5);
        }
    }

    async Task<System.Collections.Generic.IList<AudioOutput>> ReadOutputs() {
        if(isolated)return new System.Collections.Generic.List<AudioOutput>();
        var outputs=await Task.Run(()=>WindowsAudioOutputs.List());
        var fallbacks=new System.Collections.Generic.List<AudioOutput>();nativeOutputId=null;
        foreach(var output in outputs){
            if(Regex.IsMatch(output.Name,@" \((?:serein|OpenLDAC) Audio\)$",RegexOptions.CultureInvariant))nativeOutputId=output.Id;
            else fallbacks.Add(output);
        }
        outputsReadAt=DateTime.UtcNow;
        return fallbacks;
    }
    async Task RefreshAutomaticOutput() {
        if(isolated || outputBusy)return;
        if(!desktopPreferences.AutoOutput && !outputSwitching.HasOwnership){outputSwitching.DisabledWithoutOwnership();desktopSettings.OutputStatus(outputSwitching.Status);return;}
        outputBusy=true;
        try {
            if(nativeOutputId==null || DateTime.UtcNow-outputsReadAt>TimeSpan.FromSeconds(30))await ReadOutputs();
            if(disposed)return;
            var options=desktopPreferences.Copy();string target=nativeOutputId;
            bool ready=connected && nativeReady && snapshot.ServiceRunning;
            if(ready && !controls.Available)return;
            ready=ready && controls.Preferences.Enabled && controls.Phase!=3;
            await Task.Run(()=>outputSwitching.Observe(options.AutoOutput,ready,target,options.FallbackOutput));
            if(!disposed)desktopSettings.OutputStatus(outputSwitching.Status);
        }catch(Exception){if(!disposed)desktopSettings.OutputStatus("Could not switch Windows output. Review Windows Sound and try Refresh outputs.");}
        finally{outputBusy=false;}
    }
    async Task<string> SaveDesktopPreferences(DesktopPreferences value) {
        if(isolated)return "Desktop integration is disabled during automated tests.";
        var previous=desktopPreferences.Copy();bool startupChanged=value.StartInTray!=previous.StartInTray;
        try {
#if LOCAL_PREVIEW
            if(startupChanged && value.StartInTray)return "Sign-in startup is available in the packaged app.";
#endif
            if(startupChanged)DesktopStartup.Configure(value.StartInTray);
            if(!shortcuts.SetEnabled(value.Hotkeys,value.Keys)){
                shortcuts.SetEnabled(previous.Hotkeys,previous.Keys);
                if(startupChanged)DesktopStartup.Configure(previous.StartInTray);
                return "One of these shortcuts is already in use. Choose another key.";
            }
            value.Save();desktopPreferences=value.Copy();
            await RefreshAutomaticOutput();return null;
        }catch(Exception){
            shortcuts.SetEnabled(previous.Hotkeys,previous.Keys);
            try{if(startupChanged)DesktopStartup.Configure(previous.StartInTray);}catch(Exception){}
            return "Could not save desktop settings. Check your Windows account permissions and try again.";
        }
    }
    async void OnShortcut(int action) {
        if(disposed || controlBusy || setupBusy())return;
        try {
            if(action==0){ShowFlyout();return;}
            if(action==2){
                if(noiseBusy || String.IsNullOrEmpty(peerIdentity))return;
                string identity=peerIdentity;
                var current=await SonyControl.Read(identity);
                if(disposed || identity!=peerIdentity)return;
                await RefreshNoise((current.Mode+1)%3);return;
            }
            if(!controls.Available)return;
            var value=controls.Preferences.Copy();
            if(action==1)value.Enabled=!value.Enabled;
            else if(action==3 && value.IsLdac)value.Mode=(byte)((value.Mode+1)%4);
            else return;
            await SavePreferences(value);
        }catch(Exception){controlMessage="The shortcut could not complete. Open settings to retry.";PaintStatus();}
    }
    internal void ActivateWindow(){Show();}

    async Task RefreshNoise(int? mode) {
        if(noiseBusy || disposed || setupBusy())return;
        string identity=peerIdentity;
        if(String.IsNullOrEmpty(identity)){((TextBlock)window.FindName("NoiseStatus")).Text="Connect your paired headphones first.";return;}
        noiseBusy=true;((Button)window.FindName("NoiseRefresh")).IsEnabled=false;
        playbackPanel.UpdateNoise(noiseState,true,null);
        try {
            var state=mode.HasValue ? await SonyControl.Set(identity,mode.Value) : await SonyControl.Read(identity);
            if(disposed || identity!=peerIdentity)return;
            noiseState=state;
            playbackPanel.UpdateNoise(state,false,null);
            ((TextBlock)window.FindName("NoiseStatus")).Text="Sony noise controls connected. Change the mode on the Playback page.";
        } catch(Exception) {
            if(!disposed && identity==peerIdentity) {
                playbackPanel.UpdateNoise(noiseState,false,noiseState==null ? null : "Could not confirm the change. Try reconnecting headphone controls.");
                ((TextBlock)window.FindName("NoiseStatus")).Text="Headphone controls are unavailable. Close another Sony control app and try again. Audio playback is unchanged.";
            }
        } finally {
            noiseBusy=false;
            if(!disposed)((Button)window.FindName("NoiseRefresh")).IsEnabled=true;
        }
    }
    void PaintStatus() {
        DateTime now = DateTime.UtcNow;
        tuner.Observe(snapshot,now);tunerPanel.Paint();
        bool streaming = nativeReady && connected && snapshot.Current(now);
        if (controls.Available && (controls.Phase != 2 || !controls.Preferences.Enabled || retryPending)) streaming = false;
        string status = streaming ? "Streaming" : snapshot.Error != null ? "Status unavailable" : connected ? "Connected in Windows" : snapshot.ServiceRunning ? "Waiting for headphones" : snapshot.Service == "Not installed" ? "Ready to set up" : "Playback service stopped";
        if (controls.Available && controls.Preferences.Enabled && !streaming) {
            status = controls.Phase == 3 ? (snapshot.RecoveryMessage == null ? "Reconnecting audio" : "Playback needs attention") : controls.Phase == 1 || retryPending ? "Connecting audio" : connected ? "Ready for audio" : "Waiting for headphones";
        }
        ((TextBlock)window.FindName("ConnectionState")).Text = status;
        ((TextBlock)window.FindName("MeasuredRate")).Text = streaming ? snapshot.Rate(now) : "—";
        ((TextBlock)window.FindName("CurrentCodec")).Text = streaming ? snapshot.Codec : "—";
        ((TextBlock)window.FindName("CurrentFormat")).Text = streaming && snapshot.SampleRate.HasValue ? (snapshot.SampleRate.Value / 1000.0).ToString("0.#") + " kHz" : "—";
        ((TextBlock)window.FindName("TimingStatus")).Text = streaming ? snapshot.Timing(now) : "Waiting for playback";
        string channel = controls.Available && controls.Preferences.Comparison != 0 ? "Mono preview · stereo " + snapshot.Codec + " transport" : "Stereo";
        ((TextBlock)window.FindName("MeasurementNote")).Text = streaming ? channel + " · Codec payload · three-second average" : "No current throughput measurement. Start audio through serein Audio.";
        if (!setupBusy() && snapshot.ServiceRunning && nativeReady) {
            ((TextBlock)window.FindName("State")).Text = streaming ? "Playing through Windows Bluetooth." : "Native playback is ready.";
            ((TextBlock)window.FindName("Detail")).Text = streaming ? "Windows volume and media controls stay available. The app can stay closed." : "Choose the installed headphone output in Windows Sound. Playback reconnects in the background.";
        }
        if (!setupBusy() && controls.Available && controls.Preferences.Enabled && (controls.Phase == 1 || controls.Phase == 3 || retryPending)) {
            ((TextBlock)window.FindName("State")).Text = "Reconnecting playback.";
            ((TextBlock)window.FindName("Detail")).Text = snapshot.RecoveryMessage ?? "The service is reconnecting in the background. Open Diagnostics if playback does not return.";
        }
        if (!setupBusy() && snapshot.ServiceRunning && !nativeReady) {
            ((TextBlock)window.FindName("State")).Text = "Native playback needs recovery.";
            ((TextBlock)window.FindName("Detail")).Text = "The headset profile or serein audio output is missing. Open playback setup to review recovery options.";
        }
        if (streaming && controls.Available && controls.Preferences.Comparison != 0) {
            ((TextBlock)window.FindName("Detail")).Text = "Voice bandwidth comparison is on. Mono simulation over " + snapshot.Codec + "; this is not a hands-free Bluetooth connection.";
        }
        var badge = (Border)window.FindName("BatteryBadge");
        string batteryText = battery.HasValue ? battery.Value + "% reported by Windows" : "Windows has not reported a battery level for these headphones.";
        badge.ToolTip = batteryText;
        System.Windows.Automation.AutomationProperties.SetName(badge, battery.HasValue ? "Headphone battery " + battery.Value + " percent" : "Headphone battery unavailable");
        var fill = (Border)window.FindName("BatteryFill");
        double width = (battery ?? 0) * .44;
        if (Math.Abs(fill.Width - width) > .01) {
            double from = fill.ActualWidth;
            fill.BeginAnimation(FrameworkElement.WidthProperty, null);
            fill.Width = width;
            if (SystemParameters.ClientAreaAnimation && !SystemParameters.HighContrast && window.IsVisible)
                fill.BeginAnimation(FrameworkElement.WidthProperty, new DoubleAnimation(from, width, TimeSpan.FromMilliseconds(180)) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }, FillBehavior = FillBehavior.Stop });
        }
        ((TextBlock)window.FindName("BatteryValue")).Text = battery.HasValue ? battery.Value.ToString() : "—";
        tray.Text = ("serein · " + status).Substring(0, Math.Min(63, ("serein · " + status).Length));
        if (controls.Available && !controls.Preferences.Enabled) {
            ((TextBlock)window.FindName("ConnectionState")).Text = "Playback paused";
            ((TextBlock)window.FindName("State")).Text = "Automatic playback is paused.";
            ((TextBlock)window.FindName("Detail")).Text = "Resume playback below or from the tray. Your settings are saved for these headphones.";
            tray.Text = "serein · Playback paused";
        }
        playbackPanel.UpdateSbcTelemetry(snapshot.Current(DateTime.UtcNow) ? snapshot.SbcAdvertisedMaximum : null,snapshot.Current(DateTime.UtcNow) ? snapshot.SbcBitpool : null);
        playbackPanel.Update(controls, controlBusy, controlMessage ?? snapshot.RecoveryMessage, snapshot.SampleRate);
        var pathStatus = (TextBlock)window.FindName("AudioPathStatus");
        if(snapshot.Current(DateTime.UtcNow) && snapshot.MixRate.HasValue && snapshot.SampleRate.HasValue) {
            string source = (snapshot.MixRate.Value / 1000.0).ToString("0.###") + " kHz · " + snapshot.MixBits + "-bit · " + snapshot.MixChannels + " channels";
            string target = (snapshot.SampleRate.Value / 1000.0).ToString("0.###") + " kHz · " + snapshot.ProcessingBits + "-bit processing";
            pathStatus.Text = "Windows mix: " + source + "\n" + (snapshot.MixRate == snapshot.SampleRate ? "No sample-rate conversion" : "WASAPI sample-rate conversion") + " → " + target + "\n" + snapshot.Codec + " → " + snapshot.Rate(DateTime.UtcNow) + " kbps measured codec payload → headphones";
        } else pathStatus.Text = "Play audio to inspect the active formats. Source formats are shown only when reported by the playback service.";
        PaintFlyout();
    }

    async Task SavePreferences(PlaybackPreferences preferences) {
        if (controlBusy || !controls.Available || disposed) return;
        controlBusy = true; controlMessage = "Saving settings…"; PaintStatus();
        retryPending = false;
        bool latencyChanged = preferences.Latency != controls.Preferences.Latency || preferences.Rate != controls.Preferences.Rate || preferences.Codec != controls.Preferences.Codec;
        try {
            controls = await PlaybackControlClient.Exchange(1, controls.Key, preferences);
            controlMessage = controls.Available ? null : controls.Error;
            if (controls.Available && preferences.Enabled && latencyChanged) { retryPending = true; retryRequestedAt = DateTime.UtcNow; controlMessage = "Reconnecting audio with the new playback format…"; }
        } finally { controlBusy = false; if (!disposed) PaintStatus(); nextPoll = DateTime.MinValue; }
    }
    async Task RetryPlayback() {
        if (controlBusy || !controls.Available || disposed) return;
        controlBusy = true; controlMessage = "Requesting a fresh audio connection…"; PaintStatus();
        try {
            controls = await PlaybackControlClient.Exchange(2, controls.Key, controls.Preferences);
            retryPending = controls.Available; retryRequestedAt = DateTime.UtcNow;
            controlMessage = controls.Available ? "Reconnecting audio. Waiting for fresh playback measurements." : controls.Error;
        } finally { controlBusy = false; if (!disposed) PaintStatus(); nextPoll = DateTime.MinValue; }
    }

    void PaintFlyout() {
        if (flyout == null) return;
        flyoutName.Text = ((TextBlock)window.FindName("InstalledHeadphones")).Text;
        flyoutStatus.Text = ((TextBlock)window.FindName("ConnectionState")).Text;
        flyoutBattery.Text = battery.HasValue ? battery.Value.ToString() : "—";
        flyoutBatteryFill.Width = (battery ?? 0) * .36;
        flyoutBatteryBadge.ToolTip = battery.HasValue ? battery.Value + "% reported by Windows" : "Battery unavailable";
        System.Windows.Automation.AutomationProperties.SetName(flyoutBatteryBadge, battery.HasValue ? "Battery " + battery.Value + " percent" : "Battery unavailable");
        flyoutRate.Text = ((TextBlock)window.FindName("MeasuredRate")).Text + " kbps";
        compactPanel.Update(controls, controlBusy, controlMessage ?? snapshot.RecoveryMessage, snapshot.SampleRate);
    }
    void ShowFlyout() {
        if (disposed || setupBusy()) return;
        if (flyout == null) {
            flyout = new Window { Width = 340, SizeToContent = SizeToContent.Height, MaxHeight = 640,
                WindowStyle = WindowStyle.None, ResizeMode = ResizeMode.NoResize, AllowsTransparency = true,
                Background = Brushes.Transparent, Foreground = Brushes.WhiteSmoke, ShowInTaskbar = false,
                Resources = window.Resources, FontFamily = window.FontFamily, Title = "serein playback" };
            var content = new StackPanel { Margin = new Thickness(18) };
            flyoutStatus = new TextBlock { FontSize = 11, Foreground = Brushes.Silver, VerticalAlignment = VerticalAlignment.Center };
            flyoutName = new TextBlock { FontSize = 20, FontWeight = FontWeights.SemiBold, Margin = new Thickness(0, 8, 0, 0), TextTrimming = TextTrimming.CharacterEllipsis, TextWrapping = TextWrapping.NoWrap };
            flyoutBattery = new TextBlock { FontSize = 11, FontWeight = FontWeights.SemiBold, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
            flyoutBatteryFill = new Border { Background = Brushes.DimGray, CornerRadius = new CornerRadius(4), HorizontalAlignment = HorizontalAlignment.Left, Width = 0 };
            var batteryGrid = new Grid { ClipToBounds = true }; batteryGrid.Children.Add(flyoutBatteryFill); batteryGrid.Children.Add(flyoutBattery);
            var batteryShell = new StackPanel { Orientation = Orientation.Horizontal };
            batteryShell.Children.Add(new Border { Width = 38, Height = 20, BorderBrush = Brushes.Gray, BorderThickness = new Thickness(1), Background = new SolidColorBrush(Color.FromRgb(48, 48, 48)), CornerRadius = new CornerRadius(5), Child = batteryGrid });
            batteryShell.Children.Add(new Border { Width = 2, Height = 8, Background = Brushes.Gray, CornerRadius = new CornerRadius(0, 1, 1, 0), Margin = new Thickness(1, 0, 0, 0), VerticalAlignment = VerticalAlignment.Center });
            flyoutBatteryBadge = new Border { Child = batteryShell, HorizontalAlignment = HorizontalAlignment.Right };
            var header = new DockPanel(); DockPanel.SetDock(flyoutBatteryBadge, Dock.Right); header.Children.Add(flyoutBatteryBadge); header.Children.Add(flyoutStatus);
            flyoutRate = new TextBlock { FontSize = 17, Margin = new Thickness(0, 6, 0, 15) };
            content.Children.Add(header); content.Children.Add(flyoutName); content.Children.Add(flyoutRate);
            compactPanel = new PlaybackPanel(SavePreferences, RetryPlayback, true); content.Children.Add(compactPanel.View);
            flyoutUpdate = new TextBlock { FontSize = 11, Foreground = Brushes.Silver, TextWrapping = TextWrapping.Wrap, LineHeight = 17, Margin = new Thickness(2, 10, 2, 0), Visibility = Visibility.Collapsed };
            content.Children.Add(flyoutUpdate);
            var footer = new Grid { Margin = new Thickness(0, 16, 0, 0) };
            footer.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto }); footer.ColumnDefinitions.Add(new ColumnDefinition()); footer.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            footer.Children.Add(compactPanel.QuickPause);
            var open = new Button { Content = "Settings", Padding = new Thickness(12, 7, 12, 7), Margin = new Thickness(0, 0, 8, 0) };
            open.Click += (s, e) => { flyout.Hide(); Show(); Navigate(true); }; Grid.SetColumn(open, 1); footer.Children.Add(open);
            var more = new Button { Content = "···", ToolTip = "More options", Padding = new Thickness(11, 7, 11, 7), Margin = new Thickness(0) };
            System.Windows.Automation.AutomationProperties.SetName(more, "More options"); Grid.SetColumn(more, 2); footer.Children.Add(more); content.Children.Add(footer);
            flyoutMenu = new ContextMenu { Style = (Style)window.Resources["TrayMenu"], ItemContainerStyle = (Style)window.Resources["TrayMenuItem"], PlacementTarget = more, Placement = System.Windows.Controls.Primitives.PlacementMode.Top };
            Action<string, Func<Task>> action = (label, run) => { var item = new MenuItem { Header = label }; item.Click += async (s, e) => await run(); flyoutMenu.Items.Add(item); };
            action("Reconnect audio", RetryPlayback);
            action("Windows sound", () => { flyout.Hide(); Open("ms-settings:sound"); return Task.FromResult(0); });
            action("Diagnostics", () => { flyout.Hide(); return ShowDiagnostics(); });
            action("Compatibility report", () => { flyout.Hide(); ShowCompatibility(); return Task.FromResult(0); });
            action("Check for updates", () => CheckUpdates(true));
            action("Downloads", () => { flyout.Hide(); Open(Releases.AbsoluteUri); return Task.FromResult(0); });
            action("Exit app", () => { quitting = true; window.Close(); return Task.FromResult(0); });
            more.Click += (s, e) => { flyoutMenu.IsOpen = !flyoutMenu.IsOpen; };
            flyoutMenu.Closed += (s, e) => { if (!disposed && !flyout.IsActive) flyout.Hide(); };
            var scroll = new ScrollViewer { Content = content, VerticalScrollBarVisibility = ScrollBarVisibility.Hidden, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
            flyout.Content = new Border { CornerRadius = new CornerRadius(22), BorderBrush = new SolidColorBrush(Color.FromRgb(74, 74, 74)), BorderThickness = new Thickness(1), Background = new SolidColorBrush(Color.FromRgb(26, 26, 26)), Child = scroll };
            flyout.Deactivated += (s, e) => { if (!disposed && flyout != null && !flyoutMenu.IsOpen) flyout.Hide(); };
            flyout.SizeChanged += (s, e) => PositionFlyout();
            flyout.PreviewKeyDown += (s, e) => { if (e.Key == System.Windows.Input.Key.Escape) { flyout.Hide(); e.Handled = true; } };
        }
        if (flyout.IsVisible) { flyout.Hide(); return; }
        PaintFlyout(); PaintUpdate(); flyout.BeginAnimation(UIElement.OpacityProperty, null); flyout.Opacity = 0; flyout.Show(); flyout.UpdateLayout();
        var cursor = Forms.Control.MousePosition; var area = Forms.Screen.FromPoint(cursor).WorkingArea;
        var source = PresentationSource.FromVisual(flyout); var transform = source.CompositionTarget.TransformFromDevice;
        Point start = transform.Transform(new Point(area.Left, area.Top)), end = transform.Transform(new Point(area.Right, area.Bottom));
        Point anchor = transform.Transform(new Point(cursor.X, cursor.Y));
        flyoutArea = new Rect(start, end); flyoutAnchor = anchor;
        flyout.MaxHeight = Math.Max(100, Math.Min(760, end.Y - start.Y - 16));
        flyout.Width = Math.Max(100, Math.Min(340, end.X - start.X - 16));
        flyout.UpdateLayout();
        PositionFlyout();
        flyout.Opacity = 1;
        if (SystemParameters.ClientAreaAnimation && !SystemParameters.HighContrast)
            flyout.BeginAnimation(UIElement.OpacityProperty, new DoubleAnimation(0, 1, TimeSpan.FromMilliseconds(140)) { FillBehavior = FillBehavior.Stop });
        flyout.Activate(); nextPoll = DateTime.MinValue; var refresh = RefreshStatus();
    }

    void PositionFlyout() {
        if (flyout == null || flyoutArea.IsEmpty || flyoutArea.Width == 0) return;
        flyout.Left = Math.Max(flyoutArea.Left + 8, Math.Min(flyoutArea.Right - flyout.ActualWidth - 8, flyoutAnchor.X - flyout.ActualWidth + 24));
        flyout.Top = Math.Max(flyoutArea.Top + 8, Math.Min(flyoutArea.Bottom - flyout.ActualHeight - 8, flyoutAnchor.Y - flyout.ActualHeight - 12));
    }

    void Navigate(bool settings) {
        var playback = (FrameworkElement)window.FindName("PlaybackPage");
        var preferences = (FrameworkElement)window.FindName("SettingsPage");
        var page = settings ? preferences : playback;
        bool changed = page.Visibility != Visibility.Visible;
        playback.Visibility = settings ? Visibility.Collapsed : Visibility.Visible;
        preferences.Visibility = settings ? Visibility.Visible : Visibility.Collapsed;
        ((Button)window.FindName("PlaybackTab")).Background = new SolidColorBrush(Color.FromRgb(settings ? (byte)29 : (byte)61,settings ? (byte)29 : (byte)61,settings ? (byte)29 : (byte)61));
        ((Button)window.FindName("SettingsTab")).Background = new SolidColorBrush(Color.FromRgb(settings ? (byte)61 : (byte)29,settings ? (byte)61 : (byte)29,settings ? (byte)61 : (byte)29));
        if (!changed) return;
        page.BeginAnimation(UIElement.OpacityProperty, null); page.Opacity = 1;
        var motion = new TranslateTransform(); page.RenderTransform = motion;
        if (SystemParameters.ClientAreaAnimation && !SystemParameters.HighContrast && System.Windows.Input.InputManager.Current.MostRecentInputDevice is System.Windows.Input.MouseDevice) {
            page.BeginAnimation(UIElement.OpacityProperty, new DoubleAnimation(.65,1,TimeSpan.FromMilliseconds(160)) {FillBehavior=FillBehavior.Stop});
            motion.BeginAnimation(TranslateTransform.YProperty,new DoubleAnimation(6,0,TimeSpan.FromMilliseconds(180)) {EasingFunction=new CubicEase {EasingMode=EasingMode.EaseOut}, FillBehavior=FillBehavior.Stop});
        }
    }

    void ShowCompatibility() {
        if (disposed || setupBusy()) return;
        Show();
        OpenLdacDeviceSetup.Headset headset = null;
        try { headset = OpenLdacDeviceSetup.BoundHeadset(); } catch (Exception) { }
        CompatibilityReport.Show(window, headset, battery, snapshot, controls);
    }

    void Closing(object sender, System.ComponentModel.CancelEventArgs args) {
        if (quitting || !installed() || args.Cancel) return;
        args.Cancel = true;
        window.Hide();
    }

    void Show() {
        window.Opacity=1;window.ShowInTaskbar=true;window.ShowActivated=true;
        window.Show();
        window.WindowState = WindowState.Normal;
        window.Activate();
        nextPoll = DateTime.MinValue;
        var refresh = RefreshStatus();
    }

    static void Open(string destination) {
        Process.Start(new ProcessStartInfo(destination) { UseShellExecute = true });
    }

    async Task CheckUpdates(bool interactive) {
        if (checking || disposed) return;
        checking = true;
        if (interactive) { updateMessage = "Checking for updates…"; showDownloads = false; PaintUpdate(); }
        try {
            var release = await LatestRelease();
            if (disposed) return;
            if (ReleaseUpdates.IsNewer(release, ReleaseVersion.Value)) {
                updateMessage = release + " is available."; showDownloads = true;
                if (!interactive) {
                    tray.BalloonTipTitle = "serein update available";
                    tray.BalloonTipText = release + " is available. Open More options in the tray panel to check updates.";
                    tray.ShowBalloonTip(7000);
                }
            } else if (interactive) { updateMessage = "You have the latest published build."; showDownloads = false; }
        } catch (Exception error) {
            if (interactive) { updateMessage = error is TaskCanceledException ? "The update check timed out. Try again or open downloads." : "Couldn’t reach GitHub. Try again or open downloads."; showDownloads = true; }
        } finally { checking = false; if (!disposed) PaintUpdate(); }
    }

    void PaintUpdate() {
        var label = (TextBlock)window.FindName("UpdateStatus");
        label.Text = updateMessage ?? ""; label.Visibility = updateMessage == null ? Visibility.Collapsed : Visibility.Visible;
        ((Button)window.FindName("ReleasePage")).Visibility = showDownloads ? Visibility.Visible : Visibility.Collapsed;
        ((Button)window.FindName("Updates")).IsEnabled = !checking;
        if (flyoutUpdate != null) { flyoutUpdate.Text = updateMessage ?? ""; flyoutUpdate.Visibility = label.Visibility; }
    }

    static async Task<string> LatestRelease() {
        ReleaseUpdates.ConfigureTransport();
        using (var handler = new HttpClientHandler { AllowAutoRedirect = false })
        using (var client = new HttpClient(handler) { Timeout = TimeSpan.FromSeconds(12), MaxResponseContentBufferSize = 256 * 1024 }) {
            client.DefaultRequestHeaders.UserAgent.ParseAdd("serein/" + ReleaseVersion.Value);
            client.DefaultRequestHeaders.Accept.ParseAdd("application/vnd.github+json");
            string text = await client.GetStringAsync("https://api.github.com/repos/jvnee/serein/releases/latest");
            var json = new JavaScriptSerializer { MaxJsonLength = 256 * 1024 };
            var release = json.Deserialize<System.Collections.Generic.Dictionary<string, object>>(text);
            object tag;
            if (release == null || !release.TryGetValue("tag_name", out tag) || !(tag is string) || !ReleaseUpdates.Valid((string)tag)) throw new InvalidDataException("Unexpected release metadata.");
            return (string)tag;
        }
    }

    bool diagnosticsOpen;
    async Task ShowDiagnostics() {
        if (diagnosticsOpen || disposed) return;
        diagnosticsOpen = true;
        DispatcherTimer live = null;
        try {
            Show();
            await RefreshStatus();
            if (disposed) return;
            var dialog = new Window {
                Title = "serein diagnostics", Owner = window, Width = 740, Height = 680,
                Resources = window.Resources, FontFamily = window.FontFamily,
                MinWidth = 600, MinHeight = 520, Background = new SolidColorBrush(Color.FromRgb(21, 21, 21)),
                Foreground = Brushes.WhiteSmoke, WindowStartupLocation = WindowStartupLocation.CenterOwner
            };
            dialog.SourceInitialized += (s, e) => BrandMotion.StyleCaption(dialog);
            var root = new DockPanel { Margin = new Thickness(28) };
            var actions = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 20, 0, 0) };
            var copy = new Button { Content = "Copy report" };
            var refresh = new Button { Content = "Refresh events" };
            actions.Children.Add(copy); actions.Children.Add(refresh);
            DockPanel.SetDock(actions, Dock.Bottom); root.Children.Add(actions);
            var content = new StackPanel();
            content.Children.Add(new TextBlock { Text = "Playback diagnostics", FontSize = 24, FontWeight = FontWeights.SemiBold });
            content.Children.Add(new TextBlock { Text = "Read locally. Nothing is uploaded.", Foreground = Brushes.Silver, Margin = new Thickness(0, 7, 0, 22) });
            var overview = new Grid();
            overview.ColumnDefinitions.Add(new ColumnDefinition()); overview.ColumnDefinitions.Add(new ColumnDefinition());
            for (int i = 0; i < 3; i++) overview.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            var fields = new TextBlock[6];
            string[] labels = { "Measured codec payload", "Playback service", "Buffer interruptions", "Headphone battery", "Peak sender lateness", "Peak send duration" };
            for (int i = 0; i < fields.Length; i++) {
                var cell = new StackPanel { Margin = new Thickness(0, 0, 18, 22) };
                cell.Children.Add(new TextBlock { Text = labels[i], Foreground = Brushes.Silver, FontSize = 12 });
                fields[i] = new TextBlock { FontSize = 18, Margin = new Thickness(0, 6, 0, 0) };
                cell.Children.Add(fields[i]); Grid.SetRow(cell, i / 2); Grid.SetColumn(cell, i % 2); overview.Children.Add(cell);
            }
            content.Children.Add(new Border { Background = new SolidColorBrush(Color.FromRgb(32, 32, 32)), BorderBrush = new SolidColorBrush(Color.FromRgb(52, 52, 52)), BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(20), Padding = new Thickness(22, 22, 4, 0), Child = overview });
            content.Children.Add(new TextBlock { Text = "Three-second playback windows. These describe delivery timing, not Bluetooth signal strength. Radio signal and AFH remain managed by Windows.", Foreground = Brushes.Silver, FontSize = 12, TextWrapping = TextWrapping.Wrap, LineHeight = 20, Margin = new Thickness(2, 16, 2, 14) });
            var events = new TextBox { IsReadOnly = true, TextWrapping = TextWrapping.Wrap, AcceptsReturn = true,
                VerticalScrollBarVisibility = ScrollBarVisibility.Hidden, Background = Brushes.Transparent,
                Foreground = Brushes.WhiteSmoke, BorderThickness = new Thickness(0), FontFamily = new FontFamily("Consolas"), FontSize = 12, MaxHeight = 240 };
            var disclosure = new Expander { Header = "Recent events", Content = events };
            content.Children.Add(disclosure);
            root.Children.Add(new ScrollViewer { Content = content, VerticalScrollBarVisibility = ScrollBarVisibility.Hidden, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled });
            dialog.Content = root;
            string report = "";
            Action paint = () => {
                DateTime now = DateTime.UtcNow; bool current = connected && snapshot.Current(now) && (!controls.Available || (controls.Phase == 2 && controls.Preferences.Enabled && !retryPending));
                fields[0].Text = current ? snapshot.Rate(now) + " kbps" : "Unavailable";
                fields[1].Text = snapshot.Service;
                fields[2].Text = current ? snapshot.Underruns + " underruns · " + snapshot.ClockResets + " resets" : "Unavailable";
                fields[3].Text = battery.HasValue ? battery.Value + "% · Windows report" : "Unavailable";
                fields[4].Text = current && snapshot.LatenessMs.HasValue ? snapshot.LatenessMs.Value.ToString("0.0") + " ms" : "Unavailable";
                fields[5].Text = current && snapshot.SendMs.HasValue ? snapshot.SendMs.Value.ToString("0.0") + " ms" : "Unavailable";
            };
            Func<Task> readReport = async () => {
                refresh.IsEnabled = false;
                try {
                    int? level = battery; bool linked = connected;
                    report = await Task.Run(() => NativeDiagnostics.Read(level, linked));
                    if (!disposed && dialog.IsVisible) events.Text = report;
                } finally { refresh.IsEnabled = true; }
            };
            refresh.Click += async (s, e) => await readReport();
            copy.Click += async (s, e) => {
                copy.IsEnabled = false;
                try {
                    await readReport();
                    Clipboard.SetText(report);
                    copy.Content = "Copied";
                } catch (System.Runtime.InteropServices.ExternalException) { copy.Content = "Clipboard busy; try again"; }
                finally { copy.IsEnabled = true; }
            };
            live = new DispatcherTimer { Interval = TimeSpan.FromSeconds(3) };
            live.Tick += (s, e) => paint();
            dialog.Loaded += async (s, e) => { paint(); live.Start(); await readReport(); };
            dialog.ShowDialog();
        } finally { if (live != null) live.Stop(); diagnosticsOpen = false; }
    }
    public void Dispose() {
        if (disposed) return;
        disposed = true;
        window.Closing -= Closing;
        updateTimer.Stop();
        statusTimer.Stop();
        shortcuts.Dispose();
        if (flyoutMenu != null) flyoutMenu.IsOpen = false;
        if (flyout != null) { flyout.Close(); flyout = null; }
        tray.Visible = false;
        var icon = tray.Icon;
        tray.Dispose();
        if (icon != null) icon.Dispose();
    }
}

internal static class ReleaseUpdates {
    internal static void ConfigureTransport() {
        // This Framework HttpClient compatibility path rejects SystemDefault.
        System.Net.ServicePointManager.SecurityProtocol = System.Net.SecurityProtocolType.Tls12;
    }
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
        text = Regex.Replace(text, @"(?i)[A-Z]:[\\/]Users[\\/][^\\/\r\n""<>]+", "[user folder]");
        return text;
    }

    internal static string Read(int? battery = null, bool? connected = null) {
        var report = new StringBuilder("serein " + ReleaseVersion.Value + "\r\nNative Windows Bluetooth path\r\n\r\n");
        try { using (var service = new ServiceController("OpenLDACNativeLab")) report.AppendLine("Playback service: " + service.Status); }
        catch (InvalidOperationException) { report.AppendLine("Playback service: not installed"); }
        report.AppendLine("Codec preset: LDAC 990 kbps (configuration, not measured throughput)");
        var snapshot = PlaybackStatus.Read();
        DateTime now = DateTime.UtcNow;
        report.AppendLine("Measured codec payload: " + (connected != false && snapshot.Current(now) ? snapshot.Rate(now) + " kbps (three-second average)" : "unavailable"));
        report.AppendLine("Headphone battery: " + (battery.HasValue ? battery.Value + "% (Windows report; device update frequency varies)" : "unavailable"));
        report.AppendLine("Pairing, link radio metrics and AFH: managed by Windows Bluetooth");
        report.AppendLine("HCI capture: not exposed by this native profile; this is a profile-level log");
        report.AppendLine("Headset playback gestures: routed through Windows AVRCP; player support varies");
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
                if (found == 0) report.AppendLine("No recent serein events found.");
            }
        } catch (Exception error) { report.AppendLine("Could not read events: " + Redact(error.Message)); }
        report.AppendLine("\r\nReview the report before sharing it. No report is uploaded automatically.");
        return report.ToString();
    }
}
