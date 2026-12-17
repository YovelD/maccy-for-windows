using System;
using System.Collections.Specialized;
using System.ComponentModel;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using Maccy.Windows;

internal static class Program
{
    [DllImport("user32", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr CreateWindowStation(string name, uint flags, uint access, IntPtr security);
    [DllImport("user32", SetLastError = true)] private static extern bool SetProcessWindowStation(IntPtr station);
    [DllImport("user32", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr CreateDesktop(string name, IntPtr device, IntPtr mode, uint flags, uint access, IntPtr security);
    [DllImport("user32")] private static extern IntPtr GetProcessWindowStation();
    [DllImport("user32")] private static extern IntPtr GetThreadDesktop(uint thread);
    [DllImport("kernel32")] private static extern uint GetCurrentThreadId();
    [DllImport("user32", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool GetUserObjectInformation(IntPtr handle, int index, StringBuilder value, uint size, out uint needed);
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct Startup
    {
        public int Size;
        public string Reserved, Desktop, Title;
        public int X, Y, Width, Height, CharsX, CharsY, Fill, Flags;
        public short Show, ReservedSize;
        public IntPtr ReservedPtr, Input, Output, Error;
    }
    [StructLayout(LayoutKind.Sequential)]
    private struct Child { public IntPtr Process, Thread; public uint Pid, Tid; }
    [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CreateProcess(string app, StringBuilder command, IntPtr processSecurity, IntPtr threadSecurity,
        bool inherit, uint flags, IntPtr environment, string directory, ref Startup startup, out Child child);
    [DllImport("kernel32")] private static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32")] private static extern uint WaitForSingleObject(IntPtr handle, uint timeout);
    [DllImport("kernel32", SetLastError = true)] private static extern bool GetExitCodeProcess(IntPtr process, out int code);
    [DllImport("user32")] internal static extern bool PostMessage(IntPtr handle, int message, IntPtr wParam, IntPtr lParam);

    private static string ObjectName(IntPtr obj)
    {
        var value = new StringBuilder(512);
        if (!GetUserObjectInformation(obj, 2, value, 1024, out _)) throw new Win32Exception();
        return value.ToString();
    }

    [STAThread]
    private static int Main(string[] args)
    {
        if (args.Contains("--desktop-clipboard"))
        {
            string root = Path.Combine(Path.GetTempPath(), "MaccyClipboard-" + Guid.NewGuid().ToString("N"));
            try
            {
                using var backup = new ClipboardBackup();
                backup.Track(System.Diagnostics.Process.GetCurrentProcess().Id);
                try { ClipboardChecks(root); }
                catch (Exception ex) { Console.Error.WriteLine(ex); throw; }
                return 0;
            }
            catch (Exception ex) { Console.Error.WriteLine(ex); return 1; }
            finally { if (Directory.Exists(root)) Directory.Delete(root, true); }
        }
        if (args.Contains("--office"))
        {
            try { OfficeChecks.Run(); return 0; }
            catch (Exception ex) { Console.Error.WriteLine(ex); return 1; }
        }
        bool native = args.Contains("--clipboard");
        if (args.Contains("--worker"))
        {
            string current = ObjectName(GetThreadDesktop(GetCurrentThreadId()));
            if (!current.StartsWith("MaccyChecks-", StringComparison.Ordinal) ||
                (native && ObjectName(GetProcessWindowStation()) != current)) return 2;
        }
        if (args.Contains("--worker") || (args.Length == 1 && args[0] == "--core"))
        {
            try { Run(args); return 0; }
            catch (Exception ex) { Console.Error.WriteLine(ex); return 1; }
        }
        string name = "MaccyChecks-" + Guid.NewGuid().ToString("N");
        if (native)
        {
            // A private station owns a separate clipboard. Never fall back to the user's clipboard.
            var station = CreateWindowStation(name, 1 /* CWF_CREATE_ONLY */, 0x12F, IntPtr.Zero);
            if (station == IntPtr.Zero || !SetProcessWindowStation(station))
            {
                Console.Error.WriteLine("Unable to create the private clipboard station: " + new Win32Exception().Message +
                    ". Windows requires an elevated terminal for named window stations.");
                return 2;
            }
        }
        var desktop = CreateDesktop(name, IntPtr.Zero, IntPtr.Zero, 0, 0x1FF, IntPtr.Zero);
        if (desktop == IntPtr.Zero) throw new Win32Exception();
        string exe = typeof(Program).Assembly.Location;
        var command = new StringBuilder("\"" + exe + "\" --worker" + (native ? " --clipboard" : args.Contains("--performance") ? " --performance" : ""));
        var startup = new Startup { Size = Marshal.SizeOf(typeof(Startup)), Desktop = ObjectName(GetProcessWindowStation()) + "\\" + name };
        if (!CreateProcess(exe, command, IntPtr.Zero, IntPtr.Zero, true, 0, IntPtr.Zero, null, ref startup, out var child))
            throw new Win32Exception();
        WaitForSingleObject(child.Process, uint.MaxValue);
        if (!GetExitCodeProcess(child.Process, out int code)) throw new Win32Exception();
        CloseHandle(child.Process);
        CloseHandle(child.Thread);
        return code;
    }

    private static void Check(bool success, string label)
    {
        if (!success) throw new InvalidOperationException(label);
        Console.WriteLine("OK  " + label);
    }
    private static Clip Text(string text)
    {
        var clip = new Clip();
        clip.Parts[ClipFormat.Text] = Encoding.Unicode.GetBytes(text + "\0");
        return clip;
    }
    internal static void Pump(int milliseconds)
    {
        var frame = new DispatcherFrame();
        var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(milliseconds) };
        timer.Tick += (_, _) => { timer.Stop(); frame.Continue = false; };
        timer.Start();
        Dispatcher.PushFrame(frame);
    }

    private static void Run(string[] args)
    {
        var root = Path.Combine(Path.GetTempPath(), "MaccyChecks-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(root);
        try
        {
            if (args.Contains("--performance")) { LargeHistoryChecks.Run(root); return; }
            HistoryChecks(root);
            SearchChecks();
            FormatChecks(root);
            FeatureChecks.Core(Path.Combine(root, "features"));
            if (args.Contains("--core")) return;

            Check(LanguageDetection.Detect("Le jardin est plein de fleurs et les oiseaux chantent dans les arbres.")?.StartsWith("fr") == true,
                "The offline Windows language detector identifies French for OCR recognizer selection");
            if (args.Contains("--clipboard")) ClipboardChecks(Path.Combine(root, "ui"));
            else
            {
                PickerChecks(Path.Combine(root, "ui"));
                ScriptChecks.ColdStart(Path.Combine(root, "cold"));
            }
        }
        finally { Directory.Delete(root, true); }
    }

    private static void HistoryChecks(string root)
    {
        var history = new History(root);
        var rich = Text("one");
        rich.Parts.Add(ClipFormat.Rtf, Encoding.ASCII.GetBytes(@"{\rtf1 one}"));
        history.Add(rich, "Writer");
        var original = history.Items.Single();
        history.TogglePin(original);
        var pin = history.Items.Single().Pin;
        history.Add(Text("one"), "Editor");
        var merged = history.Items.Single();
        Check(merged.Id == original.Id && merged.Pin == pin && merged.Copies == 2 && merged.Source == "Writer" &&
            merged.First == original.First && history.Load(merged).Parts.Count == 2, "A plain duplicate retains the rich payload, pin and first-copy metadata");
        var options = history.Options.Copy();
        options.Limit = 1;
        history.Configure(options);
        history.Add(Text("two"), "");
        history.Add(Text("three"), "");
        history = new History(root);
        Check(history.Items.Count == 2 && history.Items[1].Title == "three" && history.Options.Limit == 1, "Restart preserves settings and the newest unpinned item");
        history.Clear(false);
        Check(history.Items.Single().Pin == pin && Directory.GetFiles(root, "*.clip").Length == 1, "Clear unpinned reclaims only unpinned payloads");
        history.Clear(true);
        Check(!new History(root).Items.Any() && Directory.GetFiles(root, "*.clip").Length == 0, "Clear all survives restart");
        Check(Text("  foo\r\nbar\t ").Title() == "··foo⏎bar⇥·", "Maccy whitespace markers");
        rich.Parts.Add(ClipFormat.LocalOnly, new byte[4]);
        history.Add(rich, "Writer");
        original = history.Items.Single();
        history.TogglePin(original);
        history.EditItem(original.Id, "template", "k", null);
        Check(history.Load(history.Items.Single()).Parts.ContainsKey(ClipFormat.Rtf), "Alias and shortcut edits preserve rich content");
        history.EditItem(original.Id, "template", "k", "updated");
        history = new History(root);
        var edited = history.Items.Single();
        var body = history.Load(edited);
        Check(edited.Id == original.Id && edited.Pin == "k" && edited.Title == "template" && body.PlainText == "updated" &&
            body.Parts.Count == 2 && body.Parts.ContainsKey(ClipFormat.LocalOnly), "Edited pin survives restart with its stable ID and cloud preference");
        history.Add(Text("two"), "");
        var second = history.Items.Last();
        history.TogglePin(second);
        history.MovePin(second.Id, -1);
        Check(new History(root).Items[0].Id == second.Id && !history.AvailableKeys(second.Id).Contains("k"),
            "Pin order persists and shortcuts are unique");
        history.Clear(true);
        var settings = history.Options.Copy();
        settings.Limit = 2;
        settings.Sort = SortOrder.MostCopied;
        history.Configure(settings);
        foreach (var value in new[] { "A", "A", "A", "B", "B", "C" }) history.Add(Text(value), "fixture");
        Check(new History(root).Items.Select(e => e.Title).SequenceEqual(new[] { "A", "C" }) &&
            Directory.GetFiles(root, "*.clip").Length == 2, "A fresh C survives a full Most copied history and replaces B on disk");
        var fresh = history.Items.Single(e => e.Title == "C");
        history.EditItem(fresh.Id, fresh.Title, null, "changed");
        var changed = new History(root).Items.Single(e => e.Id == fresh.Id);
        Check(changed.Pin == null && changed.Title == "changed" && history.Load(changed).PlainText == "changed" &&
            changed.First == fresh.First, "Unpinned content edit persists without changing identity, first-copy time or pin status");
        history.TogglePin(changed);
        foreach (var symbol in "[];'./-=\\") history.EditItem(changed.Id, changed.Title, symbol.ToString(), null);
        Check(new History(root).Items.Single(e => e.Id == fresh.Id).Pin == "\\", "All nine punctuation pin shortcuts can be assigned and persisted");
        history.Clear(true);
    }

    private static void SearchChecks()
    {
        var values = new[] { "foo bar baz", "foo bar zaz", "xxx yyy zzz" }.Select(title => new Entry { Title = title }).ToList();
        Check(Search.Filter(values, "FOO", SearchMode.Exact).Count == 2, "Case-insensitive exact search");
        Check(Search.Filter(values, "^foo", SearchMode.Mixed).Count == 2, "Mixed search falls back to regex");
        Check(Search.Filter(values, "[", SearchMode.Regex).Count == 0, "Invalid regex is safe while typing");
        Check(Search.Filter(values, "fbb", SearchMode.Mixed).Count == 2, "Mixed search falls back to fuzzy");
        Check(Search.Filter(values, "z", SearchMode.Fuzzy).SequenceEqual(new[] { values[1], values[2], values[0] }), "Fuzzy ranking matches upstream fixtures");
        var longQuery = new string('s', 65);
        var longValues = new[] { new Entry { Title = longQuery }, new Entry { Title = longQuery + "!" } };
        Check(Search.Filter(longValues, longQuery, SearchMode.Fuzzy).SequenceEqual(longValues.Take(1)),
            "Fuzzy search reproduces the upstream full-string match for patterns longer than a machine word");
        string previousLanguage = L.Language;
        L.Language = "de";
        Check(L.Languages.Length == 43 && L.T("General") == "Allgemein" && L.T("Copy recognized text") != "Copy recognized text",
            "All 43 upstream locales are available and German settings and preview actions use their translated labels");
        L.Language = previousLanguage;
        Check(WindowsClipboard.MatchesApp("KeepassXC", "Editor, keepassxc.EXE"), "Process matching handles case and executable suffix");
    }

    private static void FormatChecks(string root)
    {
        var rich = Text("Grüße 📋");
        rich.Parts.Add(ClipFormat.Rtf, Encoding.ASCII.GetBytes(@"{\rtf1 Hello}"));
        rich.Parts.Add(ClipFormat.LocalOnly, new byte[4]);
        Check(rich.RestoreParts(false).First().Key == ClipFormat.Rtf, "Rich restore offers RTF before plain text");
        var plain = rich.RestoreParts(true).ToDictionary(pair => pair.Key, pair => pair.Value);
        Check(plain.Count == 2 && plain.ContainsKey(ClipFormat.LocalOnly) &&
            Encoding.Unicode.GetString(plain[ClipFormat.Text]) == "Grüße 📋\0", "Plain restore retains Unicode and the cloud opt-out");
        var html = new Clip();
        html.Parts.Add(ClipFormat.Html, Encoding.UTF8.GetBytes("Version:1.0\r\n<html><!--StartFragment--><b>A &amp; B</b><!--EndFragment--></html>"));
        Check(html.Title() == "A & B" && html.RestoreParts(true).Single().Key == ClipFormat.Html,
            "HTML-only fragments keep their native representation when plain text is unavailable");
        var files = new Clip();
        using (var stream = new MemoryStream())
        using (var writer = new BinaryWriter(stream))
        {
            writer.Write(20); writer.Write(0); writer.Write(0); writer.Write(0); writer.Write(1);
            writer.Write(Encoding.Unicode.GetBytes("C:\\One.txt\0D:\\例.png\0\0"));
            files.Parts.Add(ClipFormat.Files, stream.ToArray());
        }
        Check(files.Title() == "C:\\One.txt⏎D:\\例.png" && files.RestoreParts(true).Single().Key == ClipFormat.Files,
            "File drops retain both Unicode paths");
        files.Parts.Add(ClipFormat.Text, Encoding.Unicode.GetBytes("One.txt\0"));
        Check(files.RestoreParts(true).Select(part => part.Key).SequenceEqual(new[] { ClipFormat.Files, ClipFormat.Text }),
            "Plain restore preserves file drops with a text representation");
        var image = new Clip();
        using (var stream = new MemoryStream())
        using (var writer = new BinaryWriter(stream))
        {
            writer.Write(40); writer.Write(2); writer.Write(1); writer.Write((ushort)1); writer.Write((ushort)24);
            writer.Write(new byte[24]); writer.Write(new byte[] { 0, 0, 255, 0, 255, 0, 0, 0 });
            image.Parts.Add(ClipFormat.Dib, stream.ToArray());
        }
        var history = new History(root);
        history.Add(image, "Paint");
        var entry = history.Items.Single();
        Check(entry.Thumbnail?.Length > 0 && history.Load(entry).ImagePreview(100).PixelWidth == 2,
            "Native bitmap data produces a thumbnail and reloads from disk");
        using (var picture = new System.Drawing.Bitmap(91, 47))
        foreach (var (format, encoding) in new[] {
            (ClipFormat.Jpeg, System.Drawing.Imaging.ImageFormat.Jpeg), (ClipFormat.Tiff, System.Drawing.Imaging.ImageFormat.Tiff),
            (ClipFormat.Gif, System.Drawing.Imaging.ImageFormat.Gif) })
        {
            using var stream = new MemoryStream();
            picture.Save(stream, encoding);
            var original = new Clip();
            original.Parts[format] = stream.ToArray();
            history.Add(original, "fixture");
            var reloaded = new History(root);
            var stored = reloaded.Items.Single(e => e.Formats.ContainsKey(format));
            var persisted = reloaded.Load(stored);
            Check(persisted.ImagePreview(25, out int width, out int height, out int bytes)?.PixelWidth == 25 &&
                width == 91 && height == 47 && bytes == stream.Length &&
                persisted.RestoreParts(false).Single().Value.SequenceEqual(original.Parts[format]),
                format + " preview reports the original dimensions and restores the original encoded bytes after restart");
        }
        history.Add(Text(new string('x', 100000)), "");
        var text = history.Items.First(item => item.Kind == "Text");
        Check(text.Title.Length == 1000 && history.Load(text).PlainText.Length == 100000, "Full payload survives title truncation");
    }

    private static void PickerChecks(string directory)
    {
        var application = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
        var history = new History(directory);
        var options = history.Options.Copy();
        options.Paused = true;
        // A running copy of Maccy may own the default global shortcut on this station.
        options.OpeningModifiers = 7;
        options.Hotkey = 0x7A; // Ctrl+Alt+Shift+F11
        history.Configure(options);
        history.Add(Text("First"), "");
        history.Add(Text("Second"), "");
        var image = new Clip();
        using (var picture = OfficeChecks.TextImage("Saffron lighthouse"))
        using (var png = new MemoryStream())
        {
            picture.Save(png, System.Drawing.Imaging.ImageFormat.Png);
            image.Parts.Add(ClipFormat.Png, png.ToArray());
        }
        history.Add(image, "Paint");
        var registryPath = @"Software\MaccyChecks-" + Guid.NewGuid().ToString("N");
        var startup = new StartupRegistration(registryPath);
        var server = new System.Net.Sockets.TcpListener(System.Net.IPAddress.Loopback, 0);
        server.Start();
        try
        {
            var url = new Uri("http://127.0.0.1:" + ((System.Net.IPEndPoint)server.LocalEndpoint).Port);
            var output = new FeatureChecks.TestOutput();
            using var controller = new Controller(application, history, startup, new ReleaseChecker(url), output, output.Notifications.Add);
            var deadline = DateTime.UtcNow.AddSeconds(15);
            while (history.Items.First(item => item.Kind == "Image").RecognizedText == null && DateTime.UtcNow < deadline) Pump(40);
            var indexed = Search.Filter(history.Items, "Saffron lighthouse", SearchMode.Exact).Single();
            Check(new History(directory).Items.First(item => item.Id == indexed.Id).RecognizedText == indexed.RecognizedText &&
                history.Load(indexed).Parts[ClipFormat.Png].SequenceEqual(image.Parts[ClipFormat.Png]),
                "Startup OCR indexes an existing image, persists its text and retains its exact PNG");
            history.Delete(indexed);
            history.SetRecognizedText(indexed, "stale result");
            Check(history.Items.Count == 2, "A late OCR completion cannot recreate a deleted item");
            var picker = application.Windows.OfType<Picker>().Single();
            PostMessage(picker.Handle, Desktop.HotkeyMessage, (IntPtr)1, IntPtr.Zero);
            Pump(120);
            Check(picker.IsVisible && picker.Selected?.Title == "Second", "Hotkey message opens the picker with the most recent copy");
            var query = (TextBox)picker.FindName("Query");
            query.Text = "first";
            Check(picker.Selected?.Title == "First", "Filtering changes picker selection");
            controller.Pin();
            query.Clear();
            Check(history.Items[0].Pin != null && history.Items[0].Title == "First", "Pin command moves the selection into the pinned group");
            query.Text = "missing";
            Check(picker.Selected == null, "Empty results clear the selection");
            query.Text = "second";
            controller.Delete();
            Check(history.Items.Count == 1 && history.Items[0].Title == "First", "Delete acts on the filtered selection");
            controller.Dismiss();
            Check(!picker.IsVisible, "Dismiss hides the picker");
            controller.Open();
            PostMessage(picker.Handle, 0x0112, (IntPtr)0xF060, IntPtr.Zero);
            Pump(65);
            controller.Open();
            Check(picker.IsVisible, "The picker reopens after Alt+F4");
            var settings = new PreferencesWindow(history.Options, _ => null);
            Check(((TextBox)settings.FindName("Limit")).Text == "200", "Preferences load saved values");
            settings.Close();
            application.Dispatcher.BeginInvoke(new Action(() =>
            {
                var window = application.Windows.OfType<PreferencesWindow>().Single(item => item.IsVisible);
                ((TextBox)window.FindName("Limit")).Text = "17";
                ((ComboBox)window.FindName("Mode")).SelectedIndex = (int)SearchMode.Mixed;
                var button = LogicalTreeHelper.FindLogicalNode(window, "SaveButton") as Button;
                button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            }));
            controller.Settings();
            var saved = new History(directory).Options;
            Check(saved.Limit == 17 && saved.Search == SearchMode.Mixed && saved.Paused, "Preferences dialog persists edits and preserves pause state");
            controller.Open();
            application.Dispatcher.BeginInvoke(new Action(() =>
            {
                var editor = application.Windows.OfType<PinEditor>().Single(window => window.IsVisible);
                ((TextBox)editor.FindName("Alias")).Text = "Greeting";
                ((TextBox)editor.FindName("Body")).Text = "Hello from Maccy";
                ((ComboBox)editor.FindName("PinKey")).SelectedItem = "y";
                ((Button)editor.FindName("SaveButton")).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            }));
            controller.EditItem();
            Check(picker.Selected.Title == "Greeting" && picker.Selected.Pin == "y" && history.Load(picker.Selected).PlainText == "Hello from Maccy",
                "Pin editor saves an alias, shortcut and replacement content");
            SettingsChecks.Run(application, controller, history, startup, server, directory);
            FeatureChecks.Windows(application, controller, history, directory);
            FeatureChecks.KeepOpen(controller, picker, history, output);
            controller.Dispose();
            application.Shutdown();
        }
        finally { server.Stop(); Microsoft.Win32.Registry.CurrentUser.DeleteSubKeyTree(registryPath, false); }
    }

    private static void Publish(Action write)
    {
        for (int attempt = 0; ; attempt++)
        {
            try { write(); return; }
            catch (COMException ex) when (ex.ErrorCode == unchecked((int)0x800401D0) && attempt < 12) { Pump(80); }
        }
    }

    private static void ClipboardChecks(string directory)
    {
        var application = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
        var history = new History(directory);
        var options = history.Options.Copy();
        options.OpeningModifiers = 7;
        options.Hotkey = 0x7A; // Ctrl+Alt+Shift+F11
        history.Configure(options);
        using var controller = new Controller(application, history);
        var picker = application.Windows.OfType<Picker>().Single();
        var rich = new DataObject();
        rich.SetText("Grüße 📋");
        rich.SetData(DataFormats.Rtf, @"{\rtf1 Hello}");
        Publish(() => Clipboard.SetDataObject(rich, true));
        Pump(200);
        var entry = history.Items.Single();
        Check(entry.Title == "Grüße 📋" && history.Load(entry).Parts.ContainsKey(ClipFormat.Rtf), "WM_CLIPBOARDUPDATE captures Unicode and RTF");
        PostMessage(picker.Handle, Desktop.HotkeyMessage, (IntPtr)1, IntPtr.Zero);
        Pump(100);
        Check(picker.IsVisible && picker.Selected?.Id == entry.Id, "Hotkey message opens the picker and selects the latest copy");
        ((TextBox)picker.FindName("Query")).Text = "missing";
        Check(picker.Selected == null, "Search updates picker selection");
        ((TextBox)picker.FindName("Query")).Clear();
        controller.Pin();
        var pinned = picker.Selected;
        controller.Choose(pinned, ModifierKeys.None);
        Pump(100);
        Check(!picker.IsVisible && Clipboard.GetText() == "Grüße 📋" && Clipboard.ContainsData(DataFormats.Rtf)
            && history.Items.Single().Copies == 2, "Picker restores rich content without a feedback capture");
        WindowsClipboard.Restore(picker.Handle, history.Load(pinned), true);
        Check(Clipboard.GetText() == "Grüße 📋" && !Clipboard.ContainsData(DataFormats.Rtf), "Plain restore strips formatting");
        controller.Open();
        application.Dispatcher.BeginInvoke(DispatcherPriority.ApplicationIdle, new Action(() => {
            var window = application.Windows.OfType<SmartPasteWindow>().Single(w => w.IsVisible);
            window.Actions.SelectedItem = L.T("Uppercase");
            window.CopyButton.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        }));
        controller.SmartPaste();
        Pump(120);
        Check(Clipboard.GetText() == "Grüße 📋".ToUpper() && history.Items.Count == 1 &&
            history.Load(history.Items.Single()).PlainText == "Grüße 📋", "Smart Paste restores only the result and leaves stored content intact");

        foreach (var marker in new[] { "ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory" })
        {
            var data = new DataObject();
            data.SetText("skip me");
            data.SetData(marker, new MemoryStream(new byte[4]));
            Publish(() => Clipboard.SetDataObject(data, true));
            Pump(90);
            Check(history.Items.Count == 1, "Respects " + marker);
        }
        var local = new DataObject();
        local.SetText("local only");
        local.SetData("CanUploadToCloudClipboard", new MemoryStream(new byte[4]));
        Publish(() => Clipboard.SetDataObject(local, true));
        var restricted = WindowsClipboard.Capture(picker.Handle, "", out _, out _);
        WindowsClipboard.Restore(picker.Handle, restricted, true);
        Check(Clipboard.ContainsData("CanUploadToCloudClipboard"), "Plain restore preserves cloud opt-out");

        var files = new StringCollection { @"C:\Example\one.txt", @"C:\例\two.png" };
        Publish(() => Clipboard.SetFileDropList(files));
        Pump(120);
        var deadline = DateTime.UtcNow.AddSeconds(4);
        while (!history.Items.Any(item => item.Kind == "Files") && DateTime.UtcNow < deadline) Pump(40);
        var fileClip = history.Load(history.Items.First(item => item.Kind == "Files"));
        WindowsClipboard.Restore(picker.Handle, fileClip, false);
        Check(Clipboard.GetFileDropList().Cast<string>().SequenceEqual(files.Cast<string>()), "Multiple Unicode file paths round-trip");
        var picture = BitmapSource.Create(2, 1, 96, 96, PixelFormats.Bgr24, null, new byte[] { 0, 0, 255, 0, 255, 0 }, 6);
        Publish(() => Clipboard.SetImage(picture));
        Pump(120);
        deadline = DateTime.UtcNow.AddSeconds(4);
        while (!history.Items.Any(item => item.Kind == "Image") && DateTime.UtcNow < deadline) Pump(40);
        var image = history.Items.First(item => item.Kind == "Image");
        var captured = history.Load(image);
        WindowsClipboard.Restore(picker.Handle, captured, false);
        Check(image.Thumbnail?.Length > 0 && Clipboard.GetImage()?.PixelWidth == 2, "Image thumbnail and bitmap round-trip");
        var large = Text(new string('x', 100000));
        history.Add(large, "");
        Check(history.Load(history.Items.First(item => item.Kind == "Text" && item.Title.Length == 1000)).PlainText.Length == 100000,
            "Large payloads survive encrypted storage at full length");
        Publish(() => Clipboard.SetText("   \t\r\n"));
        Check(WindowsClipboard.Capture(picker.Handle, "", out _, out _) == null, "Whitespace-only clipboard text is skipped");
        var native = new DataObject();
        native.SetText("native format fixture");
        byte[] csv = Encoding.UTF8.GetBytes("a,b\r\n1,2");
        native.SetData("text/csv", new MemoryStream(csv));
        Publish(() => Clipboard.SetDataObject(native, true));
        var multi = WindowsClipboard.Capture(picker.Handle, "", out _, out _);
        history.Add(multi, "fixture");
        var savedNative = history.Load(history.Items.First(item => item.Title == "native format fixture"));
        WindowsClipboard.Restore(picker.Handle, savedNative, false);
        using (var restoredCsv = Clipboard.GetData("text/csv") as MemoryStream)
            Check(restoredCsv != null && restoredCsv.ToArray().Take(csv.Length).SequenceEqual(csv),
                "Named CSV format round-trips through native capture, encrypted history and restore");
        WindowsClipboard.Restore(picker.Handle, savedNative, true);
        Check(!Clipboard.ContainsData("text/csv") && Clipboard.GetText() == "native format fixture",
            "Remove formatting drops auxiliary native formats when plain text is available");
        using (var largeBytes = new MemoryStream(new byte[33 * 1024 * 1024]))
        {
            var largeData = new DataObject();
            largeData.SetText("large published fixture");
            largeData.SetData("application/octet-stream", largeBytes);
            Publish(() => Clipboard.SetDataObject(largeData, true));
            var capturedLarge = WindowsClipboard.Capture(picker.Handle, "", out _, out _);
            Check(capturedLarge?.NativeParts?["application/octet-stream"].Length >= largeBytes.Length,
                "A 33 MiB native representation and its text both survive clipboard capture");
        }
        var settings = new PreferencesWindow(history.Options, _ => null);
        Check(((TextBox)settings.FindName("Limit")).Text == "200", "Preferences load saved values");
        settings.Close();
        controller.Dispose();
        application.Shutdown();
    }
}
