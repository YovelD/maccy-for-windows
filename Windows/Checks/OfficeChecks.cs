using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Automation;
using Maccy.Windows;
using Forms = System.Windows.Forms;

internal static partial class OfficeChecks
{
    [DllImport("user32")] private static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32")] private static extern bool BringWindowToTop(IntPtr hwnd);
    [DllImport("user32")] private static extern bool AttachThreadInput(uint first, uint second, bool attach);
    [DllImport("kernel32")] private static extern uint GetCurrentThreadId();
    [DllImport("user32", SetLastError = true)] private static extern uint SendInput(uint count, Stroke[] input, int size);
    [StructLayout(LayoutKind.Sequential)] private struct Stroke { public uint Type; public StrokeData Data; }
    [StructLayout(LayoutKind.Explicit)] private struct StrokeData
    {
        [FieldOffset(0)] public Keyboard Key;
        [FieldOffset(0)] public Mouse Mouse;
    }
    [StructLayout(LayoutKind.Sequential)] private struct Keyboard { public ushort Code, Scan; public uint Flags, Time; public UIntPtr Extra; }
    [StructLayout(LayoutKind.Sequential)] private struct Mouse { public int X, Y; public uint Data, Flags, Time; public UIntPtr Extra; }
    private static void Until(Func<bool> done, string description, int seconds = 12)
    {
        var timer = Stopwatch.StartNew();
        while (timer.Elapsed < TimeSpan.FromSeconds(seconds))
        {
            try { if (done()) return; }
            catch (Exception ex) when (ex is ElementNotAvailableException || ex is COMException || ex is IOException) { }
            Forms.Application.DoEvents();
            Thread.Sleep(35);
        }
        throw new TimeoutException(description);
    }
    private static void Focus(IntPtr window)
    {
        if (Desktop.GetForegroundWindow() == window) return;
        try { AutomationElement.FromHandle(window).SetFocus(); }
        catch (InvalidOperationException) { }
        var foregroundThread = ClipboardBackup.GetWindowThreadProcessId(Desktop.GetForegroundWindow(), out _);
        var caller = GetCurrentThreadId();
        bool attached = foregroundThread != 0 && foregroundThread != caller && AttachThreadInput(caller, foregroundThread, true);
        try { BringWindowToTop(window); Desktop.SetForegroundWindow(window); }
        finally { if (attached) AttachThreadInput(caller, foregroundThread, false); }
        Until(() => Desktop.GetForegroundWindow() == window, "Could not focus the scratch window.");
    }
    private static void Keys(IntPtr window, params ushort[] keys)
    {
        if (Desktop.GetForegroundWindow() != window) throw new InvalidOperationException("Test window lost focus.");
        Stroke Key(ushort code, bool up) => new() { Type = 1, Data = new StrokeData {
            Key = new Keyboard { Code = code, Flags = up ? 2u : 0u } } };
        var strokes = keys.Select(key => Key(key, false)).Concat(keys.Reverse().Select(key => Key(key, true))).ToArray();
        if (SendInput((uint)strokes.Length, strokes, Marshal.SizeOf(typeof(Stroke))) != strokes.Length)
            throw new System.ComponentModel.Win32Exception();
    }
    private static AutomationElement Element(IntPtr window, string id) => AutomationElement.FromHandle(window)
        .FindFirst(TreeScope.Descendants, new PropertyCondition(AutomationElement.AutomationIdProperty, id));

    private static IntPtr OpenPicker(Process app, IntPtr destination)
    {
        Focus(destination);
        Keys(destination, 0x11, 0x12, 'Y');
        IntPtr picker = IntPtr.Zero;
        var retry = Stopwatch.StartNew();
        Until(() =>
        {
            picker = Desktop.GetForegroundWindow();
            if (picker == destination && retry.ElapsedMilliseconds >= 1400)
            {
                Keys(destination, 0x11, 0x12, 'Y');
                retry.Restart();
            }
            ClipboardBackup.GetWindowThreadProcessId(picker, out int pid);
            return pid == app.Id && IsWindowVisible(picker) && Element(picker, "Query") != null;
        }, "The global shortcut did not open the Maccy picker.");
        return picker;
    }
    private static void SearchFor(IntPtr picker, string query)
    {
        ((ValuePattern)Element(picker, "Query").GetCurrentPattern(ValuePattern.Pattern)).SetValue(query);
        Until(() =>
        {
            var selection = (SelectionPattern)Element(picker, "Results").GetCurrentPattern(SelectionPattern.Pattern);
            return selection.Current.GetSelection().Any(row => row.Current.Name.IndexOf(query, StringComparison.OrdinalIgnoreCase) >= 0);
        }, "The picker did not select a matching history entry for " + query);
    }

