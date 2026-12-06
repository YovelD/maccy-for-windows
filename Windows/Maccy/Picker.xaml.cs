using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using Forms = System.Windows.Forms;

namespace Maccy.Windows;

internal sealed class Row
{
    public Entry Entry { get; set; }
    public string Key { get; set; }
    public int StackIndex { get; set; }
    public string Shortcut => StackIndex > 0 ? string.Format(L.T("Stack {0}"), StackIndex) : string.IsNullOrEmpty(Key) ? "" : "Ctrl+" + Key.ToUpperInvariant();
    public string Tip => Entry.Title + "\n" + L.T(Entry.Kind) + (Entry.Pin != null ? L.T(" · Pinned") : "") +
        (string.IsNullOrEmpty(Entry.Source) ? "" : " · " + Entry.Source);
    public string Symbol => Entry.Pin != null ? "\uE718" : Entry.Kind switch
        { "Files" => "\uE8B7", "Image" => "\uEB9F", "Rich text" => "\uE8E9", _ => "\uE8D2" };
}

public partial class Picker : Window
{
    private readonly Controller app;
    private readonly System.Windows.Threading.DispatcherTimer previewTimer = new();
    private readonly System.Windows.Controls.Primitives.Popup preview = new() { AllowsTransparency = true, Focusable = false };
    private readonly ContextMenu menu = new();
    private readonly List<Guid> marked = new();
    private readonly List<MenuItem> pinActions = new();
    internal bool Confirming { get; set; }
    internal bool IsPreviewOpen => preview.IsOpen;
    internal Entry Selected => (Results.SelectedItem as Row)?.Entry;
    internal IntPtr Handle => new WindowInteropHelper(this).EnsureHandle();

    internal Picker(Controller app)
    {
        this.app = app;
        InitializeComponent();
        preview.PlacementTarget = this;
        preview.Placement = System.Windows.Controls.Primitives.PlacementMode.Right;
        previewTimer.Tick += (_, _) => {
            previewTimer.Stop();
            if (!IsVisible || Selected == null || Confirming || menu.IsOpen) return;
            preview.Child = new Border { Width = 330, Height = 240, BorderBrush = SystemColors.ActiveBorderBrush,
                BorderThickness = new Thickness(1), Background = SystemColors.WindowBrush, Child = app.PreviewContent(Selected) };
            preview.IsOpen = true;
        };
        IsVisibleChanged += (_, _) => SchedulePreview();
        AddAction("Pin / unpin", "Alt+P", () => app.Pin());
        pinActions.Add(AddAction("Edit pin…", "Ctrl+F2", () => app.EditPin()));
        pinActions.Add(AddAction("Move pin up", "Alt+Up", () => app.MovePin(-1)));
        pinActions.Add(AddAction("Move pin down", "Alt+Down", () => app.MovePin(1)));
        AddAction("Mark / unmark for stack", "Ctrl+Space", () => Mark(Selected));
        AddAction("Preview…", "F2", () => app.Preview());
        AddAction("Delete item", "Alt+Delete", () => app.Delete());
        menu.Items.Add(new Separator());
        AddAction("Clear unpinned…", "Ctrl+Shift+Delete", () => app.Clear(false));
        AddAction("Clear all…", "Ctrl+Shift+Backspace", () => app.Clear(true));
        AddAction("Preferences…", "Ctrl+,", () => app.Settings());
        AddAction("Quit Maccy", "", app.Quit);
        UpdateLabels();
        PreviewKeyDown += OnKey;
        menu.Closed += (_, _) => SchedulePreview();
        Deactivated += (_, _) => { if (!menu.IsOpen && !Confirming) Hide(); };
    }

    private MenuItem AddAction(string title, string keys, Action action)
    {
        var item = new MenuItem { Header = title, Tag = title, InputGestureText = keys };
        item.Click += (_, _) => action();
        menu.Items.Add(item);
        return item;
    }
    internal void UpdateLabels()
    {
        Placeholder.Text = L.T("Search clipboard history");
        System.Windows.Automation.AutomationProperties.SetName(Query, Placeholder.Text);
        System.Windows.Automation.AutomationProperties.SetName(Results, L.T("Clipboard history"));
        System.Windows.Automation.AutomationProperties.SetName(MenuButton, L.T("History menu"));
        MenuButton.ToolTip = L.T("History menu");
        foreach (var item in menu.Items.OfType<MenuItem>())
        {
            var title = (string)item.Tag;
            item.Header = L.T(title);
            if (title == "Pin / unpin") item.InputGestureText = app.History.Options.Pinning.ToString();
            if (title == "Delete item") item.InputGestureText = app.History.Options.Deleting.ToString();
            if (title == "Preview…") item.InputGestureText = app.History.Options.Previewing.ToString();
        }
    }

