using System;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Markup;

// The window and tray use the same preference model and action handlers.
internal sealed class PlaybackPanel {
    internal readonly StackPanel View = new StackPanel();
    readonly RadioButton[] quality = new RadioButton[4], latency = new RadioButton[3];
    readonly ComboBox depth, rateChoice, comparison;
    readonly TextBlock[] qualityRates = new TextBlock[4];
    readonly TextBlock note;
    readonly Button pause, reconnect;
    internal Button QuickPause { get { return pause; } }
    readonly Func<PlaybackPreferences, Task> save;
    readonly Func<Task> retry;
    readonly bool compact;
    PlaybackPreferences preferences = new PlaybackPreferences();
    bool painting;
    static readonly Style Choice = (Style)XamlReader.Parse(@"
      <Style xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' TargetType='RadioButton'>
        <Style.Resources><Style x:Key='focus' TargetType='Control'><Setter Property='Template'><Setter.Value><ControlTemplate><Border CornerRadius='9' BorderBrush='#9C9C9C' BorderThickness='1'/></ControlTemplate></Setter.Value></Setter></Style></Style.Resources>
        <Setter Property='FocusVisualStyle' Value='{StaticResource focus}'/>
        <Setter Property='Foreground' Value='#F0F0F0'/><Setter Property='Cursor' Value='Hand'/><Setter Property='Padding' Value='8,10'/>
        <Setter Property='Template'><Setter.Value><ControlTemplate TargetType='RadioButton'>
          <Border x:Name='surface' CornerRadius='9' Padding='{TemplateBinding Padding}' Background='Transparent' BorderBrush='Transparent' BorderThickness='1'><ContentPresenter HorizontalAlignment='Center' VerticalAlignment='Center'/></Border>
          <ControlTemplate.Triggers>
            <Trigger Property='IsChecked' Value='True'><Setter TargetName='surface' Property='Background' Value='#3B3B3B'/><Setter TargetName='surface' Property='BorderBrush' Value='#626262'/></Trigger>
            <Trigger Property='IsMouseOver' Value='True'><Setter TargetName='surface' Property='BorderBrush' Value='#777777'/></Trigger>
            <Trigger Property='IsEnabled' Value='False'><Setter TargetName='surface' Property='Opacity' Value='.45'/></Trigger>
          </ControlTemplate.Triggers>
        </ControlTemplate></Setter.Value></Setter>
      </Style>");

    internal PlaybackPanel(Func<PlaybackPreferences, Task> save, Func<Task> retry, bool compact) {
        this.save = save; this.retry = retry; this.compact = compact;
        var heading = new DockPanel { Margin = new Thickness(2, 0, 2, 10) };
        var unit = new TextBlock { Text = "LDAC · kbps", Foreground = Brushes.Silver, FontSize = 11, VerticalAlignment = VerticalAlignment.Center, HorizontalAlignment = HorizontalAlignment.Right };
        DockPanel.SetDock(unit, Dock.Right); heading.Children.Add(unit); heading.Children.Add(Label("Sound quality", 14, 0, 0)); View.Children.Add(heading);
        View.Children.Add(Segments(quality, new[] { "Automatic", "High", "Balanced", "Low" }, "quality", async index => {
            var value = preferences.Copy(); value.Mode = (byte)index; await this.save(value);
        }));
        for (int i = 0; i < quality.Length; i++) {
            var label = new TextBlock { Text = (string)quality[i].Content, FontSize = 12, HorizontalAlignment = HorizontalAlignment.Center, TextWrapping = TextWrapping.NoWrap };
            qualityRates[i] = new TextBlock { FontSize = 10, Foreground = Brushes.Silver, Margin = new Thickness(0, 4, 0, 0), HorizontalAlignment = HorizontalAlignment.Center, TextWrapping = TextWrapping.NoWrap };
            var content = new StackPanel(); content.Children.Add(label); content.Children.Add(qualityRates[i]); quality[i].Content = content;
        }
        quality[0].ToolTip = "Adapts between LDAC quality tiers when delivery is under pressure.";
        quality[1].ToolTip = "Lock the high tier: 990 kbps at 48/96 kHz, 909 kbps at 44.1/88.2 kHz. The media channel can impose a lower limit.";
        quality[2].ToolTip = "Lock the middle tier: 660 or 606 kbps, depending on sample rate.";
        quality[3].ToolTip = "Lock the low tier: 330 or 303 kbps, depending on sample rate.";
        var latencyView = new StackPanel();
        latencyView.Children.Add(Label("Playback latency", 13, 2, 10));
        latencyView.Children.Add(Segments(latency, new[] { "Stable", "Balanced", "Responsive" }, "latency", async index => {
            var value = preferences.Copy(); value.Latency = (byte)index; await this.save(value);
        }));
        latency[0].ToolTip = "40 ms capture reserve + about 32 ms sender reserve. Headphone and Windows delays are additional.";
        latency[1].ToolTip = "25 ms capture reserve + about 20 ms sender reserve. Headphone and Windows delays are additional.";
        latency[2].ToolTip = "15 ms capture reserve + about 10 ms sender reserve. Less protection against PC scheduling stalls.";
        latencyView.Children.Add(new TextBlock { Text = "Stable buffers more audio for busy PCs. Responsive reduces software buffering. Changing this briefly pauses audio while playback reconnects.", Foreground = Brushes.Silver, FontSize = 12, TextWrapping = TextWrapping.Wrap, LineHeight = 18, Margin = new Thickness(2, 9, 2, 0) });
        if (!compact) View.Children.Add(new Expander { Header = "Latency and buffering", Content = latencyView, Margin = new Thickness(0, 8, 0, 0) });
        var format = new StackPanel();
        format.Children.Add(Label("Sample rate", 13, 4, 8));
        rateChoice = new ComboBox { ItemsSource = new[] { "Windows source rate", "44.1 kHz", "48 kHz", "88.2 kHz", "96 kHz" }, SelectedIndex = 0 };
        format.Children.Add(rateChoice);
        format.Children.Add(Label("PCM processing depth", 13, 16, 8));
        depth = new ComboBox { ItemsSource = new[] { "Source precision", "16-bit", "24-bit", "32-bit" }, SelectedIndex = 0 }; format.Children.Add(depth);
        format.Children.Add(new TextBlock { Text = "Depth applies before LDAC encoding. A higher setting cannot restore detail missing from the source. Sample-rate changes briefly reconnect audio; unsupported headset formats are reported.", FontSize = 12, Foreground = Brushes.Silver, TextWrapping = TextWrapping.Wrap, LineHeight = 18, Margin = new Thickness(2, 12, 2, 0) });
        if (!compact) View.Children.Add(new Expander { Header = "Audio format", Content = format, Margin = new Thickness(0, 4, 0, 0) });
        var compare = new StackPanel();
        comparison = new ComboBox { ItemsSource = new[] { "Off — full stereo", "Narrow voice — 8 kHz-style mono", "Wide voice — 16 kHz-style mono" }, SelectedIndex = 0 };
        compare.Children.Add(comparison);
        compare.Children.Add(new TextBlock { Text = "Compares voice bandwidth and mono playback. This is a filtered simulation: Bluetooth still uses LDAC, and its measured bitrate does not become a hands-free bitrate. No microphone or pairing change is made.", FontSize = 12, Foreground = Brushes.Silver, LineHeight = 18, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(2, 12, 2, 0) });
        if (!compact) View.Children.Add(new Expander { Header = "Voice-quality comparison", Content = compare, Margin = new Thickness(0, 4, 0, 0) });
        comparison.SelectionChanged += async (s, e) => { if (!painting && comparison.IsEnabled) { var value = preferences.Copy(); value.Comparison = (byte)comparison.SelectedIndex; await this.save(value); } };
        depth.SelectionChanged += async (s, e) => { if (!painting && depth.IsEnabled) { var value = preferences.Copy(); value.Depth = (byte)depth.SelectedIndex; await this.save(value); } };
        rateChoice.SelectionChanged += async (s, e) => { if (!painting && rateChoice.IsEnabled) { var value = preferences.Copy(); value.Rate = (byte)rateChoice.SelectedIndex; await this.save(value); } };
        note = new TextBlock { Foreground = Brushes.Silver, FontSize = 12, TextWrapping = TextWrapping.Wrap, LineHeight = 18, Margin = new Thickness(2, 13, 2, 0), Text = "Connecting to playback controls…" };
        View.Children.Add(note);
        var actions = new Grid { Margin = new Thickness(0, 15, 0, 0) };
        actions.ColumnDefinitions.Add(new ColumnDefinition()); actions.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        pause = new Button { Content = "Pause playback", HorizontalAlignment = HorizontalAlignment.Left };
        reconnect = new Button { Content = "Reconnect", Margin = new Thickness(8, 0, 0, 0), Visibility = compact ? Visibility.Collapsed : Visibility.Visible };
        if (compact) { pause.Content = "Pause"; pause.Padding = new Thickness(14, 7, 14, 7); }
        if (!compact) { Grid.SetColumn(reconnect, 1); actions.Children.Add(pause); actions.Children.Add(reconnect); View.Children.Add(actions); }
        pause.Click += async (s, e) => { var value = preferences.Copy(); value.Enabled = !value.Enabled; await this.save(value); };
        reconnect.Click += async (s, e) => await this.retry();
        SetEnabled(false);
    }
    static TextBlock Label(string text, double size, double top, double bottom) { return new TextBlock { Text = text, FontSize = size, FontWeight = FontWeights.SemiBold, Margin = new Thickness(2, top, 0, bottom) }; }
    FrameworkElement Segments(RadioButton[] fields, string[] labels, string group, Func<int, Task> choose) {
        string unique = group + Guid.NewGuid().ToString("N");
        var grid = new Grid { Background = new SolidColorBrush(Color.FromRgb(25, 25, 25)) };
        for (int i = 0; i < fields.Length; i++) {
            grid.ColumnDefinitions.Add(new ColumnDefinition()); int index = i;
            fields[i] = new RadioButton { Content = labels[i], GroupName = unique, Style = Choice, Margin = new Thickness(2), FontSize = 12, Padding = compact ? new Thickness(4, 7, 4, 7) : new Thickness(8, 10, 8, 10) };
            System.Windows.Automation.AutomationProperties.SetName(fields[i], group + " " + labels[i]);
            fields[i].Checked += async (s, e) => {
                if (painting) return;
                if (SystemParameters.ClientAreaAnimation && !SystemParameters.HighContrast) {
                    var surface = fields[index].Template.FindName("surface", fields[index]) as Border;
                    if (surface != null) surface.BeginAnimation(UIElement.OpacityProperty, new DoubleAnimation(.72, 1, TimeSpan.FromMilliseconds(140)) { FillBehavior = FillBehavior.Stop });
                }
                await choose(index);
            };
            Grid.SetColumn(fields[i], i); grid.Children.Add(fields[i]);
        }
        return new Border { CornerRadius = new CornerRadius(12), Background = grid.Background, Padding = new Thickness(3), Child = grid };
    }
    void SetEnabled(bool enabled) {
        foreach (var choice in quality) choice.IsEnabled = enabled;
        foreach (var choice in latency) choice.IsEnabled = enabled;
        pause.IsEnabled = reconnect.IsEnabled = enabled;
        depth.IsEnabled = rateChoice.IsEnabled = enabled;
        comparison.IsEnabled = enabled;
    }
    internal void Update(PlaybackControlReply reply, bool busy, string message, int? sampleRate = null) {
        painting = true;
        try {
            string[] rates = sampleRate == 44100 || sampleRate == 88200 ? new[] { "Adaptive", "909", "606", "303" } : sampleRate == 48000 || sampleRate == 96000 ? new[] { "Adaptive", "990", "660", "330" } : new[] { "Adaptive", "909/990", "606/660", "303/330" };
            for (int i = 0; i < qualityRates.Length; i++) qualityRates[i].Text = rates[i];
            if (reply.Available && !busy) {
                preferences = reply.Preferences.Copy();
                quality[preferences.Mode].IsChecked = true; latency[preferences.Latency].IsChecked = true;
                depth.SelectedIndex = preferences.Depth; rateChoice.SelectedIndex = preferences.Rate;
                comparison.SelectedIndex = preferences.Comparison;
                pause.Content = preferences.Enabled ? (compact ? "Pause" : "Pause playback") : (compact ? "Resume" : "Resume playback");
            }
            SetEnabled(reply.Available && !busy);
            if (reply.Available && !preferences.Enabled) reconnect.IsEnabled = false;
            note.Text = message ?? (busy ? "Saving settings…" : reply.Error ?? Summary(reply));
            note.Visibility = compact && reply.Available && !busy && message == null ? Visibility.Collapsed : Visibility.Visible;
        } finally { painting = false; }
    }
    static string Summary(PlaybackControlReply reply) {
        if (!reply.Available) return "Playback controls are unavailable.";
        if (!reply.Preferences.Enabled) return "Automatic playback is paused. Resume here or from the tray.";
        if (reply.Phase == 3) return "Reconnecting to the headphones. You can retry without changing pairing.";
        string mode = reply.Preferences.Mode == 0 ? "Automatic quality" : "Quality locked";
        if (reply.Preferences.Comparison != 0) mode = "Voice bandwidth simulation over LDAC. " + mode;
        string tier = reply.Phase == 2 ? ". Encoding tier: " + new[] { "", "High", "Balanced", "Low" }[reply.EffectiveQuality] : "";
        string reason = reply.Reason == 1 ? ". Reduced to keep delivery steady" : reply.Reason == 2 ? ". Recovering higher quality" : reply.Reason == 3 ? ". Limited by the media channel" : "";
        return mode + tier + reason + ". Saved for these headphones.";
    }
}
