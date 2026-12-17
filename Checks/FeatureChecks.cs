using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Threading;
using Maccy.Windows;
using Forms = System.Windows.Forms;

internal static class FeatureChecks
{
    private static void Check(bool success, string label)
    {
        if (!success) throw new InvalidOperationException(label);
        Console.WriteLine("OK  " + label);
    }

    internal static void Core(string root)
    {
        string previousLanguage = L.Language;
        var english = L.Labels("en");
        static IEnumerable<string> Tokens(string value) => Regex.Matches(value, @"\{[^}]+\}")
            .Cast<Match>().Select(m => m.Value).OrderBy(value => value, StringComparer.Ordinal);
        foreach (var key in PickerShortcuts.Defaults.Values.Select(command => command.label))
            if (!english.ContainsKey(key)) throw new InvalidOperationException("Missing shortcut label: " + key);
        foreach (var language in L.Languages.Where(code => code != "en"))
        {
            L.Language = language;
            var labels = L.Labels(language);
            foreach (var label in english.Keys)
                if (!labels.TryGetValue(label, out string value) || string.IsNullOrWhiteSpace(value)
                    || !Tokens(label).SequenceEqual(Tokens(value)) || L.T(label) != value)
                    throw new InvalidOperationException(language + " missing or invalid translation: " + label);
            if (labels.Count != english.Count) throw new InvalidOperationException(language + " contains unused translations");
            foreach (var label in new[] { "Presentation mode is on. Text and images are blurred.", "Presentation mode",
                         "Hover over an item to remove the blur.", "Hours", "Days", "Weeks", "Months", "Smart Paste",
                         "Contextual pins and templates", "Delete this pin from clipboard history?", "Reset all shortcuts",
                         "Drag to move the window", "Keep Maccy on top after pasting", "Stop keeping Maccy on top" })
                if (string.IsNullOrWhiteSpace(L.T(label)) || L.T(label) == label) throw new InvalidOperationException(language + " missing " + label);
        }
        L.Language = previousLanguage;
        Check(L.Languages.Length == 43, "All 43 catalogs cover every Windows label and preserve format and template fields");
        var remapped = new Preferences { PickerGestures = new() { ["SmartPaste"] = "Ctrl+B" } };
        var bindings = PickerShortcuts.Assigned(remapped);
        Check(PickerShortcuts.PinLabel("b", bindings) == "Alt+B" && PickerShortcuts.PinLabel("k", bindings) == "Ctrl+K",
            "Pin labels follow reassigned picker shortcuts");
        var start = new DateTime(2024, 1, 31, 14, 30, 0, DateTimeKind.Utc);
        var sample = new Entry { Last = start.Ticks };
        foreach (var (amount, unit, end) in new[] {
            (13, RetentionUnit.Hours, start.AddHours(13)), (4, RetentionUnit.Days, start.AddDays(4)),
            (7, RetentionUnit.Weeks, start.AddDays(49)), (1, RetentionUnit.Months, new DateTime(2024, 2, 29, 14, 30, 0, DateTimeKind.Utc)),
            (13, RetentionUnit.Months, new DateTime(2025, 2, 28, 14, 30, 0, DateTimeKind.Utc)) })
        {
            var preference = new Preferences { RetentionAmount = amount, RetentionUnit = unit };
            Check(!preference.IsExpired(sample, end.AddTicks(-1)) && preference.IsExpired(sample, end),
                $"Expiration boundary after {amount} {unit}");
        }
        var history = new History(root);
        var oldOptions = new Preferences();
        typeof(Preferences).GetField("RetentionHours", System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Instance)
            .SetValue(oldOptions, 168);
        var previousProfile = Path.Combine(root, "legacy");
        new History(previousProfile).Configure(oldOptions);
        var migrated = new History(previousProfile).Options;
        Check(migrated.RetentionUnit == RetentionUnit.Weeks && migrated.RetentionAmount == 1, "The old seven-day option migrates to one week");
        Check(history.Options.RetentionAmount == 0 && !history.Options.PresentationMode,
            "Age limits and presentation mode are opt-in");
        history.Add(Clip.FromText("older"), "");
        var old = history.Items.Single();
        old.Last = DateTime.UtcNow.AddDays(-8).Ticks;
        var source = Clip.FromText("Hi {name} {date} {time} {name} {{literal}}");
        source.Parts.Add(ClipFormat.LocalOnly, new byte[4]);
        history.Add(source, "test");
        var pin = history.Items.First();
        history.TogglePin(pin);
        history.EditItem(pin.Id, "template", "k", null, "code.exe, OUTLOOK", true);
        history.Items.First().Last = old.Last;
        history.Add(Clip.FromText("recent"), "");
        var settings = history.Options.Copy();
        settings.PresentationMode = true;
        settings.RetentionAmount = 24;
        history.Configure(settings);
        history = new History(root);
        pin = history.Items.First();
        Check(history.Items.Count == 2 && history.Items.Last().Title == "recent" && pin.IsTemplate &&
            history.Options.PresentationMode && history.Options.RetentionAmount == 24 &&
            Directory.GetFiles(root, "*.clip").Length == 2, "Retention reclaims expired files and keeps pins and fresh copies");
        Check(pin.MatchesApp("Code") && pin.MatchesApp("outlook") && !pin.MatchesApp("out") &&
            !pin.MatchesApp("") && PickerShortcuts.PinLabel("k", PickerShortcuts.Assigned(history.Options)) == "Alt+K",
            "Context pins match exact destination processes and preserve Alt+K");
        var date = new DateTime(2026, 12, 17, 15, 20, 0);
        var expanded = Templates.Render(history.Load(pin), date, new Dictionary<string, string> { ["name"] = "{time}" });
        Check(Templates.Fields(source.PlainText).SequenceEqual(new[] { "name" }) &&
            expanded.PlainText == $"Hi {{time}} {date:d} {date:t} {{time}} {{{{literal}}}}" &&
            expanded.Parts.ContainsKey(ClipFormat.LocalOnly) && history.Load(pin).PlainText == source.PlainText,
            "Template fields expand once, preserving the original and the cloud opt-out");
        history.Items.Last().Last = DateTime.UtcNow.AddHours(-25).Ticks;
        Check(history.Expire() && !history.Expire() && new History(root).Items.Single().IsTemplate,
            "Idle expiry persists and is idempotent");
        history.Used(pin);
        history.TogglePin(history.Items.Single());
        var unpinned = history.Items.Single();
        Check(unpinned.PinApps == null && !unpinned.IsTemplate, "Unpinning removes context and template behavior");

        const string url = "https://example.test/a%2Fb?utm_medium=social&id=3&fbclid=1&id=4#top";
        Check(SmartActions.CleanLink(url) == "https://example.test/a%2Fb?id=3&id=4#top" &&
            SmartActions.CleanLink("https://example.test/?GCLID=12#ok") == "https://example.test/#ok" &&
            SmartActions.CleanLink("https://example.test/#?utm_source=abc") == "https://example.test/#?utm_source=abc",
            "URL cleanup preserves escaped paths, duplicate parameters and fragments");
        Check(SmartActions.Transform(SmartAction.Json, "{\"id\":1234567890123456789012}").Contains("\n  \"id\": 1234567890123456789012") &&
            SmartActions.Transform(SmartAction.SingleLine, "a\r\n   b") == "a b" &&
            SmartActions.Transform(SmartAction.Spaces, "  a \t b ") == "a b" &&
            SmartActions.Transform(SmartAction.Upper, "Été") == "ÉTÉ", "JSON preserves precision and text transformations handle Unicode");
        var qr = SmartActions.GenerateQr("été 東京");
        var image = SmartActions.ImageClip(qr);
        var bitmap = new Clip();
        bitmap.Parts.Add(ClipFormat.Dib, image.Parts[ClipFormat.Dib]);
        Check(SmartActions.ReadQr(bitmap.ImagePreview(512)) == "été 東京" &&
            SmartActions.ReadQr(image.ImagePreview(512)) == "été 東京", "QR codes survive both PNG and DIB round trips");
        var webp = System.Threading.Tasks.Task.Run(() => SmartActions.Encode(qr, ".webp")).GetAwaiter().GetResult();
        Check(Encoding.ASCII.GetString(webp, 8, 4) == "WEBP" && SmartActions.Encode(qr, ".jpg")[0] == 255,
            "WebP and JPEG exports use local encoders");
        var files = new TransferFiles(Path.Combine(root, "transfers"));
        var drag = files.ImageData(qr, out var path);
        var txt = files.Create(Encoding.UTF8.GetBytes("élève"), ".txt");
        Check(drag.GetFileDropList().Cast<string>().Single() == path && drag.ContainsImage() &&
            File.ReadAllBytes(path).SequenceEqual(image.Parts[ClipFormat.Png]) && Clip.FromFile(txt).PreviewText() == txt,
            "Image drags expose a full PNG file and bitmap, and file clips contain Unicode paths");
        File.SetLastWriteTimeUtc(path, DateTime.UtcNow.AddMinutes(-3));
        files.Clean();
        Check(!File.Exists(path) && File.Exists(txt), "Transfer cleanup allows asynchronous reads and removes expired files");
        files.Clean(true);
        Check(!File.Exists(txt), "Exit cleanup removes temporary text files");
    }

