using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Media;
using System.Windows.Threading;
using Maccy.Windows;

internal static class LargeHistoryChecks
{
    [DllImport("user32.dll")] private static extern uint GetCaretBlinkTime();

    private static void CheckCaret(TextBox query)
    {
        uint interval = GetCaretBlinkTime();
        if (interval == 0 || interval == uint.MaxValue) return;
        var host = (ScrollViewer)query.Template.FindName("PART_ContentHost", query);
        var view = (UIElement)host.Content;
        var caret = AdornerLayer.GetAdornerLayer(view).GetAdorners(view).Single();
        // A permanently hidden or non-blinking caret would also eliminate the stall.
        var timer = Stopwatch.StartNew();
        while (caret.Opacity != 0 && timer.ElapsedMilliseconds < interval * 2L + 500) Program.Pump(10);
        if (caret.Opacity != 0) throw new InvalidOperationException("The search caret did not blink.");
        query.SelectAll();
        if (caret.Opacity != 1 || query.SelectedText != query.Text)
            throw new InvalidOperationException("Selecting text while the caret was hidden did not reset the blink.");
        Console.WriteLine("OK  The search caret blinks and resets on selection");
    }

    internal static void Run(string root)
    {
        var application = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
        var history = new History(root);
        var options = new Preferences { Limit = 1000, Hotkey = 0, Paused = true, HideTray = true, AutoPreview = false };
        history.Configure(options);
        using var controller = new Controller(application, history);
        var picker = application.Windows.OfType<Picker>().Single();
        void Layout()
        {
            picker.UpdateLayout();
            application.Dispatcher.Invoke(() => { }, DispatcherPriority.ContextIdle);
        }
        void Open() { controller.Open(); Layout(); }
        void Dismiss() { controller.Dismiss(); Layout(); }

        void Scroll(string stage, int steps)
        {
            if (!picker.Query.IsKeyboardFocused) throw new InvalidOperationException("Scroll test lost search focus.");
            var panel = FindPanel(picker.Results);
            // Cover the same distance with item and pixel scrolling. Include
            // dispatcher and compositor waits, especially the first caret blink.
            double step = panel.ExtentHeight * 3 / picker.Results.Items.Count;
            var times = new double[steps];
            var timer = new Stopwatch();
            for (int i = 0; i < steps; i++)
            {
                timer.Restart();
                panel.SetVerticalOffset(step * (i + 1));
                Layout();
                times[i] = timer.Elapsed.TotalMilliseconds;
            }
            if (panel.VerticalOffset <= 0 || panel.Children.Count >= 100) throw new InvalidOperationException("Scroll virtualization failed.");
            Array.Sort(times);
            double median = (times[steps / 2 - 1] + times[steps / 2]) / 2;
            Console.WriteLine($"Scroll {stage} ({steps} steps): median {median:F2} ms, p95 {times[steps * 95 / 100 - 1]:F2} ms, max {times[steps - 1]:F2} ms");
        }

        void Measure(string name, bool checkCaret = false)
        {
            Open();
            var panel = FindPanel(picker.Results);
            Console.WriteLine($"{name}: {picker.Results.Items.Count} entries, {panel.Children.Count} containers");
            if (picker.Results.Items.Count != 1000 || panel.Children.Count >= 100 || picker.Selected != history.Items[0])
                throw new InvalidOperationException("The picker must show the newest item and virtualize the rest of the history.");
            Dismiss();
            var open = new List<double>();
            var changed = new List<double>();
            var timer = new Stopwatch();
            for (int i = 0; i < 5; i++)
            {
                history.Used(history.Items[1]);
                timer.Restart();
                Open();
                changed.Add(timer.Elapsed.TotalMilliseconds);
                if (picker.Selected != history.Items[0] || !picker.Results.Items.Cast<Row>().Take(10)
                    .Select((row, index) => row.Entry == history.Items[index] && row.Key == (index < 9 ? (index + 1).ToString() : "")).All(ok => ok))
                    throw new InvalidOperationException("Reopening lost the most recent copy or its numbered shortcuts.");
                Dismiss();
            }
            for (int i = 0; i < 11; i++)
            {
                timer.Restart();
                Open();
                open.Add(timer.Elapsed.TotalMilliseconds);
                if (i < 10) Dismiss();
            }
            Scroll("after opening", 100);
            open.Sort();
            changed.Sort();
            Console.WriteLine($"Changed median {changed[2]:F2} ms, reopen median {open[5]:F2} ms");
            picker.Results.SelectedIndex = 999;
            picker.Results.ScrollIntoView(picker.Results.SelectedItem);
            Layout();
            if (picker.Results.ItemContainerGenerator.ContainerFromIndex(999) == null || picker.Selected != history.Items.Last())
                throw new InvalidOperationException("Jumping to the last row failed.");
            Dismiss();
            Open();
            if (panel.VerticalOffset != 0 || picker.Selected != history.Items[0]) throw new InvalidOperationException("History did not reset to the top.");
            picker.Query.SelectedText = "Entry";
            picker.Query.CaretIndex = picker.Query.Text.Length;
            Layout();
            Scroll("while filtering", 200);
            picker.Query.SelectAll();
            picker.Query.Clear();
            Layout();
            Scroll("after clearing search", 200);
            picker.Query.Text = "Entry 0999";
            Layout();
            if (picker.Results.Items.Count != 1 || picker.Selected != history.Items.Last())
                throw new InvalidOperationException("Search did not reach the last entry.");
            if (checkCaret) CheckCaret(picker.Query);
            Dismiss();
        }

        // Seed the in-memory index in bulk to exclude 1,000 encrypted commits from these UI checks.
        var items = (List<Entry>)history.Items;
        for (int i = 0; i < 1000; i++)
            items.Add(new Entry { Kind = "Text", Title = $"Entry {i:D4} " + new string('x', 400), Last = 1000 - i, Source = "Fixture" });
        Measure("Text", checkCaret: true);
        var icons = options.Copy();
        icons.ShowAppIcons = true;
        history.Configure(icons);
        Measure("Missing source icons");
        var image = new Clip();
        using (var picture = new System.Drawing.Bitmap(1600, 800))
        using (var stream = new MemoryStream())
        {
            picture.Save(stream, System.Drawing.Imaging.ImageFormat.Png);
            image.Parts.Add(ClipFormat.Png, stream.ToArray());
        }
        history.Clear(true);
        history.Configure(options);
        history.Add(image, "Fixture");
        var original = history.Items[0];
        original.RecognizedText = "";
        var text = items;
        items = (List<Entry>)history.Items;
        items.AddRange(text.Skip(1));
        for (int i = 4; i < 1000; i += 4)
        {
            var copy = original.Copy();
            copy.Id = Guid.NewGuid();
            copy.Last = items[i].Last;
            File.Copy(Path.Combine(root, original.Id.ToString("N") + ".clip"), Path.Combine(root, copy.Id.ToString("N") + ".clip"));
            items[i] = copy;
        }
        Measure("25% wide images");
        Open();
        controller.Pin();
        picker.Results.SelectedIndex = 1;
        var moved = picker.Selected.Id;
        controller.Pin();
        controller.MovePin(-1);
        Layout();
        if (picker.Selected?.Id != moved || picker.Results.SelectedIndex != 0 || ((Row)picker.Results.Items[2]).Key != "1")
            throw new InvalidOperationException("Reordering pins changed selection or numbered shortcuts.");
        picker.Results.ScrollIntoView(picker.Results.Items[999]);
        Layout();
        Dismiss();
        Open();
        if (picker.Results.SelectedIndex != 2 || FindPanel(picker.Results).VerticalOffset != 0)
            throw new InvalidOperationException("Reopening must show the top pins and select the first unpinned row.");
        picker.Mark(picker.Selected);
        picker.Query.Text = "Entry 0999";
        picker.Mark(picker.Selected);
        picker.Query.Clear();
        if (((Row)picker.Results.Items[2]).StackIndex != 1 || ((Row)picker.Results.Items[999]).StackIndex != 2)
            throw new InvalidOperationException("Filtering lost the stack order.");
        Dismiss();
        var bottom = options.Copy();
        bottom.PinsAtBottom = true;
        history.Configure(bottom);
        Open();
        if (picker.Results.SelectedIndex != 0 || ((Row)picker.Results.Items[998]).Entry.Id != moved ||
            picker.Results.Items.Cast<Row>().Any(row => row.StackIndex != 0))
            throw new InvalidOperationException("Reopening failed to reset marks or honor changed pin placement.");
        Console.WriteLine("OK  Large-history selection, pin order, stack and preferences");
        Dismiss();
        controller.Dispose();
        application.Shutdown();
    }

    private static VirtualizingStackPanel FindPanel(DependencyObject root)
    {
        if (root is VirtualizingStackPanel panel) return panel;
        for (int i = 0; i < VisualTreeHelper.GetChildrenCount(root); i++)
            if (FindPanel(VisualTreeHelper.GetChild(root, i)) is { } child) return child;
        return null;
    }
}
