// Drives the production Rust executable via the desktop, using scratch Office
// windows. The reference assembly only creates/reads the temporary history.
using System;
using System.IO;
using System.Linq;
using System.Threading;
using System.Diagnostics;
using System.Runtime.InteropServices;
using Maccy.Windows;
using Forms = System.Windows.Forms;

internal static class RustOffice
{
    [STAThread]
    static int Main(string[] args)
    {
        if (args.Length == 2 && args[0] == "--stacks" && File.Exists(args[1])) {
            try { OfficeChecks.RunStacks(Path.GetFullPath(args[1])); return 0; }
            catch (Exception ex) { Console.Error.WriteLine(ex.GetType().Name + ": " + ex.Message); return 1; }
        }
        if (args.Length != 2 || args[0] != "--office" || !File.Exists(args[1]) ||
            !File.Exists(Path.Combine(Path.GetDirectoryName(Path.GetFullPath(args[1])), "maccy-cli.exe")))
            return 2;
        try { OfficeChecks.RunRust(Path.GetFullPath(args[1])); return 0; }
        catch (Exception ex) { Console.Error.WriteLine(ex.GetType().Name + ": " + ex.Message); return 1; }
    }
}

internal static partial class OfficeChecks
{
    [DllImport("user32")] private static extern IntPtr GetClipboardOwner();
    [DllImport("user32")] private static extern uint GetClipboardSequenceNumber();
    [DllImport("user32")] private static extern bool OpenClipboard(IntPtr owner);
    [DllImport("user32")] private static extern bool EmptyClipboard();
    [DllImport("user32")] private static extern bool CloseClipboard();
    [DllImport("user32")] private static extern IntPtr SetClipboardData(uint format, IntPtr data);
    [DllImport("user32", CharSet = CharSet.Unicode)] private static extern uint RegisterClipboardFormat(string name);
    [DllImport("kernel32")] private static extern IntPtr GlobalAlloc(uint flags, UIntPtr size);
    [DllImport("kernel32")] private static extern IntPtr GlobalLock(IntPtr block);
    [DllImport("kernel32")] private static extern bool GlobalUnlock(IntPtr block);
    [DllImport("kernel32")] private static extern IntPtr GlobalFree(IntPtr block);
    [DllImport("user32", CharSet = CharSet.Unicode)] private static extern int GetClassName(IntPtr hwnd, System.Text.StringBuilder buf, int capacity);
    [DllImport("user32")] private static extern IntPtr GetDlgItem(IntPtr h, int id);
    [DllImport("user32", CharSet = CharSet.Unicode)] private static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, string text);
    [DllImport("user32")] private static extern bool PostThreadMessage(uint thread, uint msg, IntPtr w, IntPtr l);
    private static int Owner(IntPtr h) { ClipboardBackup.GetWindowThreadProcessId(h, out int id); return id; }

    // Keep an explicit owner HWND and check for an outside copy while holding
    // the clipboard lock. Allocate every format before replacing any content.
    private static void PublishImage(ClipboardBackup backup, Action guard, string label)
    {
        using var picture = TextImage(label);
        using var png = new MemoryStream();
        using var bitmap = new MemoryStream();
        picture.Save(png, System.Drawing.Imaging.ImageFormat.Png);
        picture.Save(bitmap, System.Drawing.Imaging.ImageFormat.Bmp);
        uint[] formats = { RegisterClipboardFormat("CanUploadToCloudClipboard"), RegisterClipboardFormat("PNG"), 8 };
        byte[][] data = { new byte[4], png.ToArray(), bitmap.ToArray().Skip(14).ToArray() }; // CF_DIB has no file header.
        if (formats.Contains(0u)) throw new InvalidOperationException("Image format registration failed.");
        var blocks = new IntPtr[formats.Length];
        try {
            for (int i = 0; i < blocks.Length; i++) {
                blocks[i] = GlobalAlloc(0x42, new UIntPtr((uint)data[i].Length));
                var p = GlobalLock(blocks[i]);
                if (p == IntPtr.Zero) throw new OutOfMemoryException();
                try { Marshal.Copy(data[i], 0, p, data[i].Length); }
                finally { GlobalUnlock(blocks[i]); }
            }
            Until(() => OpenClipboard(backup.Handle), "The clipboard is busy.");
            try {
                guard();
                if (!EmptyClipboard()) throw new InvalidOperationException("Cannot prepare the synthetic image.");
                for (int i = 0; i < blocks.Length; i++) {
                    if (SetClipboardData(formats[i], blocks[i]) == IntPtr.Zero)
                        throw new InvalidOperationException("Cannot publish the synthetic image.");
                    blocks[i] = IntPtr.Zero;
                }
            } finally { CloseClipboard(); }
        } finally {
            foreach (var block in blocks) if (block != IntPtr.Zero) GlobalFree(block);
        }
    }

    internal static void RunRust(string exe)
    {
        var existingExcel = Process.GetProcessesByName("EXCEL");
        if (existingExcel.Any(p => p.MainWindowHandle != IntPtr.Zero)
            || new[] { "WINWORD", "Maccy" }.Any(n => Process.GetProcessesByName(n).Length != 0))
            throw new InvalidOperationException("Close Word, Excel and Maccy before testing.");
        var existingIds = existingExcel.Select(p => p.Id).ToArray();
        foreach (var process in existingExcel) process.Dispose();
        Forms.Application.OleRequired();
        using var calls = new OfficeMessageFilter();
        IntPtr before = Desktop.GetForegroundWindow();
        using var test = Process.GetCurrentProcess();
        string dir = Path.Combine(Path.GetTempPath(), "MaccyOffice-" + Guid.NewGuid().ToString("N"));
        var history = new History(dir);
        history.Configure(new Preferences { Hotkey = 0x7A, OpeningModifiers = 3, Language = "en",
            Allowlist = true, IgnoredApps = "WINWORD, EXCEL, " + test.ProcessName, AutoPreview = false, HideTray = true,
            PlainByDefault = true, PinGesture = "Ctrl+F7" });
        dynamic word = null, excel = null, doc = null, book = null;
        Process app = null;
        ClipboardBackup backup = null;
        uint thread = 0;
        bool restored = false;
        Func<bool> outsideCopy = null;
        try {
            Console.WriteLine("Preparing independent Word and Excel documents");
            word = Activator.CreateInstance(Type.GetTypeFromProgID("Word.Application", true));
            word.DisplayAlerts = 0;
            doc = word.Documents.Add();
            word.Visible = true;
            IntPtr ww = (IntPtr)(int)doc.ActiveWindow.Hwnd;
            // A hidden COM server can outlive a closed Excel window. Only
            // take ownership after verifying that COM created a fresh server.
            dynamic candidate = Activator.CreateInstance(Type.GetTypeFromProgID("Excel.Application", true));
            int serverId = Owner((IntPtr)(int)candidate.Hwnd);
            if (serverId <= 0 || existingIds.Contains(serverId) || candidate.Workbooks.Count != 0)
                throw new InvalidOperationException("Could not obtain a new empty Excel instance.");
            excel = candidate;
            excel.DisplayAlerts = false;
            book = excel.Workbooks.Add(-4167);
            excel.Visible = true;
            dynamic sheet = book.Worksheets[1];
            IntPtr ew = (IntPtr)(int)excel.Hwnd;
            int wordId = Owner(ww), excelId = Owner(ew);
            Check(wordId > 0 && excelId == serverId && wordId != excelId, "Scratch Office window ownership");
            var start = new ProcessStartInfo(exe, "--background") { UseShellExecute = false };
            start.EnvironmentVariables["MACCY_HISTORY_DIRECTORY"] = dir;
            app = Process.Start(start);
            Until(() => File.Exists(Path.Combine(dir, "session.lock")) && app.WaitForInputIdle(100), "Rust failed to launch.");
            string Cli(string command, bool allowMissing = false)
            {
                if (app.HasExited) throw new InvalidOperationException("Rust stopped.");
                var cli = new ProcessStartInfo(Path.Combine(Path.GetDirectoryName(exe), "maccy-cli.exe"), command) {
                    UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true, RedirectStandardError = true,
                    StandardOutputEncoding = System.Text.Encoding.UTF8
                };
                cli.EnvironmentVariables["MACCY_HISTORY_DIRECTORY"] = dir;
                using var process = Process.Start(cli);
                var output = process.StandardOutput.ReadToEndAsync();
                var errors = process.StandardError.ReadToEndAsync();
                if (!process.WaitForExit(6000)) {
                    process.Kill();
                    throw new TimeoutException("CLI timed out.");
                }
                errors.GetAwaiter().GetResult();
                if (allowMissing && process.ExitCode != 0) return "";
                if (process.ExitCode != 0) throw new InvalidOperationException("CLI " + command + " failed.");
                return output.GetAwaiter().GetResult();
            }
            Check(Cli("capture").Contains("\"paused\":false"), "Rust CLI and isolated profile");
            IntPtr Picker(IntPtr dest) {
                Focus(dest);
                Keys(dest, 0x11, 0x12, 0x7A);
                IntPtr h = IntPtr.Zero;
                Until(() => { h = Desktop.GetForegroundWindow(); return Owner(h) == app.Id &&
                    IsWindowVisible(h) && GetDlgItem(h,101) != IntPtr.Zero; }, "Global shortcut did not focus the Rust picker.", 5);
                thread = ClipboardBackup.GetWindowThreadProcessId(h, out _);
                return h;
            }
            void SetField(IntPtr h, int id, string text) {
                var edit = GetDlgItem(h, id);
                if (Desktop.GetForegroundWindow() != h || Owner(h) != app.Id || edit == IntPtr.Zero ||
                    !IsWindowVisible(edit) || Owner(edit) != app.Id || SendMessage(edit, 0xC, IntPtr.Zero, text) == IntPtr.Zero)
                    throw new InvalidOperationException("Native edit control unavailable.");
            }
            void Find(IntPtr h, string query, string expected = null) {
                SetField(h, 101, query);
                Until(() => Cli("get selected", true).Contains(expected ?? query), "The matching entry was not selected.");
            }
            void Edit(IntPtr h, string body, string alias = null) {
                Keys(h, 0x11, 0x71); // Ctrl+F2
                var dialog = IntPtr.Zero;
                var name = new System.Text.StringBuilder(80);
                Until(() => {
                    dialog = Desktop.GetForegroundWindow();
                    return dialog != h && Owner(dialog) == app.Id && IsWindowVisible(dialog) &&
                        GetClassName(dialog, name, name.Capacity) != 0 && name.ToString() == "Maccy.Rust.Dialog" &&
                        IsWindowVisible(GetDlgItem(dialog, 105)) && IsWindowVisible(GetDlgItem(dialog, 100));
                }, "Native Ctrl+F2 editor did not open.");
                Check((GetDlgItem(dialog, 101) != IntPtr.Zero) == (alias != null) &&
                    (GetDlgItem(dialog, 102) != IntPtr.Zero) == (alias != null),
                    alias == null ? "Native unpinned editor" : "Native pin editor and shortcut selector");
                if (alias != null) {
                    SetField(dialog, 100, alias);
                    SetField(dialog, 102, "EXCEL");
                }
                SetField(dialog, 105, body);
                Keys(dialog, 0x11, 0x0D); // Ctrl+Enter
                Until(() => !IsWindowVisible(dialog) && Desktop.GetForegroundWindow() == h, "Editor did not save and return focus.");
            }
            var picker = Picker(ew);
            Keys(picker, 0x1b);
            Until(() => Desktop.GetForegroundWindow() == ew, "Excel did not regain focus.");
            Check(true, "Global shortcut and focus restoration");
            uint initial = GetClipboardSequenceNumber();
            backup = new ClipboardBackup();
            foreach (int id in new[] { app.Id, excelId, wordId, test.Id }) backup.Track(id);
            outsideCopy = () => {
                int id = Owner(GetClipboardOwner());
                return GetClipboardSequenceNumber() != initial && id != app.Id && id != wordId && id != excelId && id != test.Id;
            };
            void Guard()
            {
                if (outsideCopy()) throw new InvalidOperationException("The clipboard changed outside the test.");
            }
            bool Captured(string s) => History.ReadIndex(dir).Items.Any(item => item.Title.Contains(s));
            const string first = "Maccy violet", second = "Maccy amber", third = "Maccy silver", reverse = "Maccy return journey";
            foreach (var s in new[] { first, second, third }) {
                doc.Content.Text = s;
                Focus(ww);
                doc.ActiveWindow.ActivePane.Activate();
                doc.Range(0, s.Length).Select();
                Guard();
                Keys(ww, 0x11, 'C');
                Until(() => Captured(s), "Word copy was not captured.");
            }
            Check(Cli("get 1").Contains("\"Rtf\""), "Word RTF captured by Rust");
            Focus(ew);
            book.Activate();
            sheet.Activate();
            excel.Goto(sheet.Range["A1"]);
            Keys(ew, 0x1B);
            picker = Picker(ew);
            Find(picker, first);
            Guard();
            Keys(picker, 0x12, 0x0D);
            Receive(ew, () => (string)sheet.Range["A1"].Value2 == first, "Word to Excel paste failed.");
            Guard();
            Check(!Forms.Clipboard.ContainsData(Forms.DataFormats.Rtf) && !Forms.Clipboard.ContainsData(Forms.DataFormats.Html),
                "Word to Rust to Excel A1 via filtered Alt+Enter, plain text");
            excel.Goto(sheet.Range["A2"]);
            picker = Picker(ew);
            foreach (var value in new[] { second, first }) {
                Find(picker, value);
                Keys(picker, 0x11, 0x20);
                Thread.Sleep(120);
            }
            Guard();
            Keys(picker, 0x0D);
            Until(() => Desktop.GetForegroundWindow() == ew && Owner(GetClipboardOwner()) == app.Id, "Stack did not start.");
            Guard();
            Keys(ew, 0x11, 'V');
            Receive(ew, () => (string)sheet.Range["A2"].Value2 == second, "First stack paste failed.");
            sheet.Range["A3"].Select();
            Guard();
            Until(() => Owner(GetClipboardOwner()) == app.Id && Forms.Clipboard.GetText().TrimEnd() == first,
                "The next item was not staged.");
            Guard();
            Keys(ew, 0x11, 'V');
            Receive(ew, () => (string)sheet.Range["A3"].Value2 == first, "Second stack paste failed.");
            Check(true, "Two ordered Ctrl+V stack pastes in Excel");
            sheet.Range["C1"].Value2 = reverse;
            sheet.Range["C1"].Select();
            Focus(ew);
            Guard();
            Keys(ew, 0x11, 'C');
            Thread.Sleep(550);
            Guard();
            if (Forms.Clipboard.ContainsData("ExcludeClipboardContentFromMonitorProcessing")) {
                Check(!Captured(reverse), "Excel excluded range ignored");
                Keys(ew, 0x1B);
                Keys(ew, 0x71);
                Thread.Sleep(160);
                Keys(ew, 0x10, 0x24);
                Guard();
                Keys(ew, 0x11, 'C');
                Thread.Sleep(550);
                Keys(ew, 0x1B);
            }
            Until(() => Captured(reverse), "Excel copy was not captured.");
            doc.Content.Text = "";
            Focus(ww);
            doc.ActiveWindow.ActivePane.Activate();
            doc.Range(0,0).Select();
            picker = Picker(ww);
            Find(picker, reverse);
            Guard();
            Keys(picker, 0x12, 0x0D);
            Receive(ww, () => ((string)doc.Content.Text).TrimEnd() == reverse, "Excel to Word paste failed.");
            Check(true, "Excel to Rust to Word via Alt+Enter");
            Focus(ew);
            Keys(ew, 0x1b);
            Until(() => Convert.ToInt32(excel.CutCopyMode) == 0, "Excel did not release its range.");
            sheet.Range["A4"].Select();
            picker = Picker(ew);
            Find(picker, third);
            Keys(picker, 0x11, 0x76);
            Until(() => History.ReadIndex(dir).Items.Any(i => i.Title == third && i.Pin != null), "Custom pin shortcut failed.");
            Keys(picker, 0x1b);
            Until(() => Desktop.GetForegroundWindow() == ew, "Excel did not regain focus after pin.");
            Guard();
            Check(Cli("select 1").Contains("\"pasted\":false") && Forms.Clipboard.ContainsData(Forms.DataFormats.Rtf),
                "CLI select preserved Word formatting on the pin");
            Guard();
            Keys(ew, 0x11, 'V');
            Receive(ew, () => (string)sheet.Range["A4"].Value2 == third, "Pin paste failed.");
            Check(true, "Custom pin shortcut, CLI restore and rich paste into Excel A4");

            const string revised = "Maccy amber revised", alias = "Reusable greeting", pinBody = "Maccy edited pin";
            // Office can republish the same text with a different set of
            // representations. Follow the first match, just like the picker.
            var matches = History.ReadIndex(dir).Items.Where(i => i.Title == second && i.Pin == null).ToList();
            Console.WriteLine("Matching synthetic records before edit: " + matches.Count);
            var originalId = matches.First().Id;
            sheet.Range["A5"].Select();
            picker = Picker(ew);
            Find(picker, second, originalId.ToString());
            Edit(picker, revised);
            Until(() => History.ReadIndex(dir).Items.Any(i => i.Id == originalId && i.Kind == "Text" &&
                i.Pin == null && i.Title == revised), "Unpinned rich item did not convert to plain text.");
            Find(picker, revised, originalId.ToString());
            Guard();
            Keys(picker, 0x12, 0x0D);
            Receive(ew, () => (string)sheet.Range["A5"].Value2 == revised, "Edited item did not paste.");
            Check(true, "Ctrl+F2 edited the same unpinned item and pasted its new text into Excel A5");

            var pin = History.ReadIndex(dir).Items.Single(i => i.Title == third && i.Pin != null);
            sheet.Range["A6"].Select();
            picker = Picker(ew);
            Find(picker, third, pin.Id.ToString());
            Edit(picker, pinBody, alias);
            Until(() => History.ReadIndex(dir).Items.Any(i => i.Id == pin.Id && i.Pin == pin.Pin &&
                i.PinApps == "EXCEL" && i.Title == alias && i.Kind == "Text"), "Pin properties did not persist.");
            Find(picker, alias, pin.Id.ToString());
            Guard();
            Keys(picker, 0x12, 0x0D);
            Receive(ew, () => (string)sheet.Range["A6"].Value2 == pinBody, "Edited pin did not paste.");
            Check(true, "Ctrl+F2 changed the pin alias, app and content and pasted its body into Excel A6");

            const string imageText = "Saffron lighthouse";
            PublishImage(backup, Guard, imageText);
            Until(() => History.ReadIndex(dir).Items.Any(i => i.Kind == "Image" &&
                i.RecognizedText?.Contains(imageText) == true), "The synthetic image was not indexed by OCR.", 25);
            var imageId = History.ReadIndex(dir).Items.Single(i => i.Kind == "Image" &&
                i.RecognizedText?.Contains(imageText) == true).Id;
            doc.Content.Text = "";
            Focus(ww);
            doc.ActiveWindow.ActivePane.Activate();
            doc.Range(0,0).Select();
            picker = Picker(ww);
            Find(picker, first); // Prove the OCR search moves selection away from another item.
            Find(picker, imageText, imageId.ToString());
            Guard();
            Keys(picker, 0x12, 0x0D);
            Receive(ww, () => (int)doc.InlineShapes.Count + (int)doc.Shapes.Count == 1, "The OCR match was not pasted as a picture.");
            Guard();
            Check(Owner(GetClipboardOwner()) == app.Id, "OCR search restored the original image through Rust and pasted into Word");
        } finally {
            void StopTest() {
                if (app != null && !app.HasExited) {
                    if (thread != 0) PostThreadMessage(thread, 0x12, IntPtr.Zero, IntPtr.Zero);
                    if (!app.WaitForExit(1500)) { app.Kill(); app.WaitForExit(); }
                }
            }
            try {
                if (backup != null) backup.Finish(() => {
                    // Finish has checked the clipboard owner under its lock. An
                    // outside copy is kept intact. Do not log its owner or data.
                    try { Console.WriteLine("Outside clipboard change: " + (outsideCopy?.Invoke() ?? false)); }
                    finally { StopTest(); }
                });
                else StopTest();
                restored = true;
            } finally {
                void Close(Action action) { try { action(); } catch (COMException) { } }
                if ((object)book != null) Close(() => book.Close(false));
                if ((object)doc != null) Close(() => doc.Close(0));
                if ((object)excel != null) Close(() => { if (excel.Workbooks.Count == 0) excel.Quit(); });
                if ((object)word != null) Close(() => { if (word.Documents.Count == 0) word.Quit(0); });
                foreach (object value in new object[] { book, doc, excel, word })
                    if (value != null && Marshal.IsComObject(value)) Marshal.FinalReleaseComObject(value);
                if (before != IntPtr.Zero) Desktop.SetForegroundWindow(before);
                if (restored && Directory.Exists(dir) && Path.GetDirectoryName(dir) == Path.GetTempPath().TrimEnd('\\'))
                    Directory.Delete(dir, true);
            }
        }
    }
}
