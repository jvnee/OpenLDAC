using System;
using System.Collections.Generic;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

internal sealed class DesktopSettingsPanel {
    internal readonly StackPanel View=new StackPanel();
    readonly Func<DesktopPreferences,Task<string>> save;
    readonly Func<Task<IList<AudioOutput>>> refresh;
    readonly CheckBox autoOutput=new CheckBox{Foreground=Brushes.WhiteSmoke},hotkeys=new CheckBox{Foreground=Brushes.WhiteSmoke},startup=new CheckBox{Foreground=Brushes.WhiteSmoke};
    readonly ComboBox fallback=new ComboBox();readonly ComboBox[] keys=new ComboBox[4];
    readonly TextBlock state=new TextBlock();readonly TextBlock outputState=new TextBlock();
    DesktopPreferences current;bool painting,busy;
    internal DesktopSettingsPanel(DesktopPreferences options,Func<DesktopPreferences,Task<string>> save,Func<Task<IList<AudioOutput>>> refresh){
        this.save=save;this.refresh=refresh;current=options.Copy();
        var output=new StackPanel();output.Children.Add(Heading("Output switching"));
        autoOutput.Content="Switch outputs automatically";output.Children.Add(autoOutput);
        output.Children.Add(Help("Use serein when the headphones are ready, then return to your fallback output. A manual output change takes priority."));
        output.Children.Add(new TextBlock{Text="Fallback output",FontSize=12,Margin=new Thickness(0,18,0,7)});
        fallback.DisplayMemberPath="Name";fallback.SelectedValuePath="Id";fallback.MinHeight=40;
        System.Windows.Automation.AutomationProperties.SetName(fallback,"Fallback Windows audio output");
        output.Children.Add(fallback);
        var refreshButton=new Button{Content="Refresh outputs",Margin=new Thickness(0,10,0,0),HorizontalAlignment=HorizontalAlignment.Left};
        refreshButton.Click+=async(s,e)=>await RefreshOutputs();output.Children.Add(refreshButton);
        outputState.TextWrapping=TextWrapping.Wrap;outputState.Foreground=Brushes.Silver;outputState.FontSize=12;outputState.Margin=new Thickness(0,10,0,0);output.Children.Add(outputState);
        View.Children.Add(Card(output));

        var shortcuts=new StackPanel();shortcuts.Children.Add(Heading("Keyboard shortcuts"));hotkeys.Content="Enable global shortcuts";shortcuts.Children.Add(hotkeys);
        shortcuts.Children.Add(Help("Hold Ctrl + Alt with the chosen key. Shortcuts work while serein is in the tray."));
        string[] names={"Open tray panel","Pause / resume playback","Cycle noise control","Cycle LDAC quality"};
        for(int i=0;i<4;i++){
            var row=new Grid{Margin=new Thickness(0,12,0,0)};row.ColumnDefinitions.Add(new ColumnDefinition());row.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(146)});
            row.Children.Add(new TextBlock{Text=names[i],FontSize=13,VerticalAlignment=VerticalAlignment.Center});
            var picker=new ComboBox{MinHeight=36};
            System.Windows.Automation.AutomationProperties.SetName(picker,names[i]+" shortcut key");
            for(int key=65;key<=90;key++)picker.Items.Add(new ComboBoxItem{Content="Ctrl + Alt + "+(char)key,Tag=key});
            for(int key=112;key<=122;key++)picker.Items.Add(new ComboBoxItem{Content="Ctrl + Alt + F"+(key-111),Tag=key});
            keys[i]=picker;Grid.SetColumn(picker,1);row.Children.Add(picker);shortcuts.Children.Add(row);
            picker.SelectionChanged+=async(s,e)=>await Save();
        }
        View.Children.Add(Card(shortcuts));
        var background=new StackPanel();background.Children.Add(Heading("Background app"));startup.Content="Run in the tray at Windows sign-in";background.Children.Add(startup);
        background.Children.Add(Help("Keeps output switching and shortcuts available without opening the window. Audio playback itself runs through the Windows service."));