    private static T Find<T>(DependencyObject node, string name = null) where T : FrameworkElement
    {
        if (node is T element && (name == null || element.Name == name)) return element;
        for (int i = 0; i < VisualTreeHelper.GetChildrenCount(node); i++)
        {
            var found = Find<T>(VisualTreeHelper.GetChild(node, i), name);
            if (found != null) return found;
        }
        return null;
    }

    [DllImport("user32", CharSet = CharSet.Unicode)]
    private static extern IntPtr SendMessage(IntPtr hwnd, int message, IntPtr wParam, IntPtr lParam);
    [DllImport("user32")] private static extern bool GetKeyboardState([Out] byte[] state);
    [DllImport("user32")] private static extern bool SetKeyboardState(byte[] state);

    internal sealed class TestOutput : ClipboardOutput
    {
        internal string Text;
        internal int Writes;
        internal IntPtr Destination;
        internal bool ForegroundUnavailable;
        internal readonly List<string> Notifications = new();

        // A non-interactive desktop has no system foreground window. Use the
        // active HWND on this thread, keeping the real native focus checks.
        [DllImport("user32")] private static extern IntPtr GetActiveWindow();
        internal override IntPtr ForegroundWindow() => ForegroundUnavailable ? IntPtr.Zero : GetActiveWindow();

