using System;
using System.Linq;
using System.Reflection;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

internal static class CheckBrandMotion {
    static void Assert(bool condition, string message) {
        if (!condition) throw new InvalidOperationException(message);
    }

    [STAThread]
    static int Main() {
        var first = BrandVisuals.Signal(0);
        var second = BrandVisuals.Signal(Math.PI);
        Assert(first.IsFrozen && second.IsFrozen, "Cached vectors must be immutable.");
        var iconA = BrandVisuals.Icon(first, 32);
        var iconB = BrandVisuals.Icon(second, 32);
        var pixelsA = new byte[32 * 32 * 4];
        var pixelsB = new byte[pixelsA.Length];
        iconA.CopyPixels(pixelsA, 32 * 4, 0);
        iconB.CopyPixels(pixelsB, 32 * 4, 0);
        Assert(!pixelsA.SequenceEqual(pixelsB), "The icon must change across animation phases.");
        Assert(first.Width == second.Width && first.Height == second.Height, "Waveform motion must not change layout bounds.");
        var glassA = BrandVisuals.Glass(0);
        var glassB = BrandVisuals.Glass(Math.PI);
        Assert(glassA.IsFrozen && glassB.IsFrozen, "Glass frames must be immutable.");
        Assert(glassA.Width == glassB.Width && glassA.Height == glassB.Height, "Glass motion must not move the layout.");

        var window = new Window { Content = new Grid() };
        var motion = new BrandMotion(window);
        var timer = (DispatcherTimer)typeof(BrandMotion).GetField("timer", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(motion);
        Assert(timer.IsEnabled == (SystemParameters.ClientAreaAnimation && !SystemParameters.HighContrast), "Motion must follow Windows accessibility preferences.");
        motion.Dispose();
        motion.Dispose();
        Assert(!timer.IsEnabled, "Disposal must stop the animation timer.");
        window.Close();
        Console.WriteLine("Vector frames, stable layout, taskbar frame changes, accessibility preferences, and timer cleanup passed.");
        return 0;
    }
}