#if LOCAL_PREVIEW
        startup.IsEnabled=false;background.Children.Add(Help("Sign-in startup is available in the packaged app."));
#endif
        View.Children.Add(Card(background));
        state.TextWrapping=TextWrapping.Wrap;state.Foreground=Brushes.Silver;state.FontSize=12;state.Margin=new Thickness(2,0,2,8);View.Children.Add(state);
        autoOutput.Checked+=async(s,e)=>await Save();autoOutput.Unchecked+=async(s,e)=>await Save();
        hotkeys.Checked+=async(s,e)=>await Save();hotkeys.Unchecked+=async(s,e)=>await Save();
        startup.Checked+=async(s,e)=>await Save();startup.Unchecked+=async(s,e)=>await Save();
        fallback.SelectionChanged+=async(s,e)=>await Save();Paint();
    }
    internal void OutputStatus(string text){outputState.Text=text;}
    internal async Task RefreshOutputs(){
        if(busy)return;busy=true;View.IsEnabled=false;
        try{
            var outputs=await refresh();painting=true;
            fallback.ItemsSource=outputs;fallback.SelectedValue=current.FallbackOutput;
            if(current.FallbackOutput!=null && fallback.SelectedIndex<0)outputState.Text="Your saved fallback is unavailable. Connect it or choose another output.";
        }catch(Exception){state.Text="Could not list Windows outputs. Try Refresh outputs again.";}
        finally{painting=false;busy=false;View.IsEnabled=true;}
    }
    async Task Save(){
        if(painting || busy)return;
        var value=current.Copy();value.AutoOutput=autoOutput.IsChecked==true;value.Hotkeys=hotkeys.IsChecked==true;value.StartInTray=startup.IsChecked==true;
        var selected=fallback.SelectedItem as AudioOutput;if(selected!=null)value.FallbackOutput=selected.Id;
        for(int i=0;i<4;i++){var item=keys[i].SelectedItem as ComboBoxItem;if(item!=null)value.Keys[i]=(int)item.Tag;}
        if(value.AutoOutput && selected==null){state.Text="Choose a connected fallback output before enabling switching.";Paint();return;}
        if(!DesktopPreferences.ValidKeys(value.Keys)){state.Text="Choose a different key for each shortcut.";Paint();return;}
        busy=true;View.IsEnabled=false;
        try{string error=await save(value);if(error==null){current=value;state.Text="Saved for this Windows account.";}else state.Text=error;}
        catch(Exception){state.Text="Could not save desktop settings. Your previous settings are retained.";}
        finally{View.IsEnabled=true;busy=false;Paint();}
    }
    void Paint(){
        painting=true;
        try{
            autoOutput.IsChecked=current.AutoOutput;hotkeys.IsChecked=current.Hotkeys;startup.IsChecked=current.StartInTray;
            if(fallback.ItemsSource!=null)fallback.SelectedValue=current.FallbackOutput;
            for(int i=0;i<keys.Length;i++)foreach(ComboBoxItem item in keys[i].Items)if((int)item.Tag==current.Keys[i]){keys[i].SelectedItem=item;break;}
        }finally{painting=false;}
    }
    static TextBlock Heading(string text){return new TextBlock{Text=text,FontSize=16,FontWeight=FontWeights.SemiBold,Margin=new Thickness(0,0,0,16)};}
    static TextBlock Help(string text){return new TextBlock{Text=text,FontSize=12,Foreground=Brushes.Silver,TextWrapping=TextWrapping.Wrap,LineHeight=19,Margin=new Thickness(0,8,0,0)};}
    static Border Card(UIElement child){return new Border{Background=new SolidColorBrush(Color.FromRgb(32,32,32)),BorderBrush=new SolidColorBrush(Color.FromRgb(52,52,52)),BorderThickness=new Thickness(1),CornerRadius=new CornerRadius(18),Padding=new Thickness(20),Margin=new Thickness(0,0,0,16),Child=child};}
}