        internal override uint Restore(IntPtr owner, Clip clip, bool plain, uint? expectedSequence)
        {
            Text = clip.PlainText;
            return (uint)++Writes;
        }

        internal override bool IsCurrent(uint sequence) => sequence == Writes;

        internal override bool SendPaste(bool controlHeld)
        {
            Destination = ForegroundWindow();
            if (Forms.Control.FromHandle(Desktop.FocusedControl(Destination)) is Forms.TextBox { Focused: true } field)
            {
                field.SelectedText = Text;
                return true;
            }
            if (Keyboard.FocusedElement is not TextBox input || !input.IsKeyboardFocused ||
                Window.GetWindow(input) is not { IsActive: true } owner || owner is Picker) return false;
            int start = input.SelectionStart;
            input.SelectedText = Text;
            input.CaretIndex = start + Text.Length;
            return true;
        }
    }

    internal static void KeepOpen(Controller controller, Picker picker, History history, TestOutput output)
    {
        Check(output.Writes == 0, "Cancelled templates and transformation previews have not written any clipboard data");
        controller.Dismiss();
        var options = history.Options.Copy();
        options.PasteByDefault = true;
        options.HideTitle = true;
        options.HideFooter = false;
        options.SearchField = SearchFieldMode.Always;
        options.AutoPreview = false;
        options.NotifyOnSelection = options.PlayFeedbackSound = false;
        output.Notifications.Clear();
        history.Configure(options);
        history.Add(Clip.FromText("next"), "fixture");
        history.Add(Clip.FromText("repeat me"), "fixture");
        var editor = new TextBox();
        var first = new Window { Content = editor, Width = 200, Height = 100 };
        var field = new Forms.TextBox { Text = "[replace]" };
        var neighbor = new Forms.TextBox { Top = 30 };
        using var second = new Forms.Form { Controls = { field, neighbor }, Width = 200, Height = 100 };
        try
        {
            first.Show();
            first.Activate();
            editor.Focus();
            Program.Pump(60);
            controller.Open();
            Program.Pump(60);
            picker.Query.Text = "repeat";
            picker.UpdateLayout();
            Check(!picker.KeepOpen && picker.KeepOpenButton.IsVisible && !picker.PickerTitle.IsVisible &&
                picker.TitleGrip.ActualWidth > 50 && picker.TitleGrip.ActualHeight > 10 && picker.TitleGrip.Cursor == Cursors.SizeAll,
                "The header has a drag area and an opt-in pin even with the title hidden");
            picker.KeepOpenButton.IsChecked = true;
            Check(picker.Topmost && Equals(picker.KeepOpenButton.ToolTip, L.T("Stop keeping Maccy on top")),
                "Pinning the window updates its tooltip");
            Desktop.GetWindowRect(picker.Handle, out var initial);
            Desktop.SetWindowPos(picker.Handle, IntPtr.Zero, initial.Left + 18, initial.Top + 12, 0, 0, 0x15);
            Desktop.GetWindowRect(picker.Handle, out var moved);
            Check(moved.Left != initial.Left && moved.Top != initial.Top && options.Position != 4,
                "The picker can be moved outside last-position mode");
            static System.Drawing.Point Center(FrameworkElement element)
            {
                var point = element.PointToScreen(new Point(element.ActualWidth / 2, element.ActualHeight / 2));
                return new System.Drawing.Point((int)point.X, (int)point.Y);
            }
            picker.UpdateLayout();
            var container = (ListBoxItem)picker.Results.ItemContainerGenerator.ContainerFromItem(picker.Results.SelectedItem);
            Check(picker.IsSelectionAt(Center(container)) && picker.IsSelectionAt(Center(picker.ActionButton)) &&
                !picker.IsSelectionAt(Center(picker.Query)) && !picker.IsSelectionAt(Center(picker.TitleGrip)),
                "Only selection clicks bypass activation, leaving search and the title bar interactive");
            void UseSelection(bool clickRow, bool transientActivation = false, bool staleControl = false)
            {
                var query = picker.Query.Text;
                var selected = picker.Selected.Id;
                picker.UpdateLayout();
                var element = clickRow ? (FrameworkElement)picker.Results.ItemContainerGenerator.ContainerFromItem(picker.Results.SelectedItem)
                    : picker.ActionButton;
                // WPF checks the actual pointer position before processing mouse messages.
                // Move only the window on the hidden desktop, never the user's cursor.
                var center = Center(element);
                var cursor = Forms.Cursor.Position;
                Desktop.GetWindowRect(picker.Handle, out var before);
                Desktop.SetWindowPos(picker.Handle, IntPtr.Zero, before.Left + cursor.X - center.X, before.Top + cursor.Y - center.Y, 0, 0, 0x15);
                Program.Pump(40);
                Desktop.GetWindowRect(picker.Handle, out var atClick);
                if (!picker.IsActive)
                {
                    output.ForegroundUnavailable = transientActivation;
                    var activation = SendMessage(picker.Handle, Desktop.MouseActivate, picker.Handle, (IntPtr)0x02010001);
                    Check(activation == (IntPtr)(transientActivation ? 1 : 3), transientActivation
                        ? "When Windows clears the foreground, the picker accepts activation so it can return focus"
                        : "A click preserves the editor's existing foreground");
                    output.ForegroundUnavailable = false;
                    if (transientActivation) picker.Activate();
                }
                var origin = picker.PointToScreen(new Point());
                var clientPoint = (IntPtr)(((cursor.Y - (int)origin.Y) << 16) | (cursor.X - (int)origin.X));
                SendMessage(picker.Handle, 0x0200, IntPtr.Zero, clientPoint); // WM_MOUSEMOVE
                // ButtonBase also checks VK_LBUTTON on the receiving thread's input queue.
                var keys = new byte[256];
                if (!GetKeyboardState(keys)) throw new InvalidOperationException("Cannot query test input state.");
                var pressed = (byte[])keys.Clone();
                pressed[1] = 0x80;
                // While the picker is inactive, the destination receives Ctrl+V's key-up.
                // Exercise a stale Ctrl in the picker's queue with no physical key held.
                if (staleControl) pressed[0x11] = pressed[0xA2] = 0x80;
                try
                {
                    if (!SetKeyboardState(pressed)) throw new InvalidOperationException("Cannot simulate a left click.");
                    SendMessage(picker.Handle, 0x0201, (IntPtr)1, clientPoint); // WM_LBUTTONDOWN
                    pressed[1] = 0;
                    SetKeyboardState(pressed);
                    if (staleControl) Check(Keyboard.Modifiers == ModifierKeys.Control && !Desktop.Held(0x11),
                        "The inactive thread can have a stale Ctrl state after paste");
                    SendMessage(picker.Handle, 0x0202, IntPtr.Zero, clientPoint); // WM_LBUTTONUP
                }
                finally { SetKeyboardState(keys); }
                Program.Pump(250);
                Desktop.GetWindowRect(picker.Handle, out var current);
                Check(picker.IsVisible && picker.Query.Text == query && picker.Selected?.Id == selected &&
                    history.Items.Contains(picker.Selected) && current.Left == atClick.Left && current.Top == atClick.Top,
                    "Pinned window retains its position, search and a live selection after paste");
            }
            UseSelection(true);
            Check(editor.Text == "repeat me" && first.IsActive &&
                output.Destination == new WindowInteropHelper(first).Handle, "Pinned picker returns focus to the paste destination");
            second.Show();
            second.Activate();
            field.Focus();
            field.Select(1, 7);
            Program.Pump(40);
            Check(!picker.IsActive && picker.IsVisible && !picker.ActionButton.Focusable, "Inactive pinned history stays visible without taking keyboard focus");
            UseSelection(true);
            Check(field.Focused && field.Text == "[repeat me]" && neighbor.Text == "",
                "Clicking inactive history replaces only the selection in the focused field");
            Program.Pump(1000);
            UseSelection(true, transientActivation: true);
            Check(field.Focused && field.Text == "[repeat merepeat me]",
                "The next click pastes into the same field even when Windows reports no foreground during WM_MOUSEACTIVATE");
            picker.Query.Clear();
            picker.Results.SelectedItem = picker.Results.Items.Cast<Row>().Single(item => item.Entry.Title == "next");
            UseSelection(true);
            UseSelection(true, staleControl: true);
            Check(field.Focused && field.Text == "[repeat merepeat menextnext]" && neighbor.Text == "",
                "Successive clicks on different and repeated items keep the same caret without reselecting the destination");
            var repeated = field.Text;
            picker.Query.Text = "repeat";
            neighbor.Focus();
            Check(Desktop.FocusedControl(second.Handle) == neighbor.Handle, "A second edit control has its own focused HWND");
            UseSelection(false);
            Check(neighbor.Text == "repeat me" && field.Text == repeated && editor.Text == "repeat me",
                "Repeated pastes follow the most recently active field");
            picker.Activate();
            controller.Choose(picker.Selected, ModifierKeys.Alt);
            Program.Pump(60);
            Check(picker.IsVisible && output.Writes == 7 && neighbor.Text == "repeat me",
                "The alternate copy action also leaves a pinned window open");
            Check(output.Notifications.Count == 0, "Pinned copies and pastes respect disabled selection notifications");
            void ChangeTargetDuringPaste()
            {
                second.Activate();
                neighbor.Focus();
                SendMessage(picker.Handle, Desktop.MouseActivate, picker.Handle, (IntPtr)0x02010001);
                picker.ActionButton.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
                first.Activate();
                editor.Focus();
                Program.Pump(220);
            }
            ChangeTargetDuringPaste();
            Check(output.Writes == 8 && output.Notifications.Count == 0 && editor.Text == "repeat me" && neighbor.Text == "repeat me",
                "Switching windows cancels the paste without an unwanted Ctrl+V notification");
            options = history.Options.Copy();
            options.NotifyOnSelection = true;
            history.Configure(options);
            ChangeTargetDuringPaste();
            Check(output.Writes == 9 && output.Notifications.SequenceEqual(new[] { L.T("Item copied. Press Ctrl+V in the destination app to paste.") }),
                "An opted-in failed paste sends exactly one notification");
            controller.Dismiss();
            Check(!picker.IsVisible && picker.KeepOpen, "Explicit dismissal works without forgetting the pin during the session");
            options = history.Options.Copy();
            options.NotifyOnSelection = false;
            history.Configure(options);
            output.Notifications.Clear();
            editor.CaretIndex = editor.Text.Length;
            controller.Open();
            picker.KeepOpenButton.IsChecked = false;
            picker.Query.Text = "repeat";
            controller.Choose(picker.Selected, ModifierKeys.None);
            Program.Pump(250);
            Check(!picker.IsVisible && output.Writes == 10 && editor.Text == "repeat merepeat me" && output.Notifications.Count == 0,
                "Unpinning restores ordinary paste and dismissal without a notification");
        }
        finally { first.Close(); }
    }

