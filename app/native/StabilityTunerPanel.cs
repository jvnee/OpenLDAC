using System;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

internal sealed class StabilityTunerPanel {
    internal readonly Border View;
    readonly StabilityTuner tuner;
    readonly Button start=new Button{Content="Try a steadier setting"},keep=new Button{Content="Sounds better · keep"},undo=new Button{Content="Undo trial"};
    readonly TextBlock status=new TextBlock{FontSize=12,Foreground=Brushes.Silver,TextWrapping=TextWrapping.Wrap,LineHeight=19,Margin=new Thickness(0,14,0,0)};
    internal StabilityTunerPanel(StabilityTuner tuner){
        this.tuner=tuner;
        var content=new StackPanel();
        content.Children.Add(new TextBlock{Text="Playback stability",FontSize=16,FontWeight=FontWeights.SemiBold});
        content.Children.Add(new TextBlock{Text="Hearing clicks or dropouts? Test one change with your own music. Measurements help, but your listening check decides what to keep. Keep this window open until you finish the trial.",FontSize=12,Foreground=Brushes.Silver,TextWrapping=TextWrapping.Wrap,LineHeight=19,Margin=new Thickness(0,8,0,16)});
        var buttons=new WrapPanel();buttons.Children.Add(start);buttons.Children.Add(keep);buttons.Children.Add(undo);content.Children.Add(buttons);content.Children.Add(status);
        foreach(var button in new[]{start,keep,undo}){button.Margin=new Thickness(0,0,8,8);button.Padding=new Thickness(14,9,14,9);}
        start.Click+=async(s,e)=>await Run(()=>tuner.Begin(DateTime.UtcNow));
        undo.Click+=async(s,e)=>await Run(tuner.Undo);
        keep.Click+=(s,e)=>{tuner.Keep();Paint();};
        View=new Border{Background=new SolidColorBrush(Color.FromRgb(32,32,32)),BorderBrush=new SolidColorBrush(Color.FromRgb(52,52,52)),BorderThickness=new Thickness(1),CornerRadius=new CornerRadius(18),Padding=new Thickness(20),Child=content};Paint();
    }
    async Task Run(Func<Task> action){
        start.IsEnabled=keep.IsEnabled=undo.IsEnabled=false;
        try{await action();}catch(Exception){status.Text="The trial could not finish. Check playback status before trying again.";return;}
        finally{Paint();}
    }
    internal void Paint(){status.Text=tuner.Status;start.Visibility=tuner.Active ? Visibility.Collapsed : Visibility.Visible;start.Content=tuner.CanUndo ? "Try another step" : "Try a steadier setting";keep.Visibility=tuner.Active ? Visibility.Visible : Visibility.Collapsed;undo.Visibility=tuner.CanUndo ? Visibility.Visible : Visibility.Collapsed;start.IsEnabled=!tuner.Busy;keep.IsEnabled=!tuner.Busy && tuner.CanConfirm;undo.IsEnabled=!tuner.Busy;}
}
