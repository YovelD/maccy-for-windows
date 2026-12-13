using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Controls.Primitives;
using Forms = System.Windows.Forms;

namespace Maccy.Windows;

internal sealed class Row
{
    public History History { get; set; }
    public string Query { get; set; }
    public SearchMode MatchedBy { get; set; }
    public bool HasThumbnail => Entry.Thumbnail != null;
    public int ImageHeight => History.Options.ThumbnailHeight;
    public ImageSource Thumbnail => History.Thumbnail(Entry);
    public ImageSource AppIcon => History.Options.ShowAppIcons ? Appearance.SourceIcon(Entry) : null;
    public SolidColorBrush Swatch => History.Options.HideSwatches || HasThumbnail ? null : Appearance.HexSwatch(Entry.Title);
    public Entry Entry { get; set; }
    public string Key { get; set; }
    public int StackIndex { get; set; }
    public string Shortcut => StackIndex > 0 ? string.Format(L.T("Stack {0}"), StackIndex) : string.IsNullOrEmpty(Key) ? "" : ShortcutLabel;
    private string ShortcutLabel => (Key is "n" or "u" ? "Alt+" : "Ctrl+") + Key.ToUpperInvariant();
    public string Tip => Entry.Title + "\n" + L.T(Entry.Kind) + (Entry.Pin != null ? L.T(" · Pinned") : "") +
        (string.IsNullOrEmpty(Entry.Source) ? "" : " · " + Entry.Source);
    public bool ShowSymbol => Entry.Pin != null || !History.Options.HideTypeIcons;
    public string Symbol => Entry.Pin != null ? "\uE718" : Entry.Kind switch
        { "Files" => "\uE8B7", "Image" => "\uEB9F", "Rich text" => "\uE8E9", _ => "\uE8D2" };
}

public partial class Picker : Window
{
    private readonly Controller app;
    private readonly System.Windows.Threading.DispatcherTimer previewTimer = new();
    private bool? manualPreview;
    private double listWidth, dragWidth;
    private int dragX;
    private Entry displayed;
    private Point pressPoint;
    private System.Drawing.Point lastPointer;
    private Guid? pressedPin;
    private readonly MenuItem editAction;
    private bool refreshing;
    private readonly ContextMenu menu = new();
    private readonly List<Guid> marked = new();
    private readonly List<MenuItem> pinActions = new();
    private Size initialResize;
    internal bool Confirming { get; set; }
    internal bool IsPreviewOpen => PreviewPane.Visibility == Visibility.Visible;
    internal Entry Selected => (Results.SelectedItem as Row)?.Entry;
    internal IntPtr Handle => new WindowInteropHelper(this).EnsureHandle();

