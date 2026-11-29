using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Threading;

// Pointer motion stays immediate; writes are throttled to the encoder's settings cadence.
internal sealed class BitpoolInteraction : IDisposable {
    readonly Slider slider;
    readonly Action preview, commit;
    readonly DispatcherTimer timer;
    Thumb thumb;
    bool dragging, disposed;

    internal BitpoolInteraction(Slider slider, Action preview, Action commit) {
        this.slider = slider; this.preview = preview; this.commit = commit;
        timer = new DispatcherTimer(DispatcherPriority.Background, slider.Dispatcher) { Interval = TimeSpan.FromMilliseconds(80) };
        timer.Tick += Commit;
        slider.ValueChanged += Changed;
        slider.Loaded += Loaded;
        slider.ApplyTemplate(); AttachThumb();
    }

    void Loaded(object sender, RoutedEventArgs args) { AttachThumb(); }
    void AttachThumb() {
        if (thumb != null || slider.Template == null) return;
        thumb = slider.Template.FindName("BitpoolThumb", slider) as Thumb;
        if (thumb == null) return;
        thumb.MouseEnter += Enter; thumb.MouseLeave += Leave;
        thumb.DragStarted += Start; thumb.DragCompleted += End;
    }
    void Enter(object sender, System.Windows.Input.MouseEventArgs args) { Paint(); }
    void Leave(object sender, System.Windows.Input.MouseEventArgs args) { Paint(); }
    void Start(object sender, DragStartedEventArgs args) { dragging = true; Paint(); }
    void End(object sender, DragCompletedEventArgs args) {
        dragging = false;
        slider.Value = Math.Round(slider.Value, MidpointRounding.AwayFromZero);
        Flush(); Paint();
    }
    void Paint() {
        if (disposed || thumb == null) return;
        var scale = thumb.RenderTransform as ScaleTransform;
        if (scale == null) return;
        // WPF can freeze transforms supplied by a shared control template.
        // Animate a local mutable copy, never the template's shared instance.
        if (scale.IsFrozen) {
            scale = scale.CloneCurrentValue();
            thumb.RenderTransform = scale;
        }
        bool motion = SystemParameters.ClientAreaAnimation && !SystemParameters.HighContrast;
        double target = motion ? dragging ? 1.3 : thumb.IsMouseOver ? 1.14 : 1 : 1;
        foreach (var property in new[] { ScaleTransform.ScaleXProperty, ScaleTransform.ScaleYProperty }) {
            if (motion) scale.BeginAnimation(property, new DoubleAnimation { To = target, Duration = TimeSpan.FromMilliseconds(dragging ? 100 : 160), EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } });
            else { scale.BeginAnimation(property, null); scale.SetValue(property, 1.0); }
        }
    }
    void Changed(object sender, RoutedPropertyChangedEventArgs<double> args) {
        if (disposed) return;
        preview();
        // Starting only when idle makes this a throttle: values continue reaching the encoder during a long drag.
        if (!timer.IsEnabled) timer.Start();
    }
    void Commit(object sender, EventArgs args) { Flush(); }
    internal void Flush() { timer.Stop(); if (!disposed) commit(); }
    public void Dispose() {
        if (disposed) return; disposed = true; timer.Stop(); timer.Tick -= Commit;
        slider.ValueChanged -= Changed; slider.Loaded -= Loaded;
        if (thumb != null) { thumb.MouseEnter -= Enter; thumb.MouseLeave -= Leave; thumb.DragStarted -= Start; thumb.DragCompleted -= End; }
    }
}
