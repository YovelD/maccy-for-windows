using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.ComponentModel;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Controls.Primitives;
using Forms = System.Windows.Forms;

namespace Maccy.Windows;

internal sealed class Row : INotifyPropertyChanged
{
    public event PropertyChangedEventHandler PropertyChanged;
    private string key;
    public History History { get; set; }
    public string Query { get; set; }
    public SearchMode MatchedBy { get; set; }
    public bool HasThumbnail => Entry.Thumbnail != null;
    public int ImageHeight => History.Options.ThumbnailHeight;
    public bool ShowAppIcon => History.Options.ShowAppIcons && (Entry.SourcePath != null || !string.IsNullOrEmpty(Entry.Source));
    public ImageSource AppIcon => Appearance.SourceIcon(Entry);
    public SolidColorBrush Swatch => History.Options.HideSwatches || HasThumbnail ? null : Appearance.HexSwatch(Entry.Title);
    public Entry Entry { get; set; }
    public string Key
    {
        get => key;
        set
        {
            if (value == key) return;
            key = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Shortcut)));
        }
    }
    public int StackIndex { get; set; }
    public string Shortcut => StackIndex > 0 ? string.Format(L.T("Stack {0}"), StackIndex) : string.IsNullOrEmpty(Key) ? "" : ShortcutLabel;
    private string ShortcutLabel => (Key is "n" or "u" ? "Alt+" : "Ctrl+") + Key.ToUpperInvariant();
    public string Tip => Entry.Title + "\n" + L.T(Entry.Kind) + (Entry.Pin != null ? L.T(" · Pinned") : "") +
        (string.IsNullOrEmpty(Entry.Source) ? "" : " · " + Entry.Source);
    public string Symbol => Entry.Pin != null ? "\uE718" : History.Options.HideTypeIcons ? "" : Entry.Kind switch
        { "Files" => "\uE8B7", "Image" => "\uEB9F", "Rich text" => "\uE8E9",
          "Text" when Entry.Title.StartsWith("https://", StringComparison.OrdinalIgnoreCase) ||
                      Entry.Title.StartsWith("http://", StringComparison.OrdinalIgnoreCase) => "\uE71B",
          _ => "\uE8E4" };
}