    private static void LocalizedControls(Controller controller, History history)
    {
        var previous = L.Language;
        int checkedLanguages = 0;
        try
        {
            foreach (var language in L.Languages)
            {
                L.Language = language;
                var settings = new PreferencesWindow(history.Options, _ => null, history: history);
                var smart = new SmartPasteWindow(Clip.FromText("abc"), null, history.Options, controller.Transfers);
                var editor = new PinEditor(history, history.Items.First(item => item.Pin != null));
                try
                {
                    if (settings.Title != L.T("Maccy preferences") || !Equals(settings.PinsTab.Header, L.T("Pins")) ||
                        !Equals(settings.DeletePin.Content, L.T("Delete item")) || !Equals(settings.Unpin.Content, L.T("Unpin")) ||
                        settings.DeleteQuestion.Text != L.T("Delete this pin from clipboard history?") ||
                        !Equals(settings.Presentation.Content, L.T("Presentation mode")) ||
                        !Equals(settings.Expiration.Content, L.T("Delete unpinned items after their last copy")) ||
                        !Equals(settings.Retention.Items[2], L.T("Weeks")) ||
                        settings.PinInstructions.Text.Contains("{0}") || !editor.TemplateHint.Text.Contains("{name}") ||
                        smart.ActionsTitle.Text != L.T("Smart Paste") || !smart.Actions.Items.Contains(L.T("Uppercase")) ||
                        !Equals(smart.PasteButton.Content, L.T("Paste")) ||
                        settings.FlowDirection != (language is "ar" or "ckb" or "fa" or "he" ? FlowDirection.RightToLeft : FlowDirection.LeftToRight))
                        throw new InvalidOperationException("Incorrect window localization: " + language);
                    checkedLanguages++;
                }
                finally { editor.Close(); smart.Close(); settings.Close(); }
            }
        }
        finally { L.Language = previous; }
        Check(checkedLanguages == 43, "All 43 languages load translated preferences, pins, template fields and Smart Paste controls");
    }