    internal Picker(Controller app)
    {
        this.app = app;
        InitializeComponent();
        SourceInitialized += (_, _) => HwndSource.FromHwnd(Handle).AddHook(WatchUserResize);
        previewTimer.Tick += (_, _) => { previewTimer.Stop(); ShowPreview(); };
        IsVisibleChanged += (_, _) => { if (!IsVisible) manualPreview = null; SchedulePreview(); };
        AddAction("Pin / unpin", "Alt+P", () => app.Pin());
        editAction = AddAction("Edit item…", "Ctrl+F2", app.EditItem);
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

    private IntPtr WatchUserResize(IntPtr hwnd, int message, IntPtr wParam, IntPtr lParam, ref bool handled)
    {
        if (message == 0x0231) initialResize = RenderSize; // WM_ENTERSIZEMOVE
        if (message == 0x0232 && RenderSize != initialResize) // WM_EXITSIZEMOVE
        {
            var options = app.History.Options.Copy();
            if (ActualWidth != initialResize.Width)
            {
                listWidth = IsPreviewOpen ? Math.Max(250, ActualWidth - PreviewPane.Width) : ActualWidth;
                options.PickerWidth = (int)Math.Round(listWidth);
            }
            if (ActualHeight != initialResize.Height) options.PickerHeight = (int)Math.Round(ActualHeight);
            app.History.Configure(options);
        }
        return IntPtr.Zero;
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
        System.Windows.Automation.AutomationProperties.SetName(PreviewGrip, L.T("Preview pane width"));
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
        if (!IsVisible || Selected == null || Confirming || menu.IsOpen || manualPreview == false ||
            (manualPreview == null && !app.History.Options.AutoPreview))
        {
            HidePreview();
            return;
        }
        if (manualPreview == true || IsPreviewOpen) { ShowPreview(); return; }
        previewTimer.Interval = TimeSpan.FromMilliseconds(app.History.Options.Delay ?? 1500);
        previewTimer.Start();
    }

    internal void TogglePreview()
    {
        manualPreview = !IsPreviewOpen;
        SchedulePreview();
        Query.Focus();
    }

    private void ShowPreview()
    {
        if (!IsVisible || Selected == null || Confirming || menu.IsOpen) return;
        if (!IsPreviewOpen)
        {
            listWidth = Width;
            PreviewPane.Visibility = Visibility.Visible;
            SizePreview(app.History.Options.PaneWidth);
        }
        if (displayed != Selected)
        {
            displayed = Selected;
            PreviewBody.Content = app.PreviewContent(displayed);
        }
    }

    private void HidePreview()
    {
        if (!IsPreviewOpen) return;
        PreviewPane.Visibility = Visibility.Collapsed;
        PreviewBody.Content = null;
        displayed = null;
        Width = listWidth;
    }

    private void SizePreview(double preferred)
    {
        var area = Forms.Screen.FromHandle(Handle).WorkingArea;
        double scale = VisualTreeHelper.GetDpi(this).DpiScaleX;
        double available = area.Width / scale;
        PreviewPane.Width = Math.Min(Math.Max(200, preferred), Math.Max(1, available - 240));
        Width = Math.Min(available, listWidth + PreviewPane.Width);
        if (Desktop.GetWindowRect(Handle, out var rect) && rect.Left + Width * scale > area.Right)
            Desktop.SetWindowPos(Handle, IntPtr.Zero, area.Right - (int)Math.Ceiling(Width * scale), rect.Top, 0, 0, 0x15);
    }
    private void PreviewResizeStarted(object sender, DragStartedEventArgs e)
    {
        dragWidth = PreviewPane.Width;
        dragX = Forms.Cursor.Position.X;
    }
    private void PreviewResized(object sender, DragDeltaEventArgs e) =>
        SizePreview(dragWidth + (Forms.Cursor.Position.X - dragX) / VisualTreeHelper.GetDpi(this).DpiScaleX);
    private void PreviewResizeCompleted(object sender, DragCompletedEventArgs e)
    {
        if (e.Canceled) { SizePreview(dragWidth); return; }
        var options = app.History.Options.Copy();
        options.PreviewWidth = (int)Math.Round(PreviewPane.Width);
        app.History.Configure(options);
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
        editAction.IsEnabled = Selected?.CanEdit == true;
        foreach (var item in pinActions) item.IsEnabled = Selected?.Pin != null;
        menu.PlacementTarget = MenuButton;
        menu.Placement = System.Windows.Controls.Primitives.PlacementMode.Bottom;
        menu.IsOpen = true;
        SchedulePreview();
    }

    internal void Present(IntPtr destination = default, System.Drawing.Rectangle? trayBounds = null)
    {
        manualPreview = null;
        HidePreview();
        marked.Clear();
        Query.Clear();
        Refresh(null);
        var point = Forms.Cursor.Position;
        lastPointer = point;
        var options = app.History.Options;
        if (trayBounds.HasValue) point = trayBounds.Value.Location;
        var monitor = Forms.Screen.AllScreens.FirstOrDefault(screen => screen.DeviceName == options.Screen)
            ?? (options.Position == 2 && destination != IntPtr.Zero ? Forms.Screen.FromHandle(destination) : Forms.Screen.FromPoint(point));
        var area = monitor.WorkingArea;
        // Move the hidden HWND onto the target monitor first to obtain its effective DPI.
        Desktop.SetWindowPos(Handle, IntPtr.Zero, area.Left, area.Top, 0, 0, 0x15);
        var scale = VisualTreeHelper.GetDpi(this);
        double panelWidth = Math.Min(options.PickerWidth ?? 450, area.Width / scale.DpiScaleX);
        Width = panelWidth;
        double rowsHeight = Results.Items.Cast<Row>().Sum(row => row.HasThumbnail ? Math.Max(34, row.ImageHeight + 10) : 34);
        Height = Math.Min(Math.Min(Math.Max(205, rowsHeight + 127), options.PickerHeight ?? 800), area.Height / scale.DpiScaleY);
        int width = (int)Math.Ceiling(Width * scale.DpiScaleX), height = (int)Math.Ceiling(Height * scale.DpiScaleY);
        if (options.Position == 1 || options.Position == 2 || options.Position == 4)
            point = new System.Drawing.Point(area.Left + (area.Width - width) / 2, area.Top + (area.Height - height) / 2);
        if (options.Position == 2 && destination != IntPtr.Zero && Desktop.GetWindowRect(destination, out var rect))
            point = new System.Drawing.Point((rect.Left + rect.Right - width) / 2, (rect.Top + rect.Bottom - height) / 2);
        if (options.Position == 3)
            point = new System.Drawing.Point(area.Left > monitor.Bounds.Left ? area.Left : area.Right - width,
                area.Top > monitor.Bounds.Top ? area.Top : area.Bottom - height);
        if (trayBounds is { } icon && monitor.Bounds.IntersectsWith(icon))
            point = new System.Drawing.Point(icon.Left + (icon.Width - width) / 2,
                icon.Bottom + height <= area.Bottom ? icon.Bottom : icon.Top - height);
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
        var pinned = Search.Filter(history.Items.Where(item => item.Pin != null), Query.Text, options.Search, out var pinMode)
            .Select(item => new Row { History = history, Entry = item, Key = item.Pin, Query = Query.Text, MatchedBy = pinMode }).ToList();
        var recent = Search.Filter(History.Sort(history.Items.Where(item => item.Pin == null), options.Sort), Query.Text, options.Search, out var itemMode)
            .Select((item, index) => new Row { History = history, Entry = item, Key = index < 9 ? (index + 1).ToString() : "",
                Query = Query.Text, MatchedBy = itemMode }).ToList();
        List<Row> rows = (options.PinsAtBottom ? recent.Concat(pinned) : pinned.Concat(recent)).ToList();
        marked.RemoveAll(id => !history.Items.Any(item => item.Id == id));
        foreach (var row in rows) row.StackIndex = marked.IndexOf(row.Entry.Id) + 1;
        refreshing = true;
        Results.ItemsSource = rows;
        Results.SelectedItem = rows.FirstOrDefault(row => row.Entry.Id == keep)
            ?? (Query.Text.Length == 0 ? recent.FirstOrDefault() : null) ?? rows.FirstOrDefault();
        refreshing = false;
        SchedulePreview();
        if (Results.SelectedItem != null) Results.ScrollIntoView(Results.SelectedItem);
        Placeholder.Visibility = Query.Text == "" ? Visibility.Visible : Visibility.Hidden;
        // Keep the text box focusable for keyboard and IME input while the field is hidden.
        bool showSearch = options.SearchField == SearchFieldMode.Always ||
            (options.SearchField == SearchFieldMode.DuringSearch && Query.Text.Length > 0);
        SearchPanel.Height = showSearch ? double.NaN : 0;
        SearchPanel.Margin = showSearch ? new Thickness(12, 3, 12, 8) : new Thickness(0);
        PickerTitle.Visibility = options.HideTitle ? Visibility.Collapsed : Visibility.Visible;
        Footer.Visibility = options.HideFooter ? Visibility.Collapsed : Visibility.Visible;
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
    { if (ActionButton != null && !refreshing) { ActionButton.IsEnabled = Selected != null; SchedulePreview(); AnnounceSelection(); } }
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

    private Row RowAt(object source) => source is DependencyObject element &&
        ItemsControl.ContainerFromElement(Results, element) is ListBoxItem item ? item.DataContext as Row : null;

    private void StartRowGesture(object sender, MouseButtonEventArgs e)
    {
        var row = RowAt(e.OriginalSource);
        pressedPin = Query.Text == "" && row?.Entry.Pin != null && Keyboard.Modifiers == ModifierKeys.None ? row.Entry.Id : null;
        pressPoint = e.GetPosition(Results);
    }

    private void RowMoved(object sender, MouseEventArgs e)
    {
        var row = RowAt(e.OriginalSource);
        if (e.LeftButton == MouseButtonState.Released)
        {
            pressedPin = null;
            var position = Forms.Cursor.Position;
            if (position == lastPointer) return;
            lastPointer = position;
            if (row != null && !Confirming) Results.SelectedItem = row;
            return;
        }
        if (!pressedPin.HasValue) return;
        var delta = e.GetPosition(Results) - pressPoint;
        if (Math.Abs(delta.X) < SystemParameters.MinimumHorizontalDragDistance &&
            Math.Abs(delta.Y) < SystemParameters.MinimumVerticalDragDistance) return;
        var data = new DataObject("Maccy.Pin", pressedPin.Value.ToString());
        try { DragDrop.DoDragDrop(Results, data, DragDropEffects.Move); }
        finally { pressedPin = null; }
    }

    private bool CanDropPin(DragEventArgs e) => pressedPin.HasValue && Query.Text == "" && RowAt(e.OriginalSource)?.Entry.Pin != null &&
        e.Data.GetDataPresent("Maccy.Pin", false);

    private void PinDragOver(object sender, DragEventArgs e)
    {
        e.Effects = CanDropPin(e) ? DragDropEffects.Move : DragDropEffects.None;
        e.Handled = true;
    }

    private void PinDropped(object sender, DragEventArgs e)
    {
        if (CanDropPin(e))
        {
            var pins = app.History.Items.Where(item => item.Pin != null).Select(item => item.Id).ToList();
            var id = pressedPin.Value;
            app.History.MovePin(id, pins.IndexOf(RowAt(e.OriginalSource).Entry.Id) - pins.IndexOf(id));
            Refresh(id);
        }
        e.Handled = true;
    }

    private void AnnounceSelection()
    {
        if (Selected == null || !System.Windows.Automation.Peers.AutomationPeer.ListenerExists(
            System.Windows.Automation.Peers.AutomationEvents.Notification)) return;
        var peer = System.Windows.Automation.Peers.UIElementAutomationPeer.CreatePeerForElement(Results);
        peer?.RaiseNotificationEvent(System.Windows.Automation.AutomationNotificationKind.Other,
            System.Windows.Automation.AutomationNotificationProcessing.MostRecent,
            string.Format(L.T("{0}, {1} of {2}"), Selected.Title, Results.SelectedIndex + 1, Results.Items.Count), "HistorySelection");
    }

    private void SelectRow(int index)
    {
        Results.SelectedIndex = index;
        if (Selected != null) Results.ScrollIntoView(Results.SelectedItem);
    }

    private void OnKey(object sender, KeyEventArgs args)
    {
        var key = args.Key == Key.System ? args.SystemKey : args.Key;
        var mods = Keyboard.Modifiers;
        bool alt = mods.HasFlag(ModifierKeys.Alt), ctrl = mods.HasFlag(ModifierKeys.Control);
        // AltGr produces printable search characters on international layouts.
        if (ctrl && alt && Keyboard.IsKeyDown(Key.RightAlt) && !app.History.Options.Opening.Matches(key, mods)) return;
        if (app.History.Options.Pinning.Matches(key, mods)) app.Pin();
        else if (app.History.Options.Deleting.Matches(key, mods)) app.Delete();
        else if (app.History.Options.Previewing.Matches(key, mods)) app.Preview();
        else if (key == Key.Escape) app.Dismiss();
        else if (PreviewPane.IsKeyboardFocusWithin || (Keyboard.FocusedElement is Button && key == Key.Enter)) return;
        else if (key == Key.Enter) UseMarkedOrSelected(mods);
        else if (ctrl && key == Key.Space) Mark(Selected);
        else if (ctrl && key == Key.F2) app.EditItem();
        else if (mods == (ModifierKeys.Control | ModifierKeys.Shift) && (key == Key.Delete || key == Key.Back)) app.Clear(key == Key.Back);
        else if (alt && (key == Key.Up || key == Key.Down)) app.MovePin(key == Key.Up ? -1 : 1);
        else if (mods == ModifierKeys.Control && key == Key.OemComma) app.Settings();
        else if (mods == ModifierKeys.Control && key == Key.U) Query.Clear();
        else if (key == Key.PageUp || key == Key.PageDown)
        {
            Query.Focus();
            if (Results.Items.Count > 0) SelectRow(key == Key.PageDown ? Results.Items.Count - 1 : 0);
        }
        else if (key == Key.Up || key == Key.Down || (mods == ModifierKeys.Control && (key == Key.N || key == Key.P)))
        {
            bool previous = key == Key.Up || key == Key.P;
            int index = Results.SelectedIndex + (previous ? -1 : 1);
            if (Results.Items.Count == 0) MenuButton.Focus();
            else if (ActionButton.IsKeyboardFocused || MenuButton.IsKeyboardFocused)
            {
                if (!previous && ActionButton.IsKeyboardFocused) MenuButton.Focus();
                else if (previous && MenuButton.IsKeyboardFocused && ActionButton.IsVisible) ActionButton.Focus();
                else { Query.Focus(); SelectRow(previous ? Results.Items.Count - 1 : 0); }
            }
            else if (index >= Results.Items.Count && ActionButton.IsVisible) ActionButton.Focus();
            else if (index < 0 || index >= Results.Items.Count) MenuButton.Focus();
            else SelectRow(index);
        }
        else if (alt || ctrl)
        {
            string shortcut = key >= Key.D1 && key <= Key.D9 ? (key - Key.D0).ToString() :
                key >= Key.A && key <= Key.Z ? ((char)('a' + key - Key.A)).ToString() : null;
            var row = Results.Items.Cast<Row>().FirstOrDefault(candidate => (shortcut != null && candidate.Key == shortcut) || Shortcut.MatchesSymbol(candidate.Key, key, mods));
            if (row == null) return;
            app.Choose(row.Entry, mods);
        }
        else return;
        args.Handled = true;
    }
}