public partial class Picker : Window
{
    private readonly Controller app;
    private readonly System.Windows.Threading.DispatcherTimer previewTimer = new();
    private readonly System.Windows.Threading.DispatcherTimer thumbnailTimer = new() { Interval = TimeSpan.FromMilliseconds(100) };
    private readonly HashSet<Image> pendingThumbnails = new();
    private bool loadingThumbnail;
    private bool? manualPreview;
    private double listWidth, dragWidth;
    private int dragX;
    private Entry displayed;
    private Point pressPoint;
    private System.Drawing.Point lastPointer;
    private Guid? pressedPin;
    private readonly MenuItem editAction;
    private bool refreshing;
    private IReadOnlyList<Entry> unfilteredItems;
    private Preferences unfilteredOptions;
    internal readonly ContextMenu ActionsMenu = new();
    internal readonly ContextMenu ThemeMenu = new();
    private readonly ResourceDictionary palette = new();
    private bool MenuOpen => ActionsMenu.IsOpen || ThemeMenu.IsOpen;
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
        foreach (var popup in new[] { ActionsMenu, ThemeMenu })
        {
            popup.Style = (Style)Resources["HistoryMenu"];
            popup.Placement = PlacementMode.Custom;
            popup.CustomPopupPlacementCallback = (size, target, _) => new[] {
                new CustomPopupPlacement(new Point(target.Width - size.Width, target.Height), PopupPrimaryAxis.Horizontal),
                new CustomPopupPlacement(new Point(target.Width - size.Width, -size.Height), PopupPrimaryAxis.Horizontal)
            };
        }
        // Context menus live in separate popup windows. Share one palette across all three trees.
        Resources.MergedDictionaries.Add(palette);
        ActionsMenu.Resources.MergedDictionaries.Add(palette);
        ThemeMenu.Resources.MergedDictionaries.Add(palette);
        UpdateTheme();
        SearchCaret.Attach(Query);
        SourceInitialized += (_, _) => HwndSource.FromHwnd(Handle).AddHook(WatchUserResize);
        previewTimer.Tick += (_, _) => { previewTimer.Stop(); ShowPreview(); };
        thumbnailTimer.Tick += LoadThumbnails;
        IsVisibleChanged += (_, _) => { if (!IsVisible) manualPreview = null; SchedulePreview(); };
        AddAction("Pin / unpin", "Alt+P", () => app.Pin());
        editAction = AddAction("Edit item…", "Ctrl+F2", app.EditItem);
        pinActions.Add(AddAction("Move pin up", "Alt+Up", () => app.MovePin(-1)));
        pinActions.Add(AddAction("Move pin down", "Alt+Down", () => app.MovePin(1)));
        AddAction("Mark / unmark for stack", "Ctrl+Space", () => Mark(Selected));
        AddAction("Preview…", "F2", () => app.Preview());
        AddAction("Delete item", "Alt+Delete", () => app.Delete());
        ActionsMenu.Items.Add(new Separator());
        AddAction("Clear unpinned…", "Ctrl+Shift+Delete", () => app.Clear(false));
        AddAction("Clear all…", "Ctrl+Shift+Backspace", () => app.Clear(true));
        AddAction("Preferences…", "Ctrl+,", () => app.Settings());
        AddAction("Quit Maccy", "", app.Quit);
        UpdateLabels();
        PreviewKeyDown += OnKey;
        ActionsMenu.Closed += (_, _) => SchedulePreview();
        ThemeMenu.Closed += (_, _) => { Query.Focus(); SchedulePreview(); };
        Deactivated += (_, _) => { if (!MenuOpen && !Confirming) Hide(); };
    }

    internal void UpdateTheme()
    {
        var next = PickerColors.Palette(PickerColors.Resolve(app.History.Options.Theme), SystemParameters.HighContrast);
        if (palette.MergedDictionaries.Count == 0) palette.MergedDictionaries.Add(next);
        else palette.MergedDictionaries[0] = next;
    }

    private void OpenThemes(object sender, RoutedEventArgs args)
    {
        ThemeMenu.Items.Clear();
        foreach (PickerTheme theme in Enum.GetValues(typeof(PickerTheme)))
        {
            var colors = PickerColors.Palette(PickerColors.Resolve(theme), SystemParameters.HighContrast);
            var swatch = new Border { Background = (Brush)colors["Accent"], CornerRadius = new CornerRadius(7),
                Width = 14, Height = 14, Margin = new Thickness(0, 0, 9, 0) };
            var item = new MenuItem { Header = L.T(theme.ToString()), Icon = swatch, Style = (Style)Resources["HistoryAction"],
                IsCheckable = true, IsChecked = app.History.Options.Theme == theme };
            item.Click += (_, _) => {
                if (app.History.Options.Theme == theme) return;
                var options = app.History.Options.Copy();
                options.Theme = theme;
                app.History.Configure(options);
                UpdateTheme();
            };
            ThemeMenu.Items.Add(item);
        }
        ThemeMenu.PlacementTarget = ThemeButton;
        ThemeMenu.IsOpen = true;
        SchedulePreview();
    }

    private void ClearSearch(object sender, RoutedEventArgs args)
    {
        Query.Clear();
        Query.Focus();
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
        var item = new MenuItem { Header = title, Tag = title, InputGestureText = keys, Style = (Style)Resources["HistoryAction"] };
        item.Click += (_, _) => action();
        ActionsMenu.Items.Add(item);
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
        System.Windows.Automation.AutomationProperties.SetName(ThemeButton, L.T("History theme"));
        ThemeButton.ToolTip = L.T("History theme");
        System.Windows.Automation.AutomationProperties.SetName(ClearButton, L.T("Clear search"));
        ClearButton.ToolTip = L.T("Clear search") + " (Ctrl+U)";
        foreach (var item in ActionsMenu.Items.OfType<MenuItem>())
        {
            var title = (string)item.Tag;
            item.Header = L.T(title);
            if (title == "Pin / unpin") item.InputGestureText = app.History.Options.Pinning.ToString();
            if (title == "Delete item") item.InputGestureText = app.History.Options.Deleting.ToString();
            if (title == "Preview…") item.InputGestureText = app.History.Options.Previewing.ToString();
        }
    }

    private void ThumbnailChanged(object sender, DependencyPropertyChangedEventArgs args)
    {
        var image = (Image)sender;
        pendingThumbnails.Remove(image);
        if (args.Property == IsVisibleProperty && !image.IsVisible) return;
        if (image.DataContext is not Row row || !row.HasThumbnail)
        {
            image.Source = null;
            return;
        }
        var (source, enlarge) = row.History.Thumbnail(row.Entry);
        image.MaxHeight = row.ImageHeight;
        image.StretchDirection = enlarge ? StretchDirection.Both : StretchDirection.DownOnly;
        image.Source = source;
        if (enlarge && image.IsVisible)
        {
            pendingThumbnails.Add(image);
            thumbnailTimer.Start();
        }
    }

    private void ResultsScrolled(object sender, ScrollChangedEventArgs args)
    {
        if (args.VerticalChange == 0 || pendingThumbnails.Count == 0) return;
        thumbnailTimer.Stop();
        thumbnailTimer.Start();
    }

    private async void LoadThumbnails(object sender, EventArgs args)
    {
        thumbnailTimer.Stop();
        if (loadingThumbnail) return;
        loadingThumbnail = true;
        try
        {
            // Decode one original at a time. A new scroll restarts the delay, and
            // a recycled container must never receive the previous row's image.
            while (pendingThumbnails.Count > 0 && !thumbnailTimer.IsEnabled)
            {
                var image = pendingThumbnails.First();
                pendingThumbnails.Remove(image);
                if (!image.IsVisible || image.DataContext is not Row row) continue;
                BitmapSource source;
                try { source = await Task.Run(() => row.History.Load(row.Entry).ImagePreview(400)); }
                catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException ||
                    ex is System.Security.Cryptography.CryptographicException || ex is System.Runtime.Serialization.SerializationException)
                { continue; } // The indexed preview is still usable if the original disappeared.
                if (source == null || !image.IsVisible || image.DataContext != row) continue;
                row.History.RememberThumbnail(row.Entry, source);
                image.StretchDirection = StretchDirection.DownOnly;
                image.Source = source;
            }
        }
        finally { loadingThumbnail = false; }
    }

    private void SchedulePreview()
    {
        previewTimer.Stop();
        if (!IsVisible || Selected == null || Confirming || MenuOpen || manualPreview == false ||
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
        if (!IsVisible || Selected == null || Confirming || MenuOpen) return;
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
        ActionsMenu.PlacementTarget = MenuButton;
        ActionsMenu.IsOpen = true;
        SchedulePreview();
    }

    internal void Present(IntPtr destination = default, System.Drawing.Rectangle? trayBounds = null)
    {
        manualPreview = null;
        HidePreview();
        marked.Clear();
        ResetQuery(null);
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
        double maxHeight = Math.Min(options.PickerHeight ?? 800, area.Height / scale.DpiScaleY);
        // Reserve the header, list insets and frame, then only the visible optional controls.
        double heightNeeded = 55 + (options.HideFooter ? 0 : 44) +
            (options.SearchField == SearchFieldMode.Always ? 43 : 0);
        foreach (Row row in Results.Items)
        {
            heightNeeded += row.HasThumbnail ? Math.Max(36, row.ImageHeight + 10) : 36;
            if (heightNeeded >= maxHeight) break;
        }
        Height = Math.Min(Math.Max(205, heightNeeded), maxHeight);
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

    private IList<Row> Rows(string query)
    {
        var history = app.History;
        var options = history.Options;
        // Commit publishes a new list with pins first and the rest already sorted.
        // Reusing the same ItemsSource also keeps WPF's recycled containers on reopen.
        bool unfiltered = query.Length == 0 && marked.Count == 0;
        var existing = unfiltered && unfilteredOptions == options ? Results.ItemsSource as ObservableCollection<Row> : null;
        if (existing != null && unfilteredItems == history.Items) return existing;
        var pinned = Search.Filter(history.Items.Where(item => item.Pin != null), query, options.Search, out var pinMode);
        var recent = Search.Filter(history.Items.Where(item => item.Pin == null), query, options.Search, out var itemMode);
        var ordered = options.PinsAtBottom ? recent.Concat(pinned) : pinned.Concat(recent);
        int firstRecent = options.PinsAtBottom ? 0 : pinned.Count;
        string Key(Entry entry, int index) => entry.Pin ?? (index - firstRecent < 9 ? (index - firstRecent + 1).ToString() : "");
        Row Create(Entry entry, int index) => new() { History = history, Entry = entry, Key = Key(entry, index), Query = query,
            MatchedBy = entry.Pin != null ? pinMode : itemMode };
        if (!unfiltered)
        {
            unfilteredItems = null;
            unfilteredOptions = null;
            return ordered.Select(Create).ToList();
        }

        // Most captures change just one entry. Preserve the other containers and
        // renumber their shortcuts. For bulk changes reset the collection once.
        var retained = existing == null ? null : new HashSet<Entry>(unfilteredItems);
        retained?.IntersectWith(history.Items);
        unfilteredItems = history.Items;
        unfilteredOptions = options;
        if (existing == null || history.Items.Count + existing.Count - 2 * retained.Count > 10)
            return new ObservableCollection<Row>(ordered.Select(Create));

        for (int i = existing.Count - 1; i >= 0; i--)
            if (!retained.Contains(existing[i].Entry)) existing.RemoveAt(i);
        int index = 0;
        foreach (var entry in ordered)
        {
            if (!retained.Contains(entry)) existing.Insert(index, Create(entry, index));
            else
            {
                if (existing[index].Entry != entry) // Dragging or moving a pin.
                    existing.Move(existing.IndexOf(existing.First(row => row.Entry == entry)), index);
                existing[index].Key = Key(entry, index);
            }
            index++;
        }
        return existing;
    }

    internal void Refresh(Guid? keep)
    {
        var history = app.History;
        var options = history.Options;
        if (marked.Count > 0) marked.RemoveAll(id => !history.Items.Any(item => item.Id == id));
        refreshing = true;
        IList<Row> rows;
        try
        {
            rows = Rows(Query.Text);
            if (marked.Count > 0)
                foreach (var row in rows) row.StackIndex = marked.IndexOf(row.Entry.Id) + 1;
            if (Results.ItemsSource != rows) Results.ItemsSource = rows;
            Results.SelectedItem = (keep.HasValue ? rows.FirstOrDefault(row => row.Entry.Id == keep) : null)
                ?? (Query.Text.Length == 0 ? rows.FirstOrDefault(row => row.Entry.Pin == null) : null) ?? rows.FirstOrDefault();
        }
        finally { refreshing = false; }
        SchedulePreview();
        // A reused list retains its offset. Reveal the pins above the selection
        // first, then ensure the first unpinned item also fits if possible.
        if (!keep.HasValue && Results.SelectedIndex > 0) Results.ScrollIntoView(rows[0]);
        if (Results.SelectedItem != null) Results.ScrollIntoView(Results.SelectedItem);
        Placeholder.Visibility = Query.Text == "" ? Visibility.Visible : Visibility.Hidden;
        ClearButton.Visibility = Query.Text == "" ? Visibility.Collapsed : Visibility.Visible;
        // Keep the text box focusable for keyboard and IME input while the field is hidden.
        bool showSearch = options.SearchField == SearchFieldMode.Always ||
            (options.SearchField == SearchFieldMode.DuringSearch && Query.Text.Length > 0);
        SearchPanel.Height = showSearch ? double.NaN : 0;
        SearchPanel.Margin = showSearch ? new Thickness(12, 0, 12, 8) : new Thickness(0);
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

    private void ResetQuery(Guid? keep)
    {
        refreshing = true;
        try { Query.Clear(); }
        finally { refreshing = false; }
        Refresh(keep);
    }

    private void QueryChanged(object sender, TextChangedEventArgs args) { if (IsInitialized && !refreshing) Refresh(null); }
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
        ResetQuery(id);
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
