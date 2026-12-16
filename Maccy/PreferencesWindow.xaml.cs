using System;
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
    private Uri releasePage;

    internal PreferencesWindow(Preferences original, Func<Preferences, string> apply,
        StartupRegistration startup = null, ReleaseChecker releases = null, long? storageBytes = null)
    {
        InitializeComponent();
        L.Translate(this);
        options = original.Copy();
        this.apply = apply;
        this.startup = startup ?? new StartupRegistration();
        this.releases = releases ?? new ReleaseChecker();
        Lang.ItemsSource = new[] { L.T("System language") }.Concat(L.Languages.Select(L.LanguageName)).ToArray();
        Lang.SelectedIndex = Array.IndexOf(L.Languages, options.Language) + 1;
        Opening.Text = options.Opening.ToString();
        Pinning.Text = options.Pinning.ToString();
        Deleting.Text = options.Deleting.ToString();
        Previewing.Text = options.Previewing.ToString();
        Limit.Text = options.Limit.ToString();
        StorageUsage.Text = storageBytes.HasValue ? string.Format(L.T("History on disk: {0:N1} MiB"), storageBytes.Value / 1048576.0) : "";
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
        if (!WindowsClipboard.IsIgnoredApp(name, Ignored.Text))
            Ignored.Text = string.IsNullOrWhiteSpace(Ignored.Text) ? name : Ignored.Text.TrimEnd() + ", " + name;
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
        if (!int.TryParse(Limit.Text, out int limit) || limit < 1 || (limit > 999 && !(limit == 1000 && options.Limit == 1000)))
        { Error.Text = L.T("Choose a history limit between 1 and 999."); return; }
        if (!int.TryParse(ImageHeight.Text, out int imageHeight) || imageHeight < 1 || imageHeight > 200)
        { Error.Text = L.T("Choose an image height between 1 and 200."); return; }
        if (!int.TryParse(PreviewWidth.Text, out int previewWidth) || previewWidth < 200)
        { Error.Text = L.T("Choose a preview width of at least 200."); return; }
        if (!int.TryParse(Delay.Text, out int delay) || delay < 200 || delay > 100000)
        { Error.Text = L.T("Choose a preview delay between 200 and 100000 ms."); return; }
        if (!Shortcut.TryParse(Opening.Text, out var opening) || !Shortcut.TryParse(Pinning.Text, out _) ||
            !Shortcut.TryParse(Deleting.Text, out _) || !Shortcut.TryParse(Previewing.Text, out _))
        { Error.Text = L.T("Choose a valid shortcut."); return; }
        var keys = new[] { Opening.Text, Pinning.Text, Deleting.Text, Previewing.Text }.Where(key => key.Length > 0).ToArray();
        if (keys.Distinct().Count() != keys.Length || keys.Any(key => ShortcutReserved(key)))
        { Error.Text = L.T("Choose distinct shortcuts that are not reserved."); return; }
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
    private static bool ShortcutReserved(string text) => text is "Ctrl+F2" or "Ctrl+Space" or "Alt+Down" or "Alt+Up"
        or "Ctrl+Shift+Delete" or "Ctrl+Shift+Back" or "Ctrl+OemComma" || text.EndsWith("+Return") || text.EndsWith("+Enter");
}
