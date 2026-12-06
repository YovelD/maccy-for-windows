using System;
using System.Diagnostics;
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
        StartupRegistration startup = null, ReleaseChecker releases = null)
    {
        InitializeComponent();
        L.Translate(this);
        options = original.Copy();
        this.apply = apply;
        this.startup = startup ?? new StartupRegistration();
        this.releases = releases ?? new ReleaseChecker();
        Lang.ItemsSource = new[] { L.T("System language"), "English", "Français" };
        Lang.SelectedIndex = options.Language == "fr" ? 2 : options.Language == "en" ? 1 : 0;
        Opening.Text = options.Opening.ToString();
        Pinning.Text = options.Pinning.ToString();
        Deleting.Text = options.Deleting.ToString();
        Previewing.Text = options.Previewing.ToString();
        Limit.Text = options.Limit.ToString();
        Order.ItemsSource = new[] { "Last copied", "First copied", "Most copied" }.Select(L.T);
        Order.SelectedIndex = (int)options.Sort;
        Mode.ItemsSource = Enum.GetNames(typeof(SearchMode)).Select(L.T);
        Mode.SelectedIndex = (int)options.Search;
        Paste.IsChecked = options.PasteByDefault;
        Plain.IsChecked = options.PlainByDefault;
        PinsBottom.IsChecked = options.PinsAtBottom;
        Login.IsChecked = this.startup.Enabled;
        Ignored.Text = options.IgnoredApps;
        Allow.IsChecked = options.Allowlist;
        Patterns.Text = options.Patterns;
        Formats.Text = options.IgnoredFormats;
        TextCapture.IsChecked = !options.SkipText;
        Images.IsChecked = !options.SkipImages;
        Files.IsChecked = !options.SkipFiles;
        ClearQuit.IsChecked = options.ClearOnQuit;
        ClearSystem.IsChecked = options.ClearClipboard;
        Position.ItemsSource = new[] { "Pointer", "Screen center", "Active window", "Notification area", "Last position" }.Select(L.T);
        Position.SelectedIndex = options.Position;
        monitors = new[] { "" }.Concat(Forms.Screen.AllScreens.Select(m => m.DeviceName)).ToArray();
        Monitor.ItemsSource = monitors.Select(name => name == "" ? L.T("Automatic") : name);
        Monitor.SelectedIndex = Math.Max(0, Array.IndexOf(monitors, options.Screen));
        AutoPreview.IsChecked = options.AutoPreview;
        Delay.Text = (options.Delay ?? 500).ToString();
        AutoUpdate.IsChecked = options.AutoUpdate;
        Repository.Text = ReleaseChecker.RepositoryFor(options.UpdateRepository);
    }

    private void RecordShortcut(object sender, KeyEventArgs e)
    {
        var key = e.Key == Key.System ? e.SystemKey : e.Key;
        if (key == Key.Tab || key == Key.Escape) return;
        e.Handled = true;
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
        if (!int.TryParse(Limit.Text, out int limit) || limit < 1 || limit > 1000)
        { Error.Text = L.T("Choose a history limit between 1 and 1,000."); return; }
        if (!int.TryParse(Delay.Text, out int delay) || delay < 200 || delay > 100000)
        { Error.Text = L.T("Choose a preview delay between 200 and 100000 ms."); return; }
        if (!Shortcut.TryParse(Opening.Text, out var opening) || !Shortcut.TryParse(Pinning.Text, out _) ||
            !Shortcut.TryParse(Deleting.Text, out _) || !Shortcut.TryParse(Previewing.Text, out _))
        { Error.Text = L.T("Choose a valid shortcut."); return; }
        var keys = new[] { Opening.Text, Pinning.Text, Deleting.Text, Previewing.Text };
        if (keys.Distinct().Count() != 4 || keys.Any(key => ShortcutReserved(key)))
        { Error.Text = L.T("Choose distinct shortcuts that are not reserved."); return; }
        if (!CaptureRules.ValidFormatNames(Formats.Text))
        { Error.Text = L.T("Enter format names up to 255 characters or IDs from 1 to 65535."); return; }
        try { CaptureRules.Validate(Patterns.Text); }
        catch (ArgumentException) { Error.Text = L.T("Invalid regular expression."); return; }
        var repository = ReleaseChecker.RepositoryFor(Repository.Text);
        if ((AutoUpdate.IsChecked == true || repository.Length != 0) && !ReleaseChecker.ValidRepository(repository))
        { Error.Text = L.T("Enter the Windows release repository (owner/name)."); return; }
        options.Limit = limit;
        options.Hotkey = opening.VirtualKey;
        options.OpeningModifiers = (int)opening.Modifiers;
        options.PinGesture = Pinning.Text;
        options.DeleteGesture = Deleting.Text;
        options.PreviewGesture = Previewing.Text;
        options.Sort = (SortOrder)Order.SelectedIndex;
        options.Search = (SearchMode)Mode.SelectedIndex;
        options.Language = Lang.SelectedIndex == 2 ? "fr" : Lang.SelectedIndex == 1 ? "en" : null;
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
        options.ClearClipboard = ClearSystem.IsChecked == true;
        options.Position = Position.SelectedIndex;
        options.Screen = monitors[Monitor.SelectedIndex];
        options.AutoPreview = AutoPreview.IsChecked == true;
        options.Delay = delay;
        options.AutoUpdate = AutoUpdate.IsChecked == true;
        options.UpdateRepository = Repository.Text.Trim();
        bool before = startup.Enabled;
        try
        {
            if (before != Login.IsChecked) startup.Enabled = !before;
            var error = apply(options);
            if (error == null) { DialogResult = true; return; }
            Error.Text = error;
        }
        catch (Exception ex) { Error.Text = ex.Message; }
        if (startup.Enabled != before) startup.Enabled = before;
    }
    private static bool ShortcutReserved(string text) => text is "Ctrl+F2" or "Ctrl+Space" or "Alt+Down" or "Alt+Up"
        or "Ctrl+Shift+Delete" or "Ctrl+Shift+Back" or "Ctrl+OemComma" || text.EndsWith("+Return") || text.EndsWith("+Enter");
}
