using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using Forms = System.Windows.Forms;

namespace Maccy.Windows;

public partial class PreferencesWindow : Window
{
    private readonly Preferences options;
    private readonly Func<Preferences, string> apply;
    private readonly StartupRegistration startup;
    private readonly ReleaseChecker releases;
    private readonly string[] monitors;
    private readonly Dictionary<PickerCommand, TextBox> fields = new();
    private readonly History history;
    private readonly string destination;
    internal TextBox Pinning => fields[PickerCommand.Pin];
    internal TextBox Deleting => fields[PickerCommand.Delete];
    internal TextBox Previewing => fields[PickerCommand.Preview];
    private Uri releasePage;

    internal PreferencesWindow(Preferences original, Func<Preferences, string> apply,
        StartupRegistration startup = null, ReleaseChecker releases = null, long? storageBytes = null,
        History history = null, string destination = null)
    {
        InitializeComponent();
        L.Translate(this);
        options = original.Copy();
        this.history = history;
        this.destination = destination;
        this.apply = apply;
        this.startup = startup ?? new StartupRegistration();
        this.releases = releases ?? new ReleaseChecker();
        Lang.ItemsSource = new[] { L.T("System language") }.Concat(L.Languages.Select(L.LanguageName)).ToArray();
        Lang.SelectedIndex = Array.IndexOf(L.Languages, options.Language) + 1;
        Opening.Text = options.Opening.ToString();
        BuildShortcutFields();
        Limit.Text = options.Limit.ToString();
        if (storageBytes.HasValue) UpdateStorageUsage(storageBytes.Value);
        Order.ItemsSource = new[] { "Last copied", "First copied", "Most copied" }.Select(L.T);
        Order.SelectedIndex = (int)options.Sort;
        Mode.ItemsSource = Enum.GetNames(typeof(SearchMode)).Select(L.T);
        Mode.SelectedIndex = (int)options.Search;
        NotifyCaptured.IsChecked = options.NotifyOnCapture;
        NotifySelected.IsChecked = options.NotifyOnSelection;
        FeedbackSound.IsChecked = options.PlayFeedbackSound;
        Paste.IsChecked = options.PasteByDefault;
        Plain.IsChecked = options.PlainByDefault;
        PinsBottom.IsChecked = options.PinsAtBottom;
        if (Instance.IsPackaged)
        {
            Login.Visibility = Visibility.Collapsed;
            StartupSettings.Visibility = Visibility.Visible;
            StorePrivacy.Visibility = Visibility.Visible;
            PrivacyPolicy.Text = File.ReadAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "Privacy.txt"));
            var storeUpdates = new StackPanel { Margin = new Thickness(12) };
            storeUpdates.Children.Add(new TextBlock { Text = L.T("Microsoft Store manages updates for this installation."), TextWrapping = TextWrapping.Wrap });
            var library = new Button { Content = L.T("Open Microsoft Store updates"), HorizontalAlignment = HorizontalAlignment.Left,
                Padding = new Thickness(8, 4, 8, 4), Margin = new Thickness(0, 8, 0, 0) };
            library.Click += (_, _) => Process.Start(new ProcessStartInfo("ms-windows-store://downloadsandupdates") { UseShellExecute = true });
            storeUpdates.Children.Add(library);
            UpdatesTab.Content = storeUpdates;
        }
        else Login.IsChecked = this.startup.Enabled;
        Ignored.Text = options.IgnoredApps;
        Allow.IsChecked = options.Allowlist;
        Patterns.Text = options.Patterns;
        Formats.Text = options.IgnoredFormats;
        TextCapture.IsChecked = !options.SkipText;
        Images.IsChecked = !options.SkipImages;
        Files.IsChecked = !options.SkipFiles;
        ClearQuit.IsChecked = options.ClearOnQuit;
        Presentation.IsChecked = options.PresentationMode;
        Presentation.Checked += (_, _) => RefreshPins();
        Presentation.Unchecked += (_, _) => RefreshPins();
        Categories.SelectionChanged += (_, _) => { if (!PinsTab.IsSelected) ShowDeletePrompt(false); };
        RefreshPins();
        Expiration.IsChecked = options.RetentionAmount > 0;
        RetentionAmount.Text = Math.Max(1, options.RetentionAmount).ToString();
        Retention.ItemsSource = Enum.GetNames(typeof(RetentionUnit)).Select(L.T);
        Retention.SelectedIndex = (int)options.RetentionUnit;
        PauseCapture.IsChecked = options.Paused;
        ConfirmClear.IsChecked = !options.SkipClearPrompt;
        ClearSystem.IsChecked = options.ClearClipboard;
        Theme.ItemsSource = Enum.GetNames(typeof(PickerTheme)).Select(L.T);
        Theme.SelectedIndex = (int)options.Theme;
        Position.ItemsSource = new[] { "Pointer", "Screen center", "Active window", "Notification area", "Last position" }.Select(L.T);
        Position.SelectedIndex = options.Position;
        monitors = new[] { "" }.Concat(Forms.Screen.AllScreens.Select(m => m.DeviceName)).ToArray();
        Monitor.ItemsSource = monitors.Select(name => name == "" ? L.T("Automatic") : name);
        Monitor.SelectedIndex = Math.Max(0, Array.IndexOf(monitors, options.Screen));
        AutoPreview.IsChecked = options.AutoPreview;
        Delay.Text = (options.Delay ?? 500).ToString();
        ImageHeight.Text = options.ThumbnailHeight.ToString();
        PreviewWidth.Text = options.PaneWidth.ToString();
        Highlight.ItemsSource = new[] { "Bold", "Italic", "Underline", "Color" }.Select(L.T);
        Highlight.SelectedIndex = (int)options.Highlight;
        SearchField.ItemsSource = new[] { "Always", "During search", "Hidden" }.Select(L.T);
        SearchField.SelectedIndex = (int)options.SearchField;
        TrayIcon.ItemsSource = new[] { "Maccy", "Clipboard", "Scissors", "Paperclip" }.Select(L.T);
        TrayIcon.SelectedIndex = (int)options.TrayIcon;
        Symbols.IsChecked = !options.HideSymbols;
        ShowTitle.IsChecked = !options.HideTitle;
        TypeIcons.IsChecked = !options.HideTypeIcons;
        AppIcons.IsChecked = options.ShowAppIcons;
        Swatches.IsChecked = !options.HideSwatches;
        ShowFooter.IsChecked = !options.HideFooter;
        ShowTray.IsChecked = !options.HideTray;
        RecentInTray.IsChecked = options.RecentInTray;
        AutoUpdate.IsChecked = options.AutoUpdate;
        Repository.Text = ReleaseChecker.RepositoryFor(options.UpdateRepository);
    }

    private void OpenStartupSettings(object sender, RoutedEventArgs e) =>
        Process.Start(new ProcessStartInfo("ms-settings:startupapps") { UseShellExecute = true });

    private void OpenNotificationSettings(object sender, RoutedEventArgs e) =>
        Process.Start(new ProcessStartInfo("ms-settings:notifications") { UseShellExecute = true });

    private void ResetPosition(object sender, RoutedEventArgs e) => options.LastX = options.LastY = null;
    private void ResetFormats(object sender, RoutedEventArgs e) => Formats.Text = Preferences.DefaultIgnoredFormats;

    private void AddIgnoredApp(object sender, RoutedEventArgs e)
    {
        var picker = new Microsoft.Win32.OpenFileDialog { Filter = L.T("Applications (*.exe)|*.exe") };
        if (picker.ShowDialog(this) != true) return;
        var name = Path.GetFileNameWithoutExtension(picker.FileName);
        if (!WindowsClipboard.MatchesApp(name, Ignored.Text))
            Ignored.Text = string.IsNullOrWhiteSpace(Ignored.Text) ? name : Ignored.Text.TrimEnd() + ", " + name;
    }

    private sealed class PinRow
    {
        public Guid Id { get; set; }
        public string Title { get; set; }
        public string Shortcut { get; set; }
        public string Apps { get; set; }
    }

    private void RefreshPins()
    {
        if (history == null) { PinsTab.Visibility = Visibility.Collapsed; return; }
        bool hidden = history.Options.PresentationMode || Presentation.IsChecked == true;
        var assigned = PickerShortcuts.Assigned(history.Options);
        var id = (PinsList.SelectedItem as PinRow)?.Id;
        var index = Math.Max(0, PinsList.SelectedIndex);
        var pins = history.Items.Where(item => item.Pin != null).Select(item => new PinRow {
            Id = item.Id, Title = hidden ? L.T(item.Kind) : item.Title, Shortcut = PickerShortcuts.PinLabel(item.Pin, assigned),
            Apps = hidden ? L.T("Presentation mode") : item.PinApps ?? L.T("No app priority")
        }).ToList();
        PinsList.ItemsSource = pins;
        if (pins.Count > 0)
            PinsList.SelectedItem = pins.FirstOrDefault(item => item.Id == id) ?? pins[Math.Min(index, pins.Count - 1)];
        var key = history.Options.Pinning.ToString();
        PinInstructions.Text = string.Format(L.T("Pin an item in history with {0}. Select a pin here to choose its apps or edit its template."),
            key.Length == 0 ? L.T("Pin / unpin") : key);
    }

    private Entry SelectedPin => PinsList.SelectedItem is PinRow row
        ? history.Items.FirstOrDefault(item => item.Id == row.Id && item.Pin != null) : null;

    private void UpdateStorageUsage(long bytes) =>
        StorageUsage.Text = string.Format(L.T("History on disk: {0:N1} MiB"), bytes / 1048576.0);

    private void RefreshAfterPinChange()
    {
        RefreshPins();
        UpdateStorageUsage(history.StorageBytes);
    }

    private void PinSelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        ShowDeletePrompt(false);
        PinActions.IsEnabled = PinsList.SelectedItem != null;
    }

    private void UnpinSelected(object sender, RoutedEventArgs e)
    {
        if (SelectedPin is Entry entry) history.TogglePin(entry);
        RefreshAfterPinChange();
    }

    private void RequestPinDeletion(object sender, RoutedEventArgs e)
    {
        e.Handled = true;
        if (SelectedPin == null) return;
        ShowDeletePrompt(true);
        KeepPin.Focus();
    }

    private void CancelPinDeletion(object sender, RoutedEventArgs e)
    {
        ShowDeletePrompt(false);
        DeletePin.Focus();
    }

    private void ShowDeletePrompt(bool show)
    {
        DeletePrompt.Visibility = show ? Visibility.Visible : Visibility.Collapsed;
        PinActions.Visibility = show ? Visibility.Collapsed : Visibility.Visible;
    }

    private void DeleteSelectedPin(object sender, RoutedEventArgs e)
    {
        if (!DeletePrompt.IsVisible) return;
        if (SelectedPin is Entry entry) history.Delete(entry);
        RefreshAfterPinChange();
    }

    private void PinTabKey(object sender, KeyEventArgs e)
    {
        if (e.Key != Key.Escape || !DeletePrompt.IsVisible) return;
        e.Handled = true;
        CancelPinDeletion(sender, e);
    }

    private void PinListKey(object sender, KeyEventArgs e)
    {
        var key = e.Key == Key.System ? e.SystemKey : e.Key;
        if ((key == Key.Delete && Keyboard.Modifiers == ModifierKeys.None) || options.Gesture(PickerCommand.Delete).Matches(key, Keyboard.Modifiers))
            RequestPinDeletion(sender, e);
        else if (key == Key.Enter || options.Gesture(PickerCommand.Edit).Matches(key, Keyboard.Modifiers))
            EditSelectedPin(sender, e);
    }

    private void EditSelectedPin(object sender, RoutedEventArgs e)
    {
        e.Handled = true;
        ShowDeletePrompt(false);
        if (SelectedPin is Entry entry)
        {
            var editor = new PinEditor(history, entry, destination) { Owner = this, WindowStartupLocation = WindowStartupLocation.CenterOwner };
            editor.ShowDialog();
        }
        RefreshAfterPinChange();
    }

    private void BuildShortcutFields()
    {
        foreach (var pair in PickerShortcuts.Defaults)
        {
            var name = pair.Key switch {
                PickerCommand.Pin => "Pinning", PickerCommand.Delete => "Deleting", PickerCommand.Preview => "Previewing",
                _ => pair.Key + "Gesture"
            };
            var box = new TextBox { Name = name, Width = 166, IsReadOnly = true, Text = options.Gesture(pair.Key).ToString(),
                VerticalContentAlignment = VerticalAlignment.Center };
            RegisterName(name, box);
            box.PreviewKeyDown += RecordShortcut;
            fields.Add(pair.Key, box);
            var row = new DockPanel { Margin = new Thickness(0, 3, 0, 3) };
            DockPanel.SetDock(box, Dock.Right);
            row.Children.Add(box);
            var label = L.T(pair.Value.label);
            System.Windows.Automation.AutomationProperties.SetName(box, label);
            row.Children.Add(new Label { Target = box, Content = label });
            ShortcutFields.Children.Add(row);
        }
        void Reference(string description, string keys)
        {
            var row = new DockPanel { Margin = new Thickness(0, 4, 0, 4) };
            var value = new TextBlock { Text = keys, Width = 166, TextWrapping = TextWrapping.Wrap, FlowDirection = FlowDirection.LeftToRight };
            DockPanel.SetDock(value, Dock.Right);
            row.Children.Add(value);
            row.Children.Add(new TextBlock { Text = L.T(description), TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 0, 8, 0) });
            FixedShortcuts.Children.Add(row);
        }
        Reference("Copy / paste (reversed with automatic paste)", "Enter / Alt+Enter");
        Reference("Paste with alternate formatting", "Alt+Shift+Enter");
        Reference("Select / paste a recent item", "Ctrl+1…9 / Alt+1…9");
        Reference("Select / paste a pin", L.T("Displayed key / Alt + key"));
        Reference("Previous / next item", "↑ / ↓ · Ctrl+P / Ctrl+N");
        Reference("First / last result", "Page Up / Page Down");
        Reference("Save edits", "Ctrl+Enter");
        Reference("Paste next stack item", "Ctrl+V");
        Reference("Mark with the mouse", L.T("Ctrl+click"));
        Reference("Pause capture from the tray", L.T("Alt+click"));
        Reference("Ignore next copy from the tray", L.T("Alt+Shift+click"));
        Reference("Close or cancel", "Esc");
    }

    private void RestoreOpening(object sender, RoutedEventArgs e) => Opening.Text = new Preferences().Opening.ToString();

    private void RestoreShortcuts(object sender, RoutedEventArgs e)
    {
        RestoreOpening(sender, e);
        foreach (var pair in fields) pair.Value.Text = PickerShortcuts.Defaults[pair.Key].gesture;
    }

    // Windows delivers the active global shortcut as WM_HOTKEY instead of KeyDown.
    internal bool RecordActiveHotkey(Shortcut shortcut)
    {
        if (!IsActive || Keyboard.FocusedElement is not TextBox box || (box != Opening && !fields.ContainsValue(box))) return false;
        box.Text = shortcut.ToString();
        return true;
    }

    private void RecordShortcut(object sender, KeyEventArgs e)
    {
        var key = e.Key == Key.System ? e.SystemKey : e.Key;
        if (key == Key.Tab || key == Key.Escape) return;
        e.Handled = true;
        if (key == Key.Back && Keyboard.Modifiers == ModifierKeys.None) { ((TextBox)sender).Clear(); return; }
        var text = new Shortcut(key, Keyboard.Modifiers).ToString();
        if (Shortcut.TryParse(text, out _)) ((TextBox)sender).Text = text;
    }

    private async void CheckUpdates(object sender, RoutedEventArgs e)
    {
        var repository = ReleaseChecker.RepositoryFor(Repository.Text);
        CheckButton.IsEnabled = false;
        ReleaseButton.Visibility = Visibility.Collapsed;
        UpdateStatus.Text = L.T("Checking…");
        try
        {
            var result = await releases.Latest(repository);
            if (repository != ReleaseChecker.RepositoryFor(Repository.Text)) { UpdateStatus.Text = ""; return; }
            releasePage = result.page;
            UpdateStatus.Text = result.version == null ? L.T("No Windows release found.") :
                result.version <= ReleaseChecker.Installed ? L.T("Maccy is up to date.") :
                string.Format(L.T("Version {0} is available."), result.version.ToString(3));
            ReleaseButton.Visibility = result.version > ReleaseChecker.Installed ? Visibility.Visible : Visibility.Collapsed;
        }
        catch (Exception ex) { UpdateStatus.Text = L.T("Update check failed.") + " " + ex.Message; }
        finally { CheckButton.IsEnabled = true; }
    }

    private void ViewRelease(object sender, RoutedEventArgs e)
    {
        if (releasePage != null) Process.Start(new ProcessStartInfo(releasePage.AbsoluteUri) { UseShellExecute = true });
    }

    private void Save(object sender, RoutedEventArgs args)
    {
        int amount = 0;
        if (Expiration.IsChecked == true && (!int.TryParse(RetentionAmount.Text, out amount) || amount <= 0 || Retention.SelectedIndex < 0))
        {
            Categories.SelectedIndex = 1;
            RetentionAmount.Focus();
            Error.Text = L.T("Enter a whole number greater than zero.");
            return;
        }
        if (!int.TryParse(Limit.Text, out int limit) || limit < 1 || (limit > 999 && !(limit == 1000 && options.Limit == 1000)))
        { Error.Text = L.T("Choose a history limit between 1 and 999."); return; }
        if (!int.TryParse(ImageHeight.Text, out int imageHeight) || imageHeight < 1 || imageHeight > 200)
        { Error.Text = L.T("Choose an image height between 1 and 200."); return; }
        if (!int.TryParse(PreviewWidth.Text, out int previewWidth) || previewWidth < 200)
        { Error.Text = L.T("Choose a preview width of at least 200."); return; }
        if (!int.TryParse(Delay.Text, out int delay) || delay < 200 || delay > 100000)
        { Error.Text = L.T("Choose a preview delay between 200 and 100000 ms."); return; }
        var used = new HashSet<Shortcut>();
        foreach (var field in fields.Values.Prepend(Opening))
        {
            if (field.Text.Length == 0) continue;
            bool valid = Shortcut.TryParse(field.Text, out var gesture);
            if (valid && !PickerShortcuts.Reserved(gesture) && used.Add(gesture)) continue;
            Categories.SelectedItem = ShortcutsTab;
            field.Focus();
            Error.Text = L.T(valid ? "Choose distinct shortcuts that are not reserved." : "Choose a valid shortcut.");
            return;
        }
        if (history != null && history.Items.Any(item => !string.IsNullOrEmpty(item.Pin) && PickerShortcuts.PinLabel(item.Pin, used).Length == 0))
        {
            Categories.SelectedItem = ShortcutsTab;
            Error.Text = L.T("Keep a Ctrl or Alt shortcut available for each pin.");
            return;
        }
        Shortcut.TryParse(Opening.Text, out var opening);
        if (!CaptureRules.ValidFormatNames(Formats.Text))
        { Error.Text = L.T("Enter format names up to 255 characters or IDs from 1 to 65535."); return; }
        try { CaptureRules.Validate(Patterns.Text); }
        catch (ArgumentException) { Error.Text = L.T("Invalid regular expression."); return; }
        var repository = ReleaseChecker.RepositoryFor(Repository.Text);
        if (!Instance.IsPackaged && (AutoUpdate.IsChecked == true || repository.Length != 0) && !ReleaseChecker.ValidRepository(repository))
        { Error.Text = L.T("Enter the Windows release repository (owner/name)."); return; }
        options.Limit = limit;
        options.Hotkey = opening.VirtualKey;
        options.OpeningModifiers = (int)opening.Modifiers;
        options.PinGesture = Pinning.Text;
        options.DeleteGesture = Deleting.Text;
        options.PreviewGesture = Previewing.Text;
        options.PickerGestures = fields.Where(pair => pair.Key is not (PickerCommand.Pin or PickerCommand.Delete or PickerCommand.Preview))
            .ToDictionary(pair => pair.Key.ToString(), pair => pair.Value.Text);
        options.Sort = (SortOrder)Order.SelectedIndex;
        options.Search = (SearchMode)Mode.SelectedIndex;
        options.Language = Lang.SelectedIndex > 0 ? L.Languages[Lang.SelectedIndex - 1] : null;
        options.NotifyOnCapture = NotifyCaptured.IsChecked == true;
        options.NotifyOnSelection = NotifySelected.IsChecked == true;
        options.PlayFeedbackSound = FeedbackSound.IsChecked == true;
        options.PasteByDefault = Paste.IsChecked == true;
        options.PlainByDefault = Plain.IsChecked == true;
        options.PinsAtBottom = PinsBottom.IsChecked == true;
        options.IgnoredApps = Ignored.Text.Trim();
        options.Allowlist = Allow.IsChecked == true;
        options.Patterns = Patterns.Text;
        options.IgnoredFormats = Formats.Text;
        options.SkipText = TextCapture.IsChecked != true;
        options.SkipImages = Images.IsChecked != true;
        options.SkipFiles = Files.IsChecked != true;
        options.ClearOnQuit = ClearQuit.IsChecked == true;
        options.PresentationMode = Presentation.IsChecked == true;
        options.RetentionAmount = amount;
        options.RetentionUnit = (RetentionUnit)Retention.SelectedIndex;
        options.Paused = PauseCapture.IsChecked == true;
        options.SkipClearPrompt = ConfirmClear.IsChecked != true;
        options.ClearClipboard = ClearSystem.IsChecked == true;
        options.Theme = (PickerTheme)Theme.SelectedIndex;
        options.Position = Position.SelectedIndex;
        options.Screen = monitors[Monitor.SelectedIndex];
        options.AutoPreview = AutoPreview.IsChecked == true;
        options.Delay = delay;
        options.ImageHeight = imageHeight;
        options.PreviewWidth = previewWidth;
        options.Highlight = (MatchStyle)Highlight.SelectedIndex;
        options.SearchField = (SearchFieldMode)SearchField.SelectedIndex;
        options.TrayIcon = (TrayIconStyle)TrayIcon.SelectedIndex;
        options.HideSymbols = Symbols.IsChecked != true;
        options.HideTitle = ShowTitle.IsChecked != true;
        options.HideTypeIcons = TypeIcons.IsChecked != true;
        options.ShowAppIcons = AppIcons.IsChecked == true;
        options.HideSwatches = Swatches.IsChecked != true;
        options.HideFooter = ShowFooter.IsChecked != true;
        options.HideTray = ShowTray.IsChecked != true;
        options.RecentInTray = RecentInTray.IsChecked == true;
        options.AutoUpdate = AutoUpdate.IsChecked == true;
        options.UpdateRepository = Repository.Text.Trim();
        bool before = !Instance.IsPackaged && startup.Enabled;
        try
        {
            if (!Instance.IsPackaged && before != Login.IsChecked) startup.Enabled = !before;
            var error = apply(options);
            if (error == null) { DialogResult = true; return; }
            Error.Text = error;
        }
        catch (Exception ex) { Error.Text = ex.Message; }
        if (!Instance.IsPackaged && startup.Enabled != before) startup.Enabled = before;
    }
}