    private void SchedulePreview()
    {
        previewTimer.Stop();
        preview.IsOpen = false;
        preview.Child = null;
        if (!IsVisible || !app.History.Options.AutoPreview || Selected == null || Confirming || menu.IsOpen) return;
        previewTimer.Interval = TimeSpan.FromMilliseconds(app.History.Options.Delay ?? 500);
        previewTimer.Start();
    }
    private void DragTitle(object sender, MouseButtonEventArgs e)
    {
        if (e.LeftButton != MouseButtonState.Pressed || app.History.Options.Position != 4) return;
        DragMove();
        if (!Desktop.GetWindowRect(Handle, out var rect)) return;
        var area = Forms.Screen.FromHandle(Handle).WorkingArea;
        var options = app.History.Options.Copy();
        options.LastX = rect.Left - area.Left;
        options.LastY = rect.Top - area.Top;
        app.History.Configure(options);
    }
    private void OpenMenu(object sender, RoutedEventArgs args)
    {
        foreach (var item in pinActions) item.IsEnabled = Selected?.Pin != null;
        menu.PlacementTarget = MenuButton;
        menu.Placement = System.Windows.Controls.Primitives.PlacementMode.Bottom;
        menu.IsOpen = true;
        SchedulePreview();
    }

    internal void Present(IntPtr destination = default)
    {
        marked.Clear();
        Query.Clear();
        Refresh(null);
        var point = Forms.Cursor.Position;
        var options = app.History.Options;
        var monitor = Forms.Screen.AllScreens.FirstOrDefault(screen => screen.DeviceName == options.Screen)
            ?? (options.Position == 2 && destination != IntPtr.Zero ? Forms.Screen.FromHandle(destination) : Forms.Screen.FromPoint(point));
        var area = monitor.WorkingArea;
        // Move the hidden HWND onto the target monitor first to obtain its effective DPI.
        Desktop.SetWindowPos(Handle, IntPtr.Zero, area.Left, area.Top, 0, 0, 0x15);
        var scale = VisualTreeHelper.GetDpi(this);
        double panelWidth = Math.Min(446, area.Width / scale.DpiScaleX);
        Width = panelWidth;
        Height = Math.Min(Math.Max(205, Math.Min(12, Results.Items.Count) * 34 + 127), area.Height / scale.DpiScaleY);
        int width = (int)Math.Ceiling(Width * scale.DpiScaleX), height = (int)Math.Ceiling(Height * scale.DpiScaleY);
        if (options.Position == 1 || options.Position == 2 || options.Position == 4)
            point = new System.Drawing.Point(area.Left + (area.Width - width) / 2, area.Top + (area.Height - height) / 2);
        if (options.Position == 2 && destination != IntPtr.Zero && Desktop.GetWindowRect(destination, out var rect))
            point = new System.Drawing.Point((rect.Left + rect.Right - width) / 2, (rect.Top + rect.Bottom - height) / 2);
        if (options.Position == 3)
            point = new System.Drawing.Point(area.Left > monitor.Bounds.Left ? area.Left : area.Right - width,
                area.Top > monitor.Bounds.Top ? area.Top : area.Bottom - height);
        if (options.Position == 4 && options.LastX.HasValue && options.LastY.HasValue)
            point = new System.Drawing.Point(area.Left + options.LastX.Value, area.Top + options.LastY.Value);
        int x = Math.Max(area.Left, Math.Min(point.X, area.Right - (int)Math.Ceiling(Width * scale.DpiScaleX)));
        int y = Math.Max(area.Top, Math.Min(point.Y, area.Bottom - (int)Math.Ceiling(Height * scale.DpiScaleY)));
        Desktop.SetWindowPos(Handle, IntPtr.Zero, x, y, 0, 0, 0x15);
        Show();
        Activate();
        Desktop.SetForegroundWindow(Handle);
        Query.Focus();
    }

