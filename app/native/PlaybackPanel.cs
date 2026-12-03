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
    internal readonly StackPanel SettingsView = new StackPanel();
    readonly RadioButton[] quality = new RadioButton[4], latency = new RadioButton[3];
    readonly ComboBox depth, rateChoice, comparison, codec, ldacEncoder;
    readonly StackPanel ldacEncoderSurface;
    readonly TextBlock[] qualityRates = new TextBlock[4];
    readonly TextBlock note;
    readonly TextBlock unit;
    readonly FrameworkElement qualitySurface;
    readonly Border bitpoolSurface;
    readonly Slider bitpool;
    readonly TextBox bitpoolNumber;
    readonly CheckBox overrideBitpool;
    readonly TextBlock bitpoolHint;
    readonly Border noiseSurface;
    readonly RadioButton[] noiseModes = new RadioButton[3];
    readonly TextBlock noiseHint;
    internal Func<int,Task> NoiseSelection;
    bool editingBitpool;
    int? advertisedBitpool, measuredBitpool;
    readonly Button pause, reconnect, resetFormat;
    internal Button QuickPause { get { return pause; } }
    readonly Func<PlaybackPreferences, Task> save;
    readonly Func<Task> retry;
    readonly bool compact;
    PlaybackPreferences preferences = new PlaybackPreferences();
    bool painting;
    byte maximumCodec = 3;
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
        unit = new TextBlock { Text = "LDAC · kbps", Foreground = Brushes.Silver, FontSize = 11, VerticalAlignment = VerticalAlignment.Center, HorizontalAlignment = HorizontalAlignment.Right };
        DockPanel.SetDock(unit, Dock.Right); heading.Children.Add(unit); heading.Children.Add(Label("Sound quality", 14, 0, 0)); View.Children.Add(heading);
        qualitySurface=Segments(quality, new[] { "Automatic", "High", "Balanced", "Low" }, "quality", async index => {
            var value = preferences.Copy(); value.Mode = (byte)index; value.Bitpool = 0; await this.save(value);
        });View.Children.Add(qualitySurface);
        for (int i = 0; i < quality.Length; i++) {
            var label = new TextBlock { Text = (string)quality[i].Content, FontSize = 12, HorizontalAlignment = HorizontalAlignment.Center, TextWrapping = TextWrapping.NoWrap };
            qualityRates[i] = new TextBlock { FontSize = 10, Foreground = Brushes.Silver, Margin = new Thickness(0, 4, 0, 0), HorizontalAlignment = HorizontalAlignment.Center, TextWrapping = TextWrapping.NoWrap };
            var content = new StackPanel(); content.Children.Add(label); content.Children.Add(qualityRates[i]); quality[i].Content = content;
        }
        quality[0].ToolTip = "Adapts between LDAC quality tiers when delivery is under pressure.";
        quality[1].ToolTip = "Lock the high tier: 990 kbps at 48/96 kHz, 909 kbps at 44.1/88.2 kHz. The media channel can impose a lower limit.";
        quality[2].ToolTip = "Lock the middle tier: 660 or 606 kbps, depending on sample rate.";
        quality[3].ToolTip = "Lock the low tier: 330 or 303 kbps, depending on sample rate.";
        note = new TextBlock { Foreground = Brushes.Silver, FontSize = 12, TextWrapping = TextWrapping.Wrap, LineHeight = 18, Margin = new Thickness(2, 11, 2, 15), Text = "Connecting to playback controls…" };
        View.Children.Add(note);
        var noiseView = new StackPanel();noiseView.Children.Add(Label("Noise control",14,0,10));
        noiseView.Children.Add(Segments(noiseModes,new[] {"ANC","Ambient","Off"},"noise",async index=>{if(NoiseSelection!=null)await NoiseSelection(new[] {1,2,0}[index]);}));
        string[] noiseNames={"Active noise cancelling","Ambient sound","Noise control off"};
        // Lucide audio-lines, ear and circle-off; the license is in the bundled notices.
        string[] noiseIcons={"M2 10v3 M6 6v11 M10 3v18 M14 8v7 M18 5v13 M22 10v3","M6 8.5a6.5 6.5 0 1 1 13 0c0 6-6 6-6 10a3.5 3.5 0 1 1-7 0 M15 8.5a2.5 2.5 0 0 0-5 0v1a2 2 0 1 1 0 4","M2 2L22 22 M8.35 2.69A10 10 0 0 1 21.3 15.65 M19.08 19.08A10 10 0 1 1 4.92 4.92"};
        for(int i=0;i<noiseModes.Length;i++) {
            var row=new StackPanel {Orientation=Orientation.Horizontal,VerticalAlignment=VerticalAlignment.Center};
            var drawing=new System.Windows.Shapes.Path {Data=Geometry.Parse(noiseIcons[i]),Stroke=Brushes.WhiteSmoke,StrokeThickness=1.75,StrokeStartLineCap=PenLineCap.Round,StrokeEndLineCap=PenLineCap.Round,StrokeLineJoin=PenLineJoin.Round};
            var canvas=new Canvas {Width=24,Height=24};canvas.Children.Add(drawing);
            row.Children.Add(new Viewbox {Width=18,Height=18,Child=canvas,Margin=new Thickness(0,0,8,0),IsHitTestVisible=false});
            row.Children.Add(new TextBlock {Text=new[] {"ANC","Ambient","Off"}[i],FontSize=12,VerticalAlignment=VerticalAlignment.Center});
            noiseModes[i].Content=row;noiseModes[i].ToolTip=noiseNames[i];System.Windows.Automation.AutomationProperties.SetName(noiseModes[i],noiseNames[i]);
        }
        noiseHint=new TextBlock {Foreground=Brushes.Silver,FontSize=12,TextWrapping=TextWrapping.Wrap,Margin=new Thickness(2,9,2,0)};noiseView.Children.Add(noiseHint);
        noiseSurface=new Border {Child=noiseView,Visibility=Visibility.Collapsed,Margin=new Thickness(0,8,0,22)};
        if(!compact)View.Children.Add(noiseSurface);
        if (!compact) View.Children.Add(Label("Codec", 12, 6, 8));
        codec = new ComboBox();
        foreach(string name in new[] { "LDAC", "SBC · experimental", "SBC XQ · experimental", "AAC · experimental", "aptX · experimental", "aptX HD · experimental", "LHDC V5 · experimental" }) codec.Items.Add(new ComboBoxItem {Content=name});
        codec.SelectedIndex=0;
        if (!compact) View.Children.Add(codec);
        codec.SelectionChanged += async (s, e) => { if (!painting && codec.IsEnabled && codec.SelectedIndex>=0) { var value = preferences.Copy(); value.Codec = codec.SelectedIndex==6 ? (byte)7 : codec.SelectedIndex == 0 && ldacEncoder.SelectedIndex == 1 && maximumCodec >= 6 ? (byte)6 : (byte)codec.SelectedIndex; if(value.Codec<=maximumCodec)await this.save(value); } };
        ldacEncoder = new ComboBox();
        ldacEncoder.Items.Add("serein · experimental"); ldacEncoder.Items.Add("Sony AOSP"); ldacEncoder.SelectedIndex=0;
        ldacEncoderSurface = new StackPanel(); ldacEncoderSurface.Children.Add(Label("LDAC encoder",12,12,8)); ldacEncoderSurface.Children.Add(ldacEncoder);
        ldacEncoderSurface.Children.Add(new TextBlock { Text="Saved for these headphones. Changing the encoder reconnects audio.", Foreground=Brushes.Silver, FontSize=12, TextWrapping=TextWrapping.Wrap, Margin=new Thickness(2,8,2,0) });
        if(!compact) SettingsView.Children.Add(ldacEncoderSurface);
        ldacEncoder.SelectionChanged += async (s,e) => { if(!painting && ldacEncoder.IsEnabled && ldacEncoder.SelectedIndex>=0) { var value=preferences.Copy(); value.Codec=ldacEncoder.SelectedIndex==1 ? (byte)6 : (byte)0; await this.save(value); } };
        var poolView = new StackPanel();
        var poolHeading = new DockPanel(); poolHeading.Children.Add(Label("SBC bitpool", 13, 0, 10));
        bitpoolNumber = new TextBox { Width = 76, Height = 40, FontSize = 16, TextAlignment = TextAlignment.Center, Padding = new Thickness(0), Foreground = Brushes.WhiteSmoke, Background = new SolidColorBrush(Color.FromRgb(44,44,44)), BorderBrush = Brushes.DimGray, VerticalContentAlignment = VerticalAlignment.Center, MaxLength = 3, HorizontalAlignment = HorizontalAlignment.Right };
        bitpoolNumber.CaretBrush=Brushes.WhiteSmoke; bitpoolNumber.SelectionBrush=Brushes.DimGray;
        bitpoolNumber.ToolTip="Type a bitpool value and press Enter.";
        bitpoolNumber.Template=(ControlTemplate)XamlReader.Parse(@"<ControlTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' TargetType='TextBox'><Border x:Name='number' CornerRadius='10' Background='#303030' BorderBrush='#505050' BorderThickness='1' Padding='10,6'><ScrollViewer x:Name='PART_ContentHost' VerticalAlignment='Center'/></Border><ControlTemplate.Triggers><Trigger Property='IsKeyboardFocused' Value='True'><Setter TargetName='number' Property='BorderBrush' Value='#A0A0A0'/></Trigger><Trigger Property='IsEnabled' Value='False'><Setter TargetName='number' Property='Opacity' Value='.5'/></Trigger></ControlTemplate.Triggers></ControlTemplate>");
        DockPanel.SetDock(bitpoolNumber,Dock.Right); poolHeading.Children.Insert(0,bitpoolNumber); poolView.Children.Add(poolHeading);
        System.Windows.Automation.AutomationProperties.SetName(bitpoolNumber,"SBC bitpool number");
        bitpool = new Slider { Minimum = 2, Maximum = 53, TickFrequency = 1, IsSnapToTickEnabled = true, IsMoveToPointEnabled = true, Margin = new Thickness(0,15,0,12), Height = 32, SmallChange = 1, LargeChange = 5 };
        bitpool.Template = (ControlTemplate)XamlReader.Parse(@"
          <ControlTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' TargetType='Slider'>
            <Grid Background='Transparent'>
              <Track x:Name='PART_Track' VerticalAlignment='Center'>
                <Track.DecreaseRepeatButton><RepeatButton Command='Slider.DecreaseLarge' Focusable='False'><RepeatButton.Template><ControlTemplate><Border Height='4' CornerRadius='2' Background='#C8C8C8'/></ControlTemplate></RepeatButton.Template></RepeatButton></Track.DecreaseRepeatButton>
                <Track.Thumb><Thumb Width='28' Height='32'><Thumb.Template><ControlTemplate TargetType='Thumb'>
                  <Grid Background='Transparent'><Border x:Name='knob' Width='16' Height='16' CornerRadius='8' Background='#EAEAEA' BorderBrush='#B0B0B0' BorderThickness='1' HorizontalAlignment='Center' VerticalAlignment='Center'/></Grid>
                  <ControlTemplate.Triggers><Trigger Property='IsMouseOver' Value='True'><Setter TargetName='knob' Property='Width' Value='18'/><Setter TargetName='knob' Property='Height' Value='18'/><Setter TargetName='knob' Property='CornerRadius' Value='9'/></Trigger><Trigger Property='IsDragging' Value='True'><Setter TargetName='knob' Property='Background' Value='White'/></Trigger></ControlTemplate.Triggers>
                </ControlTemplate></Thumb.Template></Thumb></Track.Thumb>
                <Track.IncreaseRepeatButton><RepeatButton Command='Slider.IncreaseLarge' Focusable='False'><RepeatButton.Template><ControlTemplate><Border Height='4' CornerRadius='2' Background='#484848'/></ControlTemplate></RepeatButton.Template></RepeatButton></Track.IncreaseRepeatButton>
              </Track>
            </Grid>
          </ControlTemplate>");
        System.Windows.Automation.AutomationProperties.SetName(bitpool,"SBC bitpool"); poolView.Children.Add(bitpool);
        overrideBitpool = new CheckBox { Content = "Override the headphone’s reported maximum", Foreground = Brushes.Silver, FontSize = 12, Margin = new Thickness(0,4,0,10) }; poolView.Children.Add(overrideBitpool);
        overrideBitpool.Template=(ControlTemplate)XamlReader.Parse(@"<ControlTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' TargetType='CheckBox'><StackPanel Orientation='Horizontal'><Grid Width='30' Height='18' Margin='0,0,10,0' VerticalAlignment='Center'><Border x:Name='track' CornerRadius='9' Background='#444444'/><Ellipse x:Name='thumb' Width='14' Height='14' Fill='#D5D5D5' HorizontalAlignment='Left' Margin='2'/></Grid><ContentPresenter VerticalAlignment='Center'/></StackPanel><ControlTemplate.Triggers><Trigger Property='IsChecked' Value='True'><Setter TargetName='track' Property='Background' Value='#8A8A8A'/><Setter TargetName='thumb' Property='Fill' Value='#FFFFFF'/><Setter TargetName='thumb' Property='HorizontalAlignment' Value='Right'/></Trigger><Trigger Property='IsEnabled' Value='False'><Setter Property='Opacity' Value='.5'/></Trigger></ControlTemplate.Triggers></ControlTemplate>");
        bitpoolHint = new TextBlock { Foreground = Brushes.Silver, FontSize = 12, TextWrapping = TextWrapping.Wrap, LineHeight = 18 }; poolView.Children.Add(bitpoolHint);
        var restorePool = new Button { Content = "Use quality preset", FontSize = 12, HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(0,12,0,0) };
        restorePool.Click += async (s,e) => {var value=preferences.Copy();value.Bitpool=0;await this.save(value);};poolView.Children.Add(restorePool);
        bitpoolSurface = new Border { Background = new SolidColorBrush(Color.FromRgb(25,25,25)), CornerRadius = new CornerRadius(14), Padding = new Thickness(18), Margin = new Thickness(0,14,0,0), Visibility = Visibility.Collapsed, Child = poolView };
        if(!compact) View.Children.Add(bitpoolSurface);
        bitpool.ValueChanged += (s,e) => {if(!painting) {editingBitpool=true;bitpoolNumber.Text=((int)bitpool.Value).ToString();}};
        bitpool.PreviewMouseLeftButtonUp += async (s,e) => await SaveBitpool();
        bitpool.KeyUp += async (s,e) => {if(e.Key==System.Windows.Input.Key.Left || e.Key==System.Windows.Input.Key.Right || e.Key==System.Windows.Input.Key.Home || e.Key==System.Windows.Input.Key.End || e.Key==System.Windows.Input.Key.PageUp || e.Key==System.Windows.Input.Key.PageDown) await SaveBitpool();};
        bitpoolNumber.TextChanged += (s,e) => {if(!painting)editingBitpool=true;};
        bitpoolNumber.LostKeyboardFocus += async (s,e) => await SaveBitpool();
        bitpoolNumber.KeyDown += async (s,e) => {if(e.Key==System.Windows.Input.Key.Enter){e.Handled=true;await SaveBitpool();}};
        overrideBitpool.Click += async (s,e) => {if(!painting){var value=preferences.Copy();value.SbcOverride=overrideBitpool.IsChecked==true;if(value.SbcOverride && value.Bitpool==0)value.Bitpool=(byte)(measuredBitpool ?? Math.Min(advertisedBitpool ?? 53,value.Mode==1 ? (value.Codec==2 ? 38 : 51) : value.Mode==3 ? 2 : 27));if(!value.SbcOverride)value.Bitpool=(byte)Math.Min(advertisedBitpool ?? 53,(int)value.Bitpool);await this.save(value);}};
        var latencyView = new StackPanel();
        latencyView.Children.Add(Label("Playback latency", 13, 2, 10));
        latencyView.Children.Add(Segments(latency, new[] { "Stable", "Balanced", "Responsive" }, "latency", async index => {
            var value = preferences.Copy(); value.Latency = (byte)index; await this.save(value);
        }));
        latency[0].ToolTip = "40 ms capture reserve + about 32 ms sender reserve. Headphone and Windows delays are additional.";
        latency[1].ToolTip = "25 ms capture reserve + about 20 ms sender reserve. Headphone and Windows delays are additional.";
        latency[2].ToolTip = "15 ms capture reserve + about 10 ms sender reserve. Less protection against PC scheduling stalls.";
        latencyView.Children.Add(new TextBlock { Text = "Stable buffers more audio for busy PCs. Responsive reduces software buffering. Changing this briefly pauses audio while playback reconnects.", Foreground = Brushes.Silver, FontSize = 12, TextWrapping = TextWrapping.Wrap, LineHeight = 18, Margin = new Thickness(2, 9, 2, 0) });
        if (!compact) View.Children.Add(new Expander { Header = "Latency and buffering", Content = latencyView, Margin = new Thickness(0, 14, 0, 0) });
        var format = new StackPanel();
        var formatGrid = new Grid(); formatGrid.ColumnDefinitions.Add(new ColumnDefinition()); formatGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(16) }); formatGrid.ColumnDefinitions.Add(new ColumnDefinition());
        var sampleField = new StackPanel(); sampleField.Children.Add(Label("Sample rate", 12, 0, 8));
        rateChoice = new ComboBox { ItemsSource = new[] { "Windows source rate", "44.1 kHz", "48 kHz", "88.2 kHz", "96 kHz" }, SelectedIndex = 0 };
        sampleField.Children.Add(rateChoice); formatGrid.Children.Add(sampleField);
        var depthField = new StackPanel(); depthField.Children.Add(Label("Bit depth", 12, 0, 8));
        depth = new ComboBox { ItemsSource = new[] { "Source precision", "16-bit", "24-bit", "32-bit" }, SelectedIndex = 0 }; depthField.Children.Add(depth); Grid.SetColumn(depthField, 2); formatGrid.Children.Add(depthField); format.Children.Add(formatGrid);
        var formatFooter = new DockPanel { Margin = new Thickness(0, 16, 0, 0) };
        resetFormat = new Button { Content = "Use source format", FontSize = 12, Padding = new Thickness(12, 8, 12, 8), Margin = new Thickness(12, 0, 0, 0) };
        resetFormat.Click += async (s, e) => { var value = preferences.Copy(); value.Rate = value.Depth = 0; await this.save(value); };
        DockPanel.SetDock(resetFormat, Dock.Right); formatFooter.Children.Add(resetFormat);
        formatFooter.Children.Add(new TextBlock { Text = "Changes apply automatically. A new sample rate briefly pauses playback.", FontSize = 12, Foreground = Brushes.Silver, LineHeight = 18, TextWrapping = TextWrapping.Wrap, VerticalAlignment = VerticalAlignment.Center }); format.Children.Add(formatFooter);
        var formatSurface = new Border { Background = new SolidColorBrush(Color.FromRgb(25,25,25)), CornerRadius = new CornerRadius(14), Padding = new Thickness(18), Child = format };
        if (!compact) {
            View.Children.Add(Label("Audio format", 14, 20, 12));
            View.Children.Add(formatSurface);
        }
        var compare = new StackPanel();
        comparison = new ComboBox { ItemsSource = new[] { "Off — full stereo", "Narrow voice — 8 kHz-style mono", "Wide voice — 16 kHz-style mono" }, SelectedIndex = 0 };
        compare.Children.Add(comparison);
        compare.Children.Add(new TextBlock { Text = "Listen to a mono voice-bandwidth simulation. The selected Bluetooth codec stays active; this does not enable hands-free mode.", FontSize = 12, Foreground = Brushes.Silver, LineHeight = 18, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(2, 12, 2, 0) });
        SettingsView.Children.Add(Label("Listening experiments", 16, 20, 10));
        if (!compact) SettingsView.Children.Add(new Expander { Header = "Voice-quality comparison", Content = new Border { Background = formatSurface.Background, CornerRadius = new CornerRadius(14), Padding = new Thickness(18), Child = compare }, Margin = new Thickness(0, 0, 0, 0) });
        comparison.SelectionChanged += async (s, e) => { if (!painting && comparison.IsEnabled) { var value = preferences.Copy(); value.Comparison = (byte)comparison.SelectedIndex; await this.save(value); } };
        depth.SelectionChanged += async (s, e) => { if (!painting && depth.IsEnabled) { var value = preferences.Copy(); value.Depth = (byte)depth.SelectedIndex; await this.save(value); } };
        rateChoice.SelectionChanged += async (s, e) => { if (!painting && rateChoice.IsEnabled) { var value = preferences.Copy(); value.Rate = (byte)rateChoice.SelectedIndex; await this.save(value); } };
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
    internal void UpdateNoise(SonyControl.State state,bool busy,string message) {
        bool previous=painting;painting=true;
        try {
            noiseSurface.Visibility=state!=null || message!=null ? Visibility.Visible : Visibility.Collapsed;
            foreach(var field in noiseModes)field.IsEnabled=state!=null && !busy;
            if(state!=null)noiseModes[new[] {2,0,1}[state.Mode]].IsChecked=true;
            noiseHint.Text=message ?? (busy ? "Updating headphone mode…" : "Confirmed by the headphones. Your audio format stays unchanged.");
        } finally {painting=previous;}
    }
    async Task SaveBitpool() {
        if(painting || !editingBitpool || !bitpool.IsEnabled) return;
        int number;
        if(!int.TryParse(bitpoolNumber.Text,out number) || number<2 || number>bitpool.Maximum) {bitpoolHint.Text="Enter a whole number from 2 to "+(int)bitpool.Maximum+".";return;}
        editingBitpool=false;
        var value=preferences.Copy();value.Bitpool=(byte)number;await save(value);
    }
    internal void UpdateSbcTelemetry(int? advertised,int? measured) {advertisedBitpool=advertised;measuredBitpool=measured;}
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
        codec.IsEnabled = enabled;
        rateChoice.IsEnabled = enabled && preferences.IsLdac;
        resetFormat.IsEnabled = enabled && (preferences.Rate != 0 || preferences.Depth != 0);
        bitpoolSurface.IsEnabled = enabled;
    }
    internal void Update(PlaybackControlReply reply, bool busy, string message, int? sampleRate = null) {
        painting = true;
        try {
            string[] rates = sampleRate == 44100 || sampleRate == 88200 ? new[] { "Adaptive", "909", "606", "303" } : sampleRate == 48000 || sampleRate == 96000 ? new[] { "Adaptive", "990", "660", "330" } : new[] { "Adaptive", "909/990", "606/660", "303/330" };
            for (int i = 0; i < qualityRates.Length; i++) qualityRates[i].Text = rates[i];
            if (reply.Available && !busy) {
                preferences = reply.Preferences.Copy();
                quality[preferences.Mode].IsChecked = true; latency[preferences.Latency].IsChecked = true;
                depth.SelectedIndex = preferences.Codec == 3 || preferences.Codec == 4 ? 1 : preferences.Codec == 5 ? 2 : preferences.Depth; rateChoice.SelectedIndex = !preferences.IsLdac ? 2 : preferences.Rate;
                comparison.SelectedIndex = preferences.Comparison;
                codec.SelectedIndex = preferences.IsLdac ? 0 : preferences.Codec==7 ? 6 : preferences.Codec;
                ldacEncoder.SelectedIndex = preferences.Codec == 6 ? 1 : 0;
                bitpoolSurface.Visibility = preferences.Codec == 1 || preferences.Codec == 2 ? Visibility.Visible : Visibility.Collapsed;
                bitpool.Maximum = preferences.SbcOverride ? 250 : advertisedBitpool ?? 53;
                overrideBitpool.IsChecked = preferences.SbcOverride;
                if(!bitpool.IsMouseCaptureWithin && !bitpoolNumber.IsKeyboardFocusWithin) {
                    int pool=preferences.Bitpool==0 ? (preferences.Mode==1 ? (preferences.Codec==2 ? 38 : 51) : preferences.Mode==3 ? 2 : 27) : preferences.Bitpool;
                    bitpool.Value=Math.Min(pool,bitpool.Maximum);bitpoolNumber.Text=((int)bitpool.Value).ToString();editingBitpool=false;
                }
                bitpoolHint.Text=preferences.SbcOverride ? "Higher values may briefly reconnect audio to agree a wider range. If sound stops or distorts, lower the value. Packet limits still apply." : "Higher values use more data. The headphone’s advertised range and media packet limit still apply.";
                if(advertisedBitpool.HasValue)bitpoolHint.Text="Reported maximum "+advertisedBitpool.Value+"."+(measuredBitpool.HasValue ? " Sending "+measuredBitpool.Value+"." : "")+" "+bitpoolHint.Text;
                pause.Content = preferences.Enabled ? (compact ? "Pause" : "Pause playback") : (compact ? "Resume" : "Resume playback");
            }
            SetEnabled(reply.Available && !busy);
            maximumCodec=reply.MaximumCodec;
            ldacEncoder.IsEnabled=reply.Available && !busy && preferences.IsLdac && maximumCodec>=6;
            ldacEncoderSurface.Visibility=preferences.IsLdac ? Visibility.Visible : Visibility.Collapsed;
            for(int i=4;i<codec.Items.Count;i++) {int code=i==6 ? 7 : i;var item=(ComboBoxItem)codec.Items[i];item.IsEnabled=reply.Available && maximumCodec>=code;item.ToolTip=maximumCodec<code ? "Install the updated playback service to use this codec." : "Requires headphones that advertise this codec. Hardware acceptance is pending.";}
            qualitySurface.Visibility=!preferences.IsLdac && preferences.Codec>=3 ? Visibility.Collapsed : Visibility.Visible;
            unit.Text = preferences.IsLdac ? "LDAC · kbps" : preferences.Codec == 3 ? "AAC · kbps" : "SBC · bitpool";
            if (preferences.Codec == 1 || preferences.Codec == 2) {
                if(preferences.Bitpool!=0)foreach(var field in quality)field.IsChecked=false;
                string[] pools = { "Safe", preferences.Codec == 2 ? "38" : "51", "27", "2" };
                for(int i=0;i<qualityRates.Length;i++) qualityRates[i].Text=pools[i];
                quality[0].ToolTip = "SBC uses a conservative bitpool of 27. Automatic adaptation is currently LDAC-only.";
                quality[1].ToolTip = "Higher bitpool, clamped to the advertised range. Some receivers accept configuration but stay silent; choose Balanced if that happens.";
                quality[2].ToolTip = "SBC bitpool 27, clamped to the advertised range.";
                quality[3].ToolTip = "SBC bitpool 2 for a low-bitrate comparison, clamped to the advertised minimum.";
            } else if (!preferences.IsLdac && preferences.Codec >= 3) {
                foreach(var field in qualityRates) field.Text = "Fixed";
                foreach(var field in quality) { field.IsEnabled = false; field.ToolTip = "The selected codec uses a fixed rate. Adaptive quality is LDAC-only."; }
                depth.IsEnabled = false;
                resetFormat.IsEnabled = false;
            } else {
                quality[0].ToolTip = "Adapts between LDAC quality tiers when delivery is under pressure.";
                quality[1].ToolTip = "Lock the high LDAC tier: 990 or 909 kbps, subject to the media channel limit.";
                quality[2].ToolTip = "Lock the balanced LDAC tier: 660 or 606 kbps.";
                quality[3].ToolTip = "Lock the low LDAC tier: 330 or 303 kbps.";
            }
            if (reply.Available && !preferences.Enabled) reconnect.IsEnabled = false;
            note.Text = message ?? (busy ? "Saving settings…" : reply.Error ?? Summary(reply));
            note.Visibility = compact && reply.Available && !busy && message == null ? Visibility.Collapsed : Visibility.Visible;
        } finally { painting = false; }
    }
    static string Summary(PlaybackControlReply reply) {
        if (!reply.Available) return "Playback controls are unavailable.";
        if (!reply.Preferences.Enabled) return "Automatic playback is paused. Resume here or from the tray.";
        if (reply.Phase == 3) return "Reconnecting to the headphones. You can retry without changing pairing.";
        if (reply.Preferences.Codec == 3) return "AAC-LC · 48 kHz · 16-bit encoder input. Peak-limited to fit the receiver’s media packet size.";
        if (reply.Preferences.Codec == 7) return "LHDC V5 · 400 kbps · 48 kHz stereo. Requires advertised V5 support; physical receiver testing is pending.";
        if (reply.Preferences.Codec == 4 || reply.Preferences.Codec == 5) return reply.Preferences.Codec==5 ? "aptX HD · 576 kbps · 48 kHz · 24-bit encoder input. Experimental; receiver testing pending." : "aptX · 384 kbps · 48 kHz · 16-bit encoder input. Experimental; receiver testing pending.";
        if (reply.Preferences.Codec == 1 || reply.Preferences.Codec == 2) return (reply.Preferences.Codec == 2 ? "SBC XQ · dual channel" : "SBC") + " · 48 kHz · " + (reply.Preferences.Bitpool!=0 ? "custom bitpool "+reply.Preferences.Bitpool : reply.Preferences.Mode == 0 ? "conservative quality" : "manual quality") + " · saved for this device";
        string mode = reply.Preferences.Mode == 0 ? "Automatic quality" : "Quality locked";
        if (reply.Preferences.Comparison != 0) mode = "Voice bandwidth simulation over LDAC. " + mode;
        string tier = reply.Phase == 2 ? ". Encoding tier: " + new[] { "", "High", "Balanced", "Low" }[reply.EffectiveQuality] : "";
        string reason = reply.Reason == 1 ? ". Reduced to keep delivery steady" : reply.Reason == 2 ? ". Recovering higher quality" : reply.Reason == 3 ? ". Limited by the media channel" : "";
        return mode + tier + reason + ". " + (reply.Preferences.Codec==6 ? "Sony AOSP encoder" : "serein experimental encoder") + ". Saved for these headphones.";
    }
}
