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
    readonly TextBlock note;
    readonly Button pause, reconnect;
    readonly Func<PlaybackPreferences, Task> save;
    readonly Func<Task> retry;
    PlaybackPreferences preferences = new PlaybackPreferences();
    bool painting;
    static readonly Style Choice = (Style)XamlReader.Parse(@"<Style xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' TargetType='RadioButton'><Setter Property='Foreground' Value='#F0F0F0'/><Setter Property='Cursor' Value='Hand'/><Setter Property='Padding' Value='8,10'/><Setter Property='Template'><Setter.Value><ControlTemplate TargetType='RadioButton'><Border x:Name='surface' CornerRadius='9' Padding='{TemplateBinding Padding}' Background='Transparent' BorderBrush='Transparent' BorderThickness='1'><ContentPresenter HorizontalAlignment='Center' VerticalAlignment='Center'/></Border><ControlTemplate.Triggers><Trigger Property='IsChecked' Value='True'><Setter TargetName='surface' Property='Background' Value='#3B3B3B'/><Setter TargetName='surface' Property='BorderBrush' Value='#626262'/></Trigger><Trigger Property='IsMouseOver' Value='True'><Setter TargetName='surface' Property='BorderBrush' Value='#777777'/></Trigger><Trigger Property='IsKeyboardFocused' Value='True'><Setter TargetName='surface' Property='BorderBrush' Value='#F0F0F0'/></Trigger><Trigger Property='IsEnabled' Value='False'><Setter TargetName='surface' Property='Opacity' Value='.45'/></Trigger></ControlTemplate.Triggers></ControlTemplate></Setter.Value></Setter></Style>");

    internal PlaybackPanel(Func<PlaybackPreferences, Task> save, Func<Task> retry, bool compact) {
        this.save = save; this.retry = retry;
        View.Children.Add(Label("Sound quality", 14, 0, 10));
        View.Children.Add(Segments(quality, new[] { "Automatic", "High", "Balanced", "Low" }, "quality", async index => {
            var value = preferences.Copy(); value.Mode = (byte)index; await this.save(value);
        }));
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
        latencyView.Children.Add(new TextBlock { Text = "Stable buffers more audio for busy PCs. Responsive reduces software buffering. Changes reconnect playback.", Foreground = Brushes.Silver, FontSize = 12, TextWrapping = TextWrapping.Wrap, LineHeight = 18, Margin = new Thickness(2, 9, 2, 0) });
        View.Children.Add(new Expander { Header = compact ? "Latency options" : "Latency and buffering", Content = latencyView, Margin = new Thickness(0, 8, 0, 0) });
        note = new TextBlock { Foreground = Brushes.Silver, FontSize = 12, TextWrapping = TextWrapping.Wrap, LineHeight = 18, Margin = new Thickness(2, 13, 2, 0), Text = "Connecting to playback controls…" };
        View.Children.Add(note);
        var actions = new Grid { Margin = new Thickness(0, 15, 0, 0) };
        actions.ColumnDefinitions.Add(new ColumnDefinition()); actions.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        pause = new Button { Content = "Pause playback", HorizontalAlignment = HorizontalAlignment.Left };
        reconnect = new Button { Content = "Reconnect", Margin = new Thickness(8, 0, 0, 0) };
        Grid.SetColumn(reconnect, 1); actions.Children.Add(pause); actions.Children.Add(reconnect); View.Children.Add(actions);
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
            fields[i] = new RadioButton { Content = labels[i], GroupName = unique, Style = Choice, Margin = new Thickness(2), FontSize = 12 };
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
    }
    internal void Update(PlaybackControlReply reply, bool busy, string message) {
        painting = true;
        try {
            if (reply.Available && !busy) {
                preferences = reply.Preferences.Copy();
                quality[preferences.Mode].IsChecked = true; latency[preferences.Latency].IsChecked = true;
                pause.Content = preferences.Enabled ? "Pause playback" : "Resume playback";
            }
            SetEnabled(reply.Available && !busy);
            if (reply.Available && !preferences.Enabled) reconnect.IsEnabled = false;
            note.Text = message ?? (busy ? "Saving settings…" : reply.Error ?? Summary(reply));
        } finally { painting = false; }
    }
    static string Summary(PlaybackControlReply reply) {
        if (!reply.Available) return "Playback controls are unavailable.";
        if (!reply.Preferences.Enabled) return "Automatic playback is paused. Resume here or from the tray.";
        if (reply.Phase == 3) return "Reconnecting to the headphones. You can retry without changing pairing.";
        string mode = reply.Preferences.Mode == 0 ? "Automatic quality" : "Quality locked";
        string tier = reply.Phase == 2 ? ". Encoding tier: " + new[] { "", "High", "Balanced", "Low" }[reply.EffectiveQuality] : "";
        string reason = reply.Reason == 1 ? ". Reduced to keep delivery steady" : reply.Reason == 2 ? ". Recovering higher quality" : reply.Reason == 3 ? ". Limited by the media channel" : "";
        return mode + tier + reason + ". Saved for these headphones.";
    }
}
