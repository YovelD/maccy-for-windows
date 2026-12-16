using System;
using System.Linq;
using System.Reflection;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Media.Animation;
using System.Windows.Threading;

namespace Maccy.Windows;

// Starting the TextBox blink animation can block the UI thread for ~200 ms
// in MilComposition_SyncFlush. Keep WPF's caret and text services and use
// a dispatcher timer for just the two opacity changes per blink cycle.
internal sealed class SearchCaret
{
    // Framework 4.8.1 has no public per-control blink switch. If the template
    // or the clock is unavailable, leave the standard TextBox behavior intact.
    private static readonly FieldInfo blinkClock = typeof(TextBox).Assembly.GetType("System.Windows.Documents.CaretElement")
        ?.GetField("_blinkAnimationClock", BindingFlags.Instance | BindingFlags.NonPublic);
    private readonly TextBox query;
    private readonly DispatcherTimer timer = new();
    private Adorner caret;
    private bool pending;

    internal static void Attach(TextBox query)
    {
        if (blinkClock != null && AppDomain.CurrentDomain.IsFullyTrusted) _ = new SearchCaret(query);
    }

    private SearchCaret(TextBox query)
    {
        this.query = query;
        query.IsKeyboardFocusedChanged += (_, _) => Reset();
        query.IsVisibleChanged += (_, _) => Reset();
        query.SelectionChanged += (_, _) => Reset();
        timer.Tick += (_, _) => caret.Opacity = caret.Opacity == 0 ? 1 : 0;
    }

    private bool Active => query.IsVisible && query.IsKeyboardFocused && query.SelectionLength == 0;

    private void Reset()
    {
        timer.Stop();
        caret?.ClearValue(UIElement.OpacityProperty);
        caret = null;
        if (pending || !Active) return;
        // WPF attaches or restarts its animation after arranging the text view.
        pending = true;
        query.Dispatcher.BeginInvoke(DispatcherPriority.Input, new Action(Start));
    }

    private void Start()
    {
        pending = false;
        if (!Active || query.Template?.FindName("PART_ContentHost", query) is not ScrollViewer { Content: UIElement view }) return;
        var adorner = AdornerLayer.GetAdornerLayer(view)?.GetAdorners(view)?.FirstOrDefault(blinkClock.DeclaringType.IsInstanceOfType);
        // Windows supplies the interval through WPF. A non-blinking caret has no clock.
        if (adorner == null || blinkClock.GetValue(adorner) is not AnimationClock clock || clock.Controller == null ||
            !clock.Timeline.Duration.HasTimeSpan || clock.Timeline.Duration.TimeSpan <= TimeSpan.Zero) return;
        timer.Interval = TimeSpan.FromTicks(clock.Timeline.Duration.TimeSpan.Ticks / 2);
        clock.Controller.Stop();
        caret = adorner;
        timer.Start();
    }
}