    private static void Check(bool success, string label)
    {
        if (!success) throw new InvalidOperationException(label);
        Console.WriteLine("OK  " + label);
    }

    private static void Receive(IntPtr target, Func<bool> received, string failure)
    {
        Until(() => Desktop.GetForegroundWindow() == target, "The destination did not regain focus.");
        // Office can reject keyboard input while servicing a COM automation call. Give its
        // document thread time to process the paste before reading back the cell or document.
        Thread.Sleep(650);
        Until(received, failure);
    }

    internal static Bitmap TextImage(string text)
    {
        var image = new Bitmap(740, 95, PixelFormat.Format24bppRgb);
        using var graphics = Graphics.FromImage(image);
        using var font = new Font("Arial", 32);
        graphics.Clear(Color.White);
        graphics.DrawString(text, font, Brushes.Black, 12, 12);
        return image;
    }

    internal static void Run()
    {
        var before = Desktop.GetForegroundWindow();
        string directory = Path.Combine(Path.GetTempPath(), "MaccyOffice-" + Guid.NewGuid().ToString("N"));
        var history = new History(directory);
        var options = history.Options.Copy();
        options.Hotkey = 'Y';
        options.OpeningModifiers = 3; // Ctrl+Alt
        options.Language = "en";
        options.PlainByDefault = true;
        options.PinGesture = "Ctrl+F7";
        options.DeleteGesture = "Ctrl+F8";
        options.PreviewGesture = "F6";
        history.Configure(options);
        dynamic word = null, excel = null, document = null, book = null;
        Process app = null;
        ClipboardBackup backup = null;
        try
        {
            backup = new ClipboardBackup();
            backup.Track(Process.GetCurrentProcess().Id);
            var probe = new Clip();
            probe.Parts[ClipFormat.Text] = Encoding.Unicode.GetBytes("Maccy sequence probe\0");
            uint written = WindowsClipboard.Restore(backup.Handle, probe, false);
            Check(written == WindowsClipboard.GetClipboardSequenceNumber(), "Restore returns the published clipboard sequence");
            Console.WriteLine("Starting scratch Word and Excel documents");
            word = Activator.CreateInstance(Type.GetTypeFromProgID("Word.Application", true));
            word.DisplayAlerts = 0;
            document = word.Documents.Add();
            word.Visible = true;
            var wordWindow = (IntPtr)(int)document.ActiveWindow.Hwnd;
            excel = Activator.CreateInstance(Type.GetTypeFromProgID("Excel.Application", true));
            excel.DisplayAlerts = false;
            book = excel.Workbooks.Add(-4167);
            excel.Visible = true;
            var excelWindow = (IntPtr)(int)excel.Hwnd;
            ClipboardBackup.GetWindowThreadProcessId(wordWindow, out int wordPid);
            ClipboardBackup.GetWindowThreadProcessId(excelWindow, out int excelPid);
            backup.Track(wordPid);
            backup.Track(excelPid);
            dynamic sheet = book.Worksheets[1];
            string registryKey = @"Software\MaccyChecks-" + Guid.NewGuid().ToString("N");
            string launchPath;
            try
            {
                new StartupRegistration(registryKey).Enabled = true;
                using var key = Microsoft.Win32.Registry.CurrentUser.OpenSubKey(registryKey);
                launchPath = ((string)key.GetValue("Maccy for Windows")).Trim('"');
            }
            finally { Microsoft.Win32.Registry.CurrentUser.DeleteSubKeyTree(registryKey, false); }
            var start = new ProcessStartInfo(launchPath) { UseShellExecute = false };
            start.EnvironmentVariables["MACCY_HISTORY_DIRECTORY"] = directory;
            app = Process.Start(start);
            backup.Track(app.Id);
            Until(() => File.Exists(Path.Combine(directory, "session.lock")) && app.WaitForInputIdle(100), "Maccy did not start.");
            Check(true, "The command written for Windows sign-in launches the isolated Maccy instance");
            // Prove the shortcut is registered before producing clipboard events.
            IntPtr picker = OpenPicker(app, excelWindow);
            Keys(picker, 0x1B);
            Until(() => Desktop.GetForegroundWindow() == excelWindow, "Dismissing the picker did not return focus to Excel.");

            const string first = "Maccy violet", second = "Maccy amber", third = "Maccy silver";
            foreach (var value in new[] { first, second, third })
            {
                document.Content.Text = value;
                Focus(wordWindow);
                document.ActiveWindow.ActivePane.Activate();
                document.Range(0, value.Length).Copy();
                Until(() => History.ReadIndex(directory).Items.Any(item => item.Title.Contains(value)), "Word copy was not captured.");
            }
            sheet.Range["A1"].Select();
            picker = OpenPicker(app, excelWindow);
            SearchFor(picker, first);
            Keys(picker, 0x12, 0x0D);
            Receive(excelWindow, () => (string)sheet.Range["A1"].Value2 == first, "Word history selection did not paste into Excel A1.");
            Check(!Forms.Clipboard.ContainsData(Forms.DataFormats.Rtf) && !Forms.Clipboard.ContainsData(Forms.DataFormats.Html),
                "Default plain-text selection strips Word formatting on the way to Excel A1");

            sheet.Range["A2"].Select();
            picker = OpenPicker(app, excelWindow);
            SearchFor(picker, second);
            Keys(picker, 0x11, 0x20);
            Until(() => Element(picker, "Count").Current.Name.StartsWith("1 marked"), "The first stack item was not marked.");
            SearchFor(picker, first);
            Keys(picker, 0x11, 0x20);
            Until(() => Element(picker, "Count").Current.Name.StartsWith("2 marked"), "The second stack item was not marked.");
            Keys(picker, 0x0D);
            Until(() => Desktop.GetForegroundWindow() == excelWindow, "Stack did not return focus to Excel.");
            Keys(excelWindow, 0x11, 'V');
            Receive(excelWindow, () => (string)sheet.Range["A2"].Value2 == second, "First stack paste did not arrive.");
            sheet.Range["A3"].Select();
            Keys(excelWindow, 0x11, 'V');
            try { Receive(excelWindow, () => (string)sheet.Range["A3"].Value2 == first, "Second stack paste did not arrive."); }
            catch
            {
                string text = Forms.Clipboard.GetText().TrimEnd('\r', '\n');
                Console.WriteLine($"Second stack item staged: {text == first}; still first item: {text == second}; previous item repeated in A3: {(string)sheet.Range["A3"].Value2 == second}; Excel foreground: {Desktop.GetForegroundWindow() == excelWindow}");
                throw;
            }
            Check(true, "Two Ctrl+V presses delivered the marked entries to Excel in order");

            const string imageText = "Saffron lighthouse";
            using (var picture = TextImage(imageText))
            {
                using var png = new MemoryStream();
                picture.Save(png, ImageFormat.Png);
                var data = new Forms.DataObject();
                data.SetData("PNG", false, new MemoryStream(png.ToArray()));
                data.SetData(Forms.DataFormats.Bitmap, true, picture);
                Forms.Clipboard.SetDataObject(data, true);
            }
            Until(() => History.ReadIndex(directory).Items.Any(item => item.RecognizedText?.Contains(imageText) == true),
                "The copied image was not indexed by the OCR engine.");
            document.Content.Text = "";
            Focus(wordWindow);
            document.ActiveWindow.ActivePane.Activate();
            document.Range(0, 0).Select();
            picker = OpenPicker(app, wordWindow);
            SearchFor(picker, imageText);
            Keys(picker, 0x12, 0x0D);
            Receive(wordWindow, () => (int)document.InlineShapes.Count + (int)document.Shapes.Count == 1, "The OCR match did not paste as an image into Word.");
            Check(true, "OCR found the words in a bitmap and Word received the original image");

            const string reverse = "Maccy return journey";
            sheet.Range["C1"].Value2 = reverse;
            sheet.Range["C1"].Select();
            Focus(excelWindow);
            Keys(excelWindow, 0x11, 'C');
            Thread.Sleep(400);
            if (Forms.Clipboard.ContainsData("ExcludeClipboardContentFromMonitorProcessing"))
            {
                Check(WindowsClipboard.Capture(backup.Handle, "", out _, out _) == null, "Excel's excluded range is ignored");
                Keys(excelWindow, 0x1B);
                Keys(excelWindow, 0x71); // F2 edits the cell's text.
                Thread.Sleep(130);
                Keys(excelWindow, 0x10, 0x24); // Shift+Home selects the text inside the cell.
                Keys(excelWindow, 0x11, 'C');
                Thread.Sleep(350);
                Keys(excelWindow, 0x1B);
            }
            document.Content.Text = "";
            Focus(wordWindow);
            document.ActiveWindow.ActivePane.Activate();
            document.Range(0, 0).Select();
            picker = OpenPicker(app, wordWindow);
            SearchFor(picker, reverse);
            Keys(picker, 0x12, 0x0D);
            Receive(wordWindow, () => ((string)document.Content.Text).TrimEnd('\r', '\n') == reverse, "Excel history selection did not paste into Word.");
            Check(true, "Excel → Maccy → Word pasted plain text");

            Focus(excelWindow);
            // End Excel's internal copy mode after the reverse-direction test. While its
            // range marquee is active, Excel may prefer its own range to the system clipboard.
            Keys(excelWindow, 0x1B);
            Until(() => Convert.ToInt32(excel.CutCopyMode) == 0, "Excel did not leave range-copy mode.");
            sheet.Range["A4"].Select();
            picker = OpenPicker(app, excelWindow);
            SearchFor(picker, third);
            Keys(picker, 0x11, 0x76);
            Until(() => History.ReadIndex(directory).Items.Any(item => item.Title.Contains(third) && item.Pin != null), "The item was not pinned.");
            Keys(picker, 0x11, 0x71);
            IntPtr editor = IntPtr.Zero;
            Until(() =>
            {
                editor = Desktop.GetForegroundWindow();
                ClipboardBackup.GetWindowThreadProcessId(editor, out int pid);
                return pid == app.Id && Element(editor, "Alias") != null;
            }, "The pin editor did not open.");
            const string alias = "Reusable greeting", body = "Edited in Maccy";
            ((ValuePattern)Element(editor, "Alias").GetCurrentPattern(ValuePattern.Pattern)).SetValue(alias);
            ((ValuePattern)Element(editor, "Body").GetCurrentPattern(ValuePattern.Pattern)).SetValue(body);
            ((InvokePattern)Element(editor, "SaveButton").GetCurrentPattern(InvokePattern.Pattern)).Invoke();
            Until(() => Desktop.GetForegroundWindow() == picker, "Saving the pin did not return to the picker.");
            SearchFor(picker, alias);
            Keys(picker, 0x12, 0x0D);
            Until(() => History.ReadIndex(directory).Items.Any(item => item.Title == alias && item.Copies > 1),
                "The edited pin was not selected for paste.");
            Receive(excelWindow, () => (string)sheet.Range["A4"].Value2 == body, "Excel did not receive the edited pin.");
            Check(true, "The edited pin was found by its new alias and pasted its new content into Excel");
            AdditionalFeatures(app, directory, wordWindow, document);
        }
        finally
        {
            try
            {
                backup?.Finish(() =>
                {
                    if (app != null && !app.HasExited) { app.Kill(); app.WaitForExit(5000); }
                });
            }
            finally
            {
                if (book != null) book.Close(false);
                if (excel != null) excel.Quit();
                if (document != null) document.Close(false);
                if (word != null) word.Quit(false);
                app?.Dispose();
                if (Desktop.IsWindow(before)) Desktop.SetForegroundWindow(before);
                Directory.Delete(directory, true);
            }
        }
    }
}