    internal void Refresh(Guid? keep)
    {
        var history = app.History;
        var options = history.Options;
        var pinned = Search.Filter(history.Items.Where(item => item.Pin != null), Query.Text, options.Search)
            .Select(item => new Row { Entry = item, Key = item.Pin }).ToList();
        var recent = Search.Filter(History.Sort(history.Items.Where(item => item.Pin == null), options.Sort), Query.Text, options.Search)
            .Select((item, index) => new Row { Entry = item, Key = index < 9 ? (index + 1).ToString() : "" }).ToList();
        List<Row> rows = (options.PinsAtBottom ? recent.Concat(pinned) : pinned.Concat(recent)).ToList();
        marked.RemoveAll(id => !history.Items.Any(item => item.Id == id));
        foreach (var row in rows) row.StackIndex = marked.IndexOf(row.Entry.Id) + 1;
        Results.ItemsSource = rows;
        Results.SelectedItem = rows.FirstOrDefault(row => row.Entry.Id == keep)
            ?? (Query.Text.Length == 0 ? recent.FirstOrDefault() : null) ?? rows.FirstOrDefault();
        if (Results.SelectedItem != null) Results.ScrollIntoView(Results.SelectedItem);
        Placeholder.Visibility = Query.Text == "" ? Visibility.Visible : Visibility.Hidden;
        Empty.Text = L.T(Query.Text != "" ? "No matching items" : options.Paused ? "Clipboard capture is paused" : "Copy something to start your history");
        Empty.Visibility = rows.Count == 0 ? Visibility.Visible : Visibility.Hidden;
        Count.Text = (options.Paused ? L.T("Paused · ") : "") + rows.Count + L.T(rows.Count == 1 ? " item" : " items");
        ActionButton.Content = L.T(options.PasteByDefault ? "Paste  ↵" : "Copy  ↵");
        if (marked.Count > 0)
        {
            Count.Text = string.Format(L.T("{0} marked · Ctrl+Space to toggle"), marked.Count);
            ActionButton.Content = marked.Count > 1 ? L.T("Start stack  ↵") : ActionButton.Content;
        }
        ActionButton.IsEnabled = marked.Count > 0 || Selected != null;
    }
    private void QueryChanged(object sender, TextChangedEventArgs args) { if (IsInitialized) Refresh(null); }
    private void SelectionChanged(object sender, SelectionChangedEventArgs args)
    { if (ActionButton != null) { ActionButton.IsEnabled = Selected != null; SchedulePreview(); } }
    internal void Mark(Entry entry)
    {
        if (entry == null) return;
        if (!marked.Remove(entry.Id)) marked.Add(entry.Id);
        Refresh(entry.Id);
    }

    internal void AfterEditing(Guid id)
    {
        Query.Clear();
        Refresh(id);
        Query.Focus();
    }

    private async void UseMarkedOrSelected(ModifierKeys modifiers)
    {
        if (marked.Count == 0) { app.Choose(Selected, modifiers); return; }
        var entries = marked.Select(id => app.History.Items.First(item => item.Id == id)).ToList();
        await app.ChooseEntries(entries, modifiers);
    }
    private void UseSelected(object sender, RoutedEventArgs args) => UseMarkedOrSelected(Keyboard.Modifiers);
    private void RowClicked(object sender, MouseButtonEventArgs args)
    {
        if (args.OriginalSource is DependencyObject source && ItemsControl.ContainerFromElement(Results, source) is ListBoxItem item)
        {
            if (Keyboard.Modifiers == ModifierKeys.Control) Mark(((Row)item.DataContext).Entry);
            else UseMarkedOrSelected(Keyboard.Modifiers);
        }
    }

    private void OnKey(object sender, KeyEventArgs args)
    {
        var key = args.Key == Key.System ? args.SystemKey : args.Key;
        var mods = Keyboard.Modifiers;
        bool alt = mods.HasFlag(ModifierKeys.Alt), ctrl = mods.HasFlag(ModifierKeys.Control);
        if (app.History.Options.Pinning.Matches(key, mods)) app.Pin();
        else if (app.History.Options.Deleting.Matches(key, mods)) app.Delete();
        else if (app.History.Options.Previewing.Matches(key, mods)) app.Preview();
        else if (key == Key.Escape) app.Dismiss();
        else if (key == Key.Enter) UseMarkedOrSelected(mods);
        else if (ctrl && key == Key.Space) Mark(Selected);
        else if (ctrl && key == Key.F2) app.EditPin();
        else if (mods == (ModifierKeys.Control | ModifierKeys.Shift) && (key == Key.Delete || key == Key.Back)) app.Clear(key == Key.Back);
        else if (alt && (key == Key.Up || key == Key.Down)) app.MovePin(key == Key.Up ? -1 : 1);
        else if (ctrl && key == Key.OemComma) app.Settings();
        else if (key == Key.Up || key == Key.Down)
        {
            Results.SelectedIndex = Math.Min(Results.Items.Count - 1, Math.Max(0, Results.SelectedIndex + (key == Key.Up ? -1 : 1)));
            if (Selected != null) Results.ScrollIntoView(Results.SelectedItem);
        }
        else if (alt || ctrl)
        {
            string shortcut = key >= Key.D1 && key <= Key.D9 ? (key - Key.D0).ToString() :
                key >= Key.A && key <= Key.Z ? ((char)('a' + key - Key.A)).ToString() : null;
            var row = Results.Items.Cast<Row>().FirstOrDefault(candidate => shortcut != null && candidate.Key == shortcut);
            if (row == null) return;
            app.Choose(row.Entry, mods);
        }
        else return;
        args.Handled = true;
    }
}
