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
        if (args.Length == 1 && args[0] == "--live-update") {
            Console.WriteLine("TLS default: " + System.Net.ServicePointManager.SecurityProtocol);
            try {
                var request = (System.Threading.Tasks.Task<string>)typeof(DesktopCompanion).GetMethod("LatestRelease", BindingFlags.Static | BindingFlags.NonPublic).Invoke(null, null);
                Console.WriteLine("Release: " + request.GetAwaiter().GetResult()); return 0;
            } catch (Exception error) {
                for (var cause = error; cause != null; cause = cause.InnerException) Console.WriteLine(cause.GetType().Name + ": " + cause.Message);
                return 1;
            }
        }
        DesktopOptionChecks.Run();
        StabilityTunerChecks.Run();
        Assert(ReleaseUpdates.IsNewer("v0.1.0-preview.10", "0.1.0-preview.4"));
        Assert(ReleaseUpdates.IsNewer("v0.1.0", "0.1.0-preview.4"));
        Assert(!ReleaseUpdates.IsNewer("v0.1.0-preview.4", "0.1.0"));
        Assert(!ReleaseUpdates.IsNewer("v0.1.0-preview.4", "0.1.0-preview.4"));
        Assert(!ReleaseUpdates.IsNewer("v0.0.9", "0.1.0-preview.4"));
        Assert(!ReleaseUpdates.IsNewer("https://untrusted.invalid/update.exe", "0.1.0"));
        Assert(!ReleaseUpdates.Valid("v1.2.3\n"));
        System.Net.ServicePointManager.SecurityProtocol = System.Net.SecurityProtocolType.Tls;
        ReleaseUpdates.ConfigureTransport();
        Assert(System.Net.ServicePointManager.SecurityProtocol == System.Net.SecurityProtocolType.Tls12);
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
        CheckPlaybackControls();
        Assert(BitConverter.ToString(SonyControl.Frame(0x0c,0,new byte[]{0,0}))=="3E-0C-00-00-00-00-02-00-00-0E-3C");
        var noise=SonyControl.Parse(new byte[] {0x67,0x17,1,1,0,0,20});
        Assert(noise!=null && noise.Mode==1 && noise.Level==20);
        var ambient=SonyControl.SetParameter(noise,2);
        Assert(ambient[0]==0x68 && ambient[3]==1 && ambient[4]==1 && ambient[6]==20);
        Assert(SonyControl.Parse(new byte[]{0x67,0x17,1,1,1,0,255})==null);
        Assert(SonyControl.Unframe(new byte[]{0x0c,0,0,0,0,1,0,0})==null);
        CheckPreferencePanel();
        CheckCompatibilityReport();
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
    static void CheckPreferencePanel() {
        PlaybackPreferences saved = null; int saves = 0;
        var panel = new PlaybackPanel(value => { saved = value; saves++; return System.Threading.Tasks.Task.FromResult(0); }, () => System.Threading.Tasks.Task.FromResult(0), false);
        var reply = new PlaybackControlReply { Available = true, Key = 17, EffectiveQuality = 1, Phase = 2 };
        panel.Update(reply, false, null);
        Assert(saves == 0);
        var flags = BindingFlags.Instance | BindingFlags.NonPublic;
        var quality = (RadioButton[])typeof(PlaybackPanel).GetField("quality", flags).GetValue(panel);
        var latency = (RadioButton[])typeof(PlaybackPanel).GetField("latency", flags).GetValue(panel);
        quality[1].IsChecked = true;
        Assert(saves == 1 && saved.Mode == 1 && saved.Enabled);
        panel.Update(reply, true, null);
        Assert(quality[1].IsChecked == true && !quality[1].IsEnabled);
        reply.Preferences = saved.Copy(); panel.Update(reply, false, null);
        var rates = (TextBlock[])typeof(PlaybackPanel).GetField("qualityRates", flags).GetValue(panel);
        panel.Update(reply, false, null, 48000); Assert(rates[1].Text == "990" && rates[2].Text == "660");
        panel.Update(reply, false, null, 44100); Assert(rates[1].Text == "909" && rates[2].Text == "606");
        panel.Update(reply, false, null); Assert(rates[1].Text == "909/990");
        latency[2].IsChecked = true;
        Assert(saves == 2 && saved.Mode == 1 && saved.Latency == 2);
        reply.Preferences = saved.Copy(); panel.Update(reply, false, null);
        var pause = (Button)typeof(PlaybackPanel).GetField("pause", flags).GetValue(panel);
        pause.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert(saves == 3 && !saved.Enabled);
        reply.Preferences = saved.Copy(); panel.Update(reply, false, null);
        Assert((string)pause.Content == "Resume playback");
        var formatRate = (ComboBox)typeof(PlaybackPanel).GetField("rateChoice", flags).GetValue(panel);
        var formatDepth = (ComboBox)typeof(PlaybackPanel).GetField("depth", flags).GetValue(panel);
        var comparison = (ComboBox)typeof(PlaybackPanel).GetField("comparison", flags).GetValue(panel);
        formatRate.SelectedIndex = 4; Assert(saved.Rate == 4 && saved.Mode == 1 && !saved.Enabled);
        reply.Preferences = saved.Copy(); panel.Update(reply, false, null);
        formatDepth.SelectedIndex = 3; Assert(saved.Depth == 3 && saved.Rate == 4);
        reply.Preferences = saved.Copy(); panel.Update(reply, false, null);
        comparison.SelectedIndex = 1; Assert(saved.Comparison == 1 && saved.Depth == 3);
        Assert(!((Button)typeof(PlaybackPanel).GetField("reconnect", flags).GetValue(panel)).IsEnabled);
        reply.Preferences = new PlaybackPreferences { Codec=1, Enabled=true };
        panel.Update(reply,false,null,48000);
        Assert(!formatRate.IsEnabled && formatRate.SelectedIndex==2);
        var pool=(Slider)typeof(PlaybackPanel).GetField("bitpool",flags).GetValue(panel);
        var number=(TextBox)typeof(PlaybackPanel).GetField("bitpoolNumber",flags).GetValue(panel);
        pool.Value=51;
        number.Measure(new Size(76,40));number.Arrange(new Rect(0,0,76,40));number.UpdateLayout();
        var lineBounds=number.GetRectFromCharacterIndex(0);
        Assert(!lineBounds.IsEmpty && lineBounds.Top>=0 && lineBounds.Bottom<=number.ActualHeight);
        ((System.Threading.Tasks.Task)typeof(PlaybackPanel).GetMethod("SaveBitpool",flags).Invoke(panel,null)).GetAwaiter().GetResult();
        Assert(saved.Bitpool==51 && saved.Codec==1);
        int before=saves;number.Text="999";
        ((System.Threading.Tasks.Task)typeof(PlaybackPanel).GetMethod("SaveBitpool",flags).Invoke(panel,null)).GetAwaiter().GetResult();
        Assert(saves==before);
        reply.Preferences=new PlaybackPreferences {Codec=3,Enabled=true};panel.Update(reply,false,null,48000);
        Assert(!quality[1].IsEnabled && !formatDepth.IsEnabled && formatDepth.SelectedIndex==1);
        var codecPicker=(ComboBox)typeof(PlaybackPanel).GetField("codec",flags).GetValue(panel);
        Assert(!((ComboBoxItem)codecPicker.Items[4]).IsEnabled);
        reply.MaximumCodec=5;reply.Preferences=new PlaybackPreferences{Codec=5,Enabled=true};panel.Update(reply,false,null,48000);
        Assert(((ComboBoxItem)codecPicker.Items[5]).IsEnabled && !formatDepth.IsEnabled && formatDepth.SelectedIndex==2);
        reply.Preferences=new PlaybackPreferences {Codec=0,Enabled=true,Rate=4,Depth=2};panel.Update(reply,false,null,96000);
        Assert(quality[1].IsEnabled && formatRate.IsEnabled && formatRate.SelectedIndex==4 && formatDepth.SelectedIndex==2);
        reply.MaximumCodec=6;reply.Preferences=new PlaybackPreferences {Codec=6,Enabled=true,Rate=4,Depth=3};panel.Update(reply,false,null,96000);
        Assert(codecPicker.SelectedIndex==0 && codecPicker.Items.Count==7);
        Assert(!((ComboBoxItem)codecPicker.Items[6]).IsEnabled);
        Assert(quality[1].IsEnabled && formatRate.IsEnabled && formatRate.SelectedIndex==4 && formatDepth.SelectedIndex==3);
        var encoderPicker=(ComboBox)typeof(PlaybackPanel).GetField("ldacEncoder",flags).GetValue(panel);
        Assert(encoderPicker.IsEnabled && encoderPicker.SelectedIndex==1);
        encoderPicker.SelectedIndex=0;Assert(saved.Codec==0 && saved.Rate==4 && saved.Depth==3);
        reply.MaximumCodec=5;reply.Preferences=new PlaybackPreferences {Codec=0,Enabled=true};panel.Update(reply,false,null);
        Assert(!encoderPicker.IsEnabled);
        reply.MaximumCodec=7;reply.Preferences=new PlaybackPreferences{Codec=7,Enabled=true};panel.Update(reply,false,null,48000);
        Assert(codecPicker.SelectedIndex==6 && ((ComboBoxItem)codecPicker.Items[6]).IsEnabled && !encoderPicker.IsEnabled && !quality[1].IsEnabled);
        Console.WriteLine("Preference controls preserve pending selection, avoid saves on refresh and retain device settings across actions.");
    }
    static void CheckCompatibilityReport() {
        var facts = new CompatibilityFacts { HeadphoneModel = "WH-1000XM5", AdapterId = "33FA:0010", WindowsBuild = "26100.1234", ListeningResult = "Steady", Battery = 90 };
        string report = CompatibilityReport.Build(facts, new PlaybackStatus(), new PlaybackControlReply());
        Assert(report.Contains("WH-1000XM5") && report.Contains("33FA:0010") && report.Contains("Steady"));
        facts.HeadphoneModel = "C:" + @"\Users\Someone\private.txt";
        facts.AdapterId = "01:23:45:67:89:AB";
        facts.WindowsBuild = "machine-identity";
        facts.ListeningResult = "arbitrary private text";
        report = CompatibilityReport.Build(facts, new PlaybackStatus(), new PlaybackControlReply());
        Assert(!report.Contains("Someone") && !report.Contains(facts.AdapterId) && !report.Contains("machine-identity") && !report.Contains("arbitrary private text"));
        Assert(!report.Contains("Profile key") && !report.Contains("Recent events"));
        foreach (string address in new[] { "0123456789AB", "device 01-23-45-67-89-AB", "01:23:45:67:89:AB" }) {
            facts.HeadphoneModel = address;
            Assert(!CompatibilityReport.Build(facts, new PlaybackStatus(), new PlaybackControlReply()).Contains(address));
        }
        Assert(CompatibilityReport.SuggestedModel("A person's custom headphones") == "");
        Assert(CompatibilityReport.SuggestedModel("WH-1000XM5") == "WH-1000XM5");
        Console.WriteLine("Compatibility reports include only allowlisted fields and omit personal identifiers and raw logs.");
    }
    static void CheckPlaybackControls() {
        var settings = new PlaybackPreferences { Mode = 2, Latency = 1, Enabled = true };
        byte[] request = PlaybackControlClient.Encode(1, 17, settings);
        Assert(request.Length == 24 && request[4] == 7 && request[6] == 2 && request[7] == 1 && request[8] == 1);
        Assert(BitConverter.ToUInt64(request, 16) == 17);
        settings.Depth = 2; settings.Rate = 4; settings.Comparison = 1;
        request = PlaybackControlClient.Encode(1, 17, settings);
        Assert(request[9] == 2 && request[10] == 4 && request[11] == 1 && request[12] == 0);
        byte[] reply = new byte[32]; System.Text.Encoding.ASCII.GetBytes("OLDR").CopyTo(reply, 0);
        reply[4] = 4; reply[6] = 2; reply[7] = 1; reply[8] = 1; reply[9] = 2; reply[10] = 2; BitConverter.GetBytes(17UL).CopyTo(reply, 16);
        var parsed = PlaybackControlClient.Decode(reply, 17);
        Assert(parsed.Available && parsed.Preferences.Mode == 2 && parsed.EffectiveQuality == 2);
        Assert(parsed.MaximumCodec == 3);
        reply[5]=1; Assert(PlaybackControlClient.NeedsLegacyProtocol(request,reply));
        request[4]=4;Assert(!PlaybackControlClient.NeedsLegacyProtocol(request,reply));request[4]=5;
        reply[0]=0;Assert(!PlaybackControlClient.NeedsLegacyProtocol(request,reply));reply[0]=(byte)'O';reply[5]=0;
        reply[15]=5; Assert(!PlaybackControlClient.Decode(reply,17).Available);
        reply[4]=5; parsed=PlaybackControlClient.Decode(reply,17);
        Assert(parsed.Available && parsed.MaximumCodec==5 && parsed.Preferences.Codec==5);
        reply[4]=6;reply[15]=6;parsed=PlaybackControlClient.Decode(reply,17);
        Assert(parsed.Available && parsed.MaximumCodec==6 && parsed.Preferences.IsLdac);
        reply[4]=5;Assert(!PlaybackControlClient.Decode(reply,17).Available);
        reply[4]=6;reply[15]=7;Assert(!PlaybackControlClient.Decode(reply,17).Available);
        reply[4]=7;parsed=PlaybackControlClient.Decode(reply,17);Assert(parsed.Available && parsed.MaximumCodec==7 && parsed.Preferences.Codec==7 && !parsed.Preferences.IsLdac);
        reply[4]=5;reply[15]=6;Assert(!PlaybackControlClient.Decode(reply,17).Available);reply[15]=0;
        Assert(!PlaybackControlClient.Decode(reply, 18).Available);
        reply[15] = 255; Assert(!PlaybackControlClient.Decode(reply, 17).Available); reply[15] = 0;
        reply[7] = 255; Assert(!PlaybackControlClient.Decode(reply, 17).Available);
        Assert(PlaybackControlClient.DeviceKey("0123456789AB") == PlaybackControlClient.DeviceKey("bthenum\\dev_0123456789ab\\test"));
        Console.WriteLine("Playback protocol and device-scoped reply validation passed.");
    }
    static void CheckView(string path) {
        Window window;
        using (var stream = File.OpenRead(path)) window = (Window)XamlReader.Load(stream);
        var companion = new DesktopCompanion(window, () => true, null, true);
        var flags = BindingFlags.Instance | BindingFlags.NonPublic;
        var type = typeof(DesktopCompanion);
        Assert(((System.Windows.Forms.NotifyIcon)type.GetField("tray", flags).GetValue(companion)).ContextMenuStrip == null);
        var sample = PlaybackStatus.Parse("Native LDAC: 990.2 kbps codec payload over 3.0 s, 563 packets, 0 underruns, 0 buffer clock resets, 1.7 ms peak lateness, 1.2 ms peak send. Format: 48000 Hz stereo.", DateTime.UtcNow);
        sample.ServiceRunning = true;
        type.GetField("snapshot", flags).SetValue(companion, sample);
        type.GetField("connected", flags).SetValue(companion, true);
        type.GetField("nativeReady", flags).SetValue(companion, true);
        type.GetField("battery", flags).SetValue(companion, (int?)90);
        var paint = type.GetMethod("PaintStatus", flags);
        var navigate = type.GetMethod("Navigate", flags);
        navigate.Invoke(companion, new object[] { true });
        Assert(((FrameworkElement)window.FindName("SettingsPage")).Visibility == Visibility.Visible);
        Assert(((FrameworkElement)window.FindName("PlaybackPage")).Visibility == Visibility.Collapsed);
        Assert(((Border)window.FindName("AdvancedSettingsHost")).Child != null);
        navigate.Invoke(companion, new object[] { false });
        paint.Invoke(companion, null);
        Assert(((TextBlock)window.FindName("BatteryValue")).Text == "90");
        Assert(((TextBlock)window.FindName("ConnectionState")).Text == "Streaming");
        Assert(((TextBlock)window.FindName("CurrentFormat")).Text.Contains("48"));
        Assert(!((TextBlock)window.FindName("CurrentFormat")).Text.Contains("stereo"));
        Assert(System.Windows.Automation.AutomationProperties.GetName((Border)window.FindName("BatteryBadge")).Contains("90 percent"));
        sample.MeasuredAt = DateTime.UtcNow.AddMinutes(-1);
        paint.Invoke(companion, null);
        Assert(((TextBlock)window.FindName("MeasuredRate")).Text == "—");
        sample.MeasuredAt = DateTime.UtcNow;
        type.GetField("nativeReady", flags).SetValue(companion, false);
        paint.Invoke(companion, null);
        Assert(((TextBlock)window.FindName("MeasuredRate")).Text == "—");
        Assert(((TextBlock)window.FindName("State")).Text.Contains("needs recovery"));
        type.GetField("connected", flags).SetValue(companion, false);
        type.GetField("battery", flags).SetValue(companion, null);
        paint.Invoke(companion, null);
        Assert(((TextBlock)window.FindName("CurrentCodec")).Text == "—");
        Assert(((TextBlock)window.FindName("BatteryValue")).Text == "—");
        // Exercise the actual shared flyout with an explicit test snapshot.
        type.GetField("polling", flags).SetValue(companion, true);
        type.GetField("controls", flags).SetValue(companion, new PlaybackControlReply {
            Available = true, Key = 17, Phase = 2, EffectiveQuality = 2,
            Preferences = new PlaybackPreferences { Mode = 0, Latency = 0 }
        });
        type.GetMethod("ShowFlyout", flags).Invoke(companion, null);
        var flyout = (Window)type.GetField("flyout", flags).GetValue(companion);
        Assert(flyout.IsVisible && flyout.ActualWidth <= 390 && flyout.ActualHeight <= flyout.MaxHeight);
        Assert(!flyout.ShowInTaskbar);
        var compact = (PlaybackPanel)type.GetField("compactPanel", flags).GetValue(companion);
        Assert(((Button)typeof(PlaybackPanel).GetField("pause", flags).GetValue(compact)).IsEnabled);
        Assert(flyout.ActualWidth <= 340 && flyout.ActualHeight < 370);
        var menu = (ContextMenu)type.GetField("flyoutMenu", flags).GetValue(companion);
        menu.IsOpen = true; flyout.UpdateLayout();
        Assert(menu.IsOpen && menu.Items.Count == 7 && menu.Template != null);
        menu.IsOpen = false;
        flyout.Dispatcher.Invoke(DispatcherPriority.Render, new Action(() => {}));
        var area = (Rect)type.GetField("flyoutArea", flags).GetValue(companion);
        Assert(flyout.Top + flyout.ActualHeight <= area.Bottom && flyout.Left + flyout.ActualWidth <= area.Right);
        type.GetMethod("ShowFlyout", flags).Invoke(companion, null);
        Assert(!flyout.IsVisible);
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
        var aac=PlaybackStatus.Parse(line.Replace("Native LDAC:","Native AAC:")+" Windows mix: 44100 Hz 16-bit 2 channels. Processing: 16-bit.",now);
        Assert(aac.Codec=="AAC" && aac.MixRate==44100 && aac.MixBits==16 && aac.ProcessingBits==16);
        Assert(PlaybackStatus.Parse(line.Replace("Native LDAC:","Native SBC XQ:"),now).Codec=="SBC XQ");
        Assert(PlaybackStatus.Parse(line.Replace("Native LDAC:","Native aptX HD:"),now).Codec=="aptX HD");
        Assert(PlaybackStatus.Parse(line.Replace("Native LDAC:","Native aptX:"),now).Codec=="aptX");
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
        Assert(PlaybackStatus.RecoveryHint("connect exactly one headset with the native profile") != null);
        Assert(PlaybackStatus.RecoveryHint("an arbitrary private error") == null);
        Assert(PlaybackStatus.RecoveryHint("Open native Signalling channel: The device does not recognize the command. (os error 22)") != null);
        Console.WriteLine("Battery identity isolation, hands-free siblings, invalid values, stale measurements and service state passed.");
    }
    static void Assert(bool condition) { if (!condition) throw new Exception("Desktop companion regression"); }
}