    internal static void Windows(Application app, Controller controller, History history, string directory)
    {
        var picker = app.Windows.OfType<Picker>().Single();
        LocalizedControls(controller, history);
        void Click(Button b) => b.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        void Dialog<T>(Action open, Action<T> test) where T : Window
        {
            Exception failure = null;
            app.Dispatcher.BeginInvoke(DispatcherPriority.ApplicationIdle, new Action(() => {
                var window = app.Windows.OfType<T>().Single(w => w.IsVisible && w != picker);
                try { test(window); }
                catch (Exception ex) { failure = ex; }
                finally { if (window.IsVisible) window.Close(); }
            }));
            open();
            if (failure != null) throw failure;
        }
        Dialog<PreferencesWindow>(controller.Settings, w => {
            w.Presentation.IsChecked = true;
            w.Expiration.IsChecked = true;
            w.RetentionAmount.Text = "0";
            Click(w.SaveButton);
            Check(w.IsVisible && w.Error.Text.Length > 0, "Invalid retention does not clear history");
            w.RetentionAmount.Text = "3";
            w.Retention.SelectedIndex = (int)RetentionUnit.Weeks;
            Click(w.SaveButton);
        });
        Check(history.Options.RetentionAmount == 3 && history.Options.RetentionUnit == RetentionUnit.Weeks &&
            history.Options.PresentationMode, "Privacy settings persist through the preferences window");
        history.Add(Clip.FromText("Test {name}"), "fixture");
        controller.Open();
        var id = picker.Selected.Id;
        controller.Pin();
        picker.Present(picker.Handle);
        picker.Refresh(id);
        Dialog<PinEditor>(controller.EditItem, editor => {
            editor.TemplateMode.IsChecked = true;
            Click(editor.AddDestination);
            Check(editor.Apps.Text == "Maccy.Checks" && !editor.AddDestination.IsEnabled, "Pin editor adds the current process only once");
            Click(editor.SaveButton);
        });
        picker.Present(picker.Handle);
        Program.Pump(400);
        var first = picker.Results.Items.Cast<Row>().First(row => row.Entry.Pin != null);
        Check(first.Entry.Id == id && first.Prioritized && first.Entry.IsTemplate && history.Items.First().Id != id,
            "Context pins follow the destination without changing saved pin order");
        picker.Results.SelectedItem = first;
        picker.Results.ScrollIntoView(first);
        picker.UpdateLayout();
        var container = picker.Results.ItemContainerGenerator.ContainerFromItem(first);
        var content = Find<Grid>(container, "RowContent");
        Check(picker.PrivacyIndicator.IsVisible && picker.PrivacyMessage.Text.Contains("blurred") &&
            !picker.PickerTitle.IsVisible && !picker.Footer.IsVisible, "The blur notice is visible even in a compact picker");
        Check(content.Effect is BlurEffect && first.Tip == null && !picker.IsPreviewOpen &&
            picker.Results.Items.Cast<Row>().All(row => row.Blurred), "Presentation mode blurs rows, disables tips and prevents automatic previews");
        first.Reveal(true);
        Check(content.Effect == null, "Revealing an item removes the blur");
        first.Reveal(false);
        var sequence = WindowsClipboard.GetClipboardSequenceNumber();
        Dialog<Window>(() => controller.Choose(first.Entry, System.Windows.Input.ModifierKeys.None), w => {
            Check(Find<TextBox>(w) != null, "Templates prompt for the named field before copying");
        });
        Check(WindowsClipboard.GetClipboardSequenceNumber() == sequence && picker.IsVisible,
            "Cancelling a template leaves the clipboard unchanged");
        var input = Clip.FromText("Bonjour");
        input.Parts.Add(ClipFormat.LocalOnly, new byte[4]);
        var smart = new SmartPasteWindow(input, null, history.Options, controller.Transfers);
        Dialog<SmartPasteWindow>(() => smart.ShowDialog(), w => {
            Check(!w.ResultPanel.IsVisible, "Smart Paste previews stay hidden in presentation mode");
            Click(w.Reveal);
            w.Actions.SelectedIndex = 1;
            Check(w.TextPreview.Text == "BONJOUR", "Smart Paste previews the selected transformation");
            Click(w.CopyButton);
        });
        Check(!smart.Paste && smart.Result.PlainText == "BONJOUR" && smart.Result.Parts.ContainsKey(ClipFormat.LocalOnly) &&
            input.PlainText == "Bonjour", "Smart Paste stages a private transformed copy and preserves the original");
        var image = SmartActions.ImageClip(SmartActions.GenerateQr("Smart Paste"));
        var imageWindow = new SmartPasteWindow(image, "test OCR", history.Options, controller.Transfers);
        Dialog<SmartPasteWindow>(() => imageWindow.ShowDialog(), w => {
            void Choose(string label)
            {
                w.Actions.SelectedItem = L.T(label);
                var end = DateTime.UtcNow.AddSeconds(5);
                while (!w.CopyButton.IsEnabled && DateTime.UtcNow < end) Program.Pump(25);
                Check(w.CopyButton.IsEnabled, "Image action available: " + label + " " + w.Status.Text);
            }
            Choose("Read QR code");
            Check(w.TextPreview.Text == "Smart Paste", "The QR reader returns text without opening a link");
            Choose("Resize to 50%");
            Check(w.PicturePreview.Source is System.Windows.Media.Imaging.BitmapSource { PixelWidth: 256, PixelHeight: 256 },
                "The image preview uses half-size pixels");
            Choose("Recognized text");
            Check(w.TextPreview.Text == "test OCR", "Image actions include the stored OCR result");
            Choose("Compress as JPEG");
            Click(w.PasteButton);
        });
        Check(imageWindow.Paste && imageWindow.Result.Parts.ContainsKey(ClipFormat.Jpeg) &&
            imageWindow.Result.Parts.ContainsKey(ClipFormat.Dib), "JPEG paste includes an interoperable DIB fallback");
        controller.TogglePresentation();
        picker.Present();
        Check(!picker.PrivacyIndicator.IsVisible && picker.Results.Items.Cast<Row>().All(row => !row.Blurred) &&
            picker.Results.Items.Cast<Row>().First(row => row.Entry.Pin != null).Entry == history.Items.First(),
            "Turning off presentation and changing destination restore normal rows and pin order");
        var toDelete = history.Items.First().Id;
        Dialog<PreferencesWindow>(controller.Settings, settings => {
            settings.Categories.SelectedItem = settings.PinsTab;
            settings.PinsList.SelectedIndex = 0;
            var selected = history.Items.First();
            Dialog<PinEditor>(() => Click(settings.EditPin), editor => {
                editor.Apps.Text = "WINWORD, outlook.exe";
                Click(editor.SaveButton);
            });
            Check(history.Items.Single(i => i.Id == selected.Id).MatchesApp("outlook"), "Preferences offers a working pin editor with application priority");
            Click(settings.DeletePin);
            Check(settings.DeletePrompt.IsVisible && history.Items.Any(i => i.Id == selected.Id), "Deleting a pin asks for confirmation");
            Click(settings.KeepPin);
            Check(!settings.DeletePrompt.IsVisible && history.Items.Any(i => i.Id == selected.Id), "Cancelling keeps the pin");
            void Press(UIElement control, Key key) => control.RaiseEvent(new KeyEventArgs(Keyboard.PrimaryDevice,
                PresentationSource.FromVisual(settings), Environment.TickCount, key) { RoutedEvent = Keyboard.PreviewKeyDownEvent });
            Press(settings.PinsList, Key.Delete);
            Check(settings.DeletePrompt.IsVisible && settings.KeepPin.IsKeyboardFocused, "Delete focuses the safe choice");
            Press(settings.KeepPin, Key.Escape);
            Check(!settings.DeletePrompt.IsVisible && settings.IsVisible, "Escape cancels the prompt and keeps preferences open");
            Click(settings.DeletePin);
            settings.PinsList.SelectedIndex = 1;
            Check(!settings.DeletePrompt.IsVisible, "Changing the selection cancels a pending deletion");
            Click(settings.Unpin);
            Check(history.Items.Single(i => i.Id == id).Pin == null && settings.PinsList.Items.Count == 1, "Unpin keeps the original item in history");
            Click(settings.DeletePin);
            Click(settings.ConfirmDeletePin);
            Check(!history.Items.Any(i => i.Id == selected.Id) && settings.PinsList.Items.Count == 0 &&
                !settings.DeletePin.IsEnabled && !settings.Unpin.IsEnabled && !settings.EditPin.IsEnabled,
                "A confirmed deletion removes only the selected entry and disables actions on an empty list");
        });
        var saved = new History(directory);
        Check(!saved.Items.Any(item => item.Id == toDelete) && saved.Items.Single(item => item.Id == id).Pin == null,
            "Pin removal and unpinning persist after closing preferences without saving");
    }
}
