using System;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Threading;

internal static class CheckBitpoolInteraction {
    [STAThread] static int Main(string[] args) {
        try {
            Window window;
            using (var file = File.OpenRead(args[0])) window = (Window)XamlReader.Load(file);
            var slider = (Slider)window.FindName("SbcBitpool");
            int previews = 0, commits = 0; double committed = 0;
            var interaction = new BitpoolInteraction(slider, () => previews++, () => { commits++; committed = slider.Value; });
            if (slider.Template.FindName("BitpoolThumb", slider) == null) throw new Exception("Missing thumb");
            var thumb = (Thumb)slider.Template.FindName("BitpoolThumb", slider);
            var frozen = new ScaleTransform(); frozen.Freeze(); thumb.RenderTransform = frozen;
            thumb.RaiseEvent(new DragStartedEventArgs(0, 0) { RoutedEvent = Thumb.DragStartedEvent });
            if (thumb.RenderTransform.IsFrozen || ReferenceEquals(thumb.RenderTransform, frozen)) throw new Exception("Animation retained a shared frozen transform");
            thumb.RaiseEvent(new DragCompletedEventArgs(0, 0, false) { RoutedEvent = Thumb.DragCompletedEvent });
            previews = 0; commits = 0;
            for (int i = 0; i < 20; i++) slider.Value = 20 + i * .15;
            if (previews != 20 || commits != 0 || Math.Abs(slider.Value - 22.85) > 0.000000001) throw new Exception("Motion was delayed or snapped");
            interaction.Flush();
            if (commits != 1 || committed != slider.Value) throw new Exception("Final value was not committed");
            var feed = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(12) };
            feed.Tick += (s,e) => slider.Value += .03;
            feed.Start(); Pump(260); feed.Stop();
            if (commits < 2) throw new Exception("A continuous drag did not commit until it stopped");
            interaction.Flush();
            int before = previews, writes = commits;
            interaction.Dispose(); slider.Value = 40; Pump(100);
            if (previews != before || commits != writes) throw new Exception("Disposed interaction retained callbacks");
            window.Close();
            Console.WriteLine("Continuous slider values, immediate previews, throttled live commits, final flush and cleanup passed.");
            return 0;
        } catch (Exception error) { Console.Error.WriteLine(error.Message); return 1; }
    }
    static void Pump(int milliseconds) {
        var frame = new DispatcherFrame();
        var stop = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(milliseconds) };
        stop.Tick += (s,e) => { stop.Stop(); frame.Continue = false; };
        stop.Start(); Dispatcher.PushFrame(frame);
    }
}
