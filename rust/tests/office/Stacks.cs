// Test-only adapter. Send keystrokes to the production picker and a
// disposable Windows EDIT. Never inspect a personal window's contents.
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using Maccy.Windows;
using Forms = System.Windows.Forms;

internal static partial class OfficeChecks
{
    [DllImport("user32")] private static extern uint GetDpiForWindow(IntPtr window);
    [DllImport("user32")] private static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);
    [DllImport("oleacc")] private static extern int AccessibleObjectFromWindow(
        IntPtr window, uint id, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out Accessibility.IAccessible list);

    internal static void RunStacks(string exe) {
        if (Process.GetProcessesByName("Maccy").Length != 0)
            throw new InvalidOperationException("Close Maccy before testing.");
        Forms.Application.OleRequired();
        var before = Desktop.GetForegroundWindow();
        using var form = new Forms.Form { Text = "Maccy · Ctrl+V", Width = 440, Height = 115 };
        using var edit = new Forms.TextBox { Dock = Forms.DockStyle.Fill, Multiline = true };
        form.Controls.Add(edit);
        form.Show();
        Focus(form.Handle);
        edit.Focus();
        Forms.Application.DoEvents();
        try {
            foreach (bool automatic in new[] { false, true }) TestMode(automatic);
        } finally {
            form.Close();
            if (before != IntPtr.Zero) Desktop.SetForegroundWindow(before);
        }

        void TestMode(bool automatic) {
            var dir = Path.Combine(Path.GetTempPath(), "MaccyStacks-" + Guid.NewGuid().ToString("N"));
            var history = new History(dir);
            history.Configure(new Preferences { Hotkey = 0x7A, OpeningModifiers = 3, Language = "fr",
                AutoPreview = false, HideTray = true, Paused = true, PasteByDefault = automatic });
            foreach (var s in new[] { "Plum-", "Sage-", "Amber-", "Violet-" }) history.Add(Clip.FromText(s), "Fixture");
            var start = new ProcessStartInfo(exe, "--background") { UseShellExecute = false };
            start.EnvironmentVariables["MACCY_HISTORY_DIRECTORY"] = dir;
            using var app = Process.Start(start);
            uint thread = 0;
            ClipboardBackup backup = null;
            void Stop() {
                if (app.HasExited) return;
                if (thread != 0) PostThreadMessage(thread, 0x12, IntPtr.Zero, IntPtr.Zero);
                if (!app.WaitForExit(1600)) { app.Kill(); app.WaitForExit(); }
            }
            try {
                Until(() => File.Exists(Path.Combine(dir, "session.lock")) && app.WaitForInputIdle(100), "Rust failed to launch.");
                uint initial = GetClipboardSequenceNumber();
                backup = new ClipboardBackup();
                backup.Track(app.Id);
                void Guard() {
                    if (app.HasExited || (GetClipboardSequenceNumber() != initial && Owner(GetClipboardOwner()) != app.Id))
                        throw new InvalidOperationException("External clipboard change or test process stopped.");
                }
                void Burst(int count) {
                    Guard();
                    if (Desktop.GetForegroundWindow() != form.Handle || !edit.Focused)
                        throw new InvalidOperationException("Test editor lost focus.");
                    Stroke Key(ushort code, bool up) => new() { Type = 1, Data = new StrokeData {
                        Key = new Keyboard { Code = code, Flags = up ? 2u : 0u } } };
                    var keys = new[] { Key(0x11, false) }
                        .Concat(Enumerable.Range(0,count).SelectMany(_ => new[] { Key('V', false), Key('V', true) }))
                        .Append(Key(0x11, true)).ToArray();
                    if (SendInput((uint)keys.Length, keys, Marshal.SizeOf(typeof(Stroke))) != keys.Length)
                        throw new System.ComponentModel.Win32Exception();
                }
                IntPtr Open() {
                    Guard();
                    Keys(form.Handle, 0x11, 0x12, 0x7A);
                    IntPtr window = IntPtr.Zero;
                    Until(() => {
                        window = Desktop.GetForegroundWindow();
                        return Owner(window) == app.Id && IsWindowVisible(window) && GetDlgItem(window, 101) != IntPtr.Zero;
                    }, "Picker not activated.", 5);
                    thread = ClipboardBackup.GetWindowThreadProcessId(window, out _);
                    return window;
                }
                foreach (bool fast in new[] { false, true }) {
                    edit.Clear();
                    edit.Focus();
                    Guard();
                    var items = History.ReadIndex(dir).Items;
                    var expected = items.Select(item => item.Title).ToArray();
                    var picker = Open();
                    void Click(int x, int y, int flags) {
                        // Use the picker's client coordinates without moving the user's mouse.
                        var point = (IntPtr)((y << 16) | x);
                        if (Desktop.GetForegroundWindow() != picker || Owner(picker) != app.Id ||
                            !PostMessageW(picker, 0x201, (IntPtr)(flags | 1), point) ||
                            !PostMessageW(picker, 0x202, (IntPtr)flags, point))
                            throw new InvalidOperationException("Picker click failed.");
                    }
                    var iid = typeof(Accessibility.IAccessible).GUID;
                    Accessibility.IAccessible list = null;
                    Until(() => AccessibleObjectFromWindow(picker, 0xfffffffc, ref iid, out list) == 0 && list != null,
                        "Could not read the picker accessibility tree.");
                    try {
                        list.accLocation(out int left, out int top, out int width, out int height, 0);
                        if (!fast) Keys(picker, 0x21);
                        for (int i = 0; i < expected.Length; ++i) {
                            if (fast) {
                                list.accLocation(out int x, out int y, out int w, out int h, i+1);
                                Click(x - left + w/2, y - top + h/2, 8); // MK_CONTROL
                            } else {
                                if (i > 0) Keys(picker, 0x28);
                                Keys(picker, 0x11, 0x20);
                            }
                        }
                        // Confirm selection before starting. Never wait for clipboard
                        // staging between successive pastes, even with Ctrl held.
                        Until(() => Enumerable.Range(1, expected.Length).All(i =>
                            list.get_accKeyboardShortcut(i) == "Pile " + i && list.get_accName(i) == expected[i-1]),
                            "Four marked rows were not exposed in selection order.", 5);
                        Guard();
                        if (!fast) Keys(picker, 0x0D);
                        else {
                            int Physical(int v) => (int)Math.Round(v * GetDpiForWindow(picker) / 96.0);
                            Click(width - Physical(56), height - Physical(22), 0);
                        }
                    } finally { Marshal.ReleaseComObject(list); }
                    Until(() => Desktop.GetForegroundWindow() == form.Handle && edit.Focused &&
                        Owner(GetClipboardOwner()) == app.Id, "Selection did not return to EDIT.", 5);
                    string mode = (automatic ? "automatic" : "manual") + (fast ? ", Ctrl+click, button, burst" : ", Ctrl+Space, Enter, sequential");
                    int first = automatic ? 1 : 0;
                    if (fast) {
                        Burst(expected.Length - first);
                    } else {
                        for (int i = 0; i < expected.Length; ++i) {
                            if (i >= first) Burst(1);
                            var prefix = string.Concat(expected.Take(i+1));
                            Until(() => edit.Text == prefix, mode + ": wrong EDIT result after item " + (i + 1), 4);
                        }
                    }
                    try {
                        Until(() => edit.Text == string.Concat(expected) &&
                            History.ReadIndex(dir).Items.All(e => e.Copies == items.Single(i => i.Id == e.Id).Copies + 1),
                            mode + ": wrong final text or usage count.", 6);
                    } catch (TimeoutException) {
                        // Only report synthetic item numbers, never clipboard contents.
                        var observed = edit.Text.Split(new[] { '-' }, StringSplitOptions.RemoveEmptyEntries)
                            .Select(s => Array.IndexOf(expected, s + "-") + 1);
                        var current = History.ReadIndex(dir).Items;
                        var counts = items.Select(item => current.Single(i => i.Id == item.Id).Copies - item.Copies);
                        Console.Error.WriteLine("EDIT item numbers [" + string.Join(",",observed) +
                            "], usage deltas [" + string.Join(",",counts) + "]");
                        throw;
                    }
                    Guard();
                    Check(true, "Four ordered EDIT pastes, each used once (" + mode + ")");
                }
                if (!automatic) {
                    edit.Clear();
                    var first = History.ReadIndex(dir).Items[0].Title;
                    var sequence = GetClipboardSequenceNumber();
                    var picker = Open();
                    Keys(picker, 0x21);
                    Keys(picker, 0x11, 0x20);
                    Keys(picker, 0x28);
                    Keys(picker, 0x11, 0x20);
                    Guard();
                    Keys(picker, 0x0D);
                    Until(() => Desktop.GetForegroundWindow() == form.Handle && edit.Focused &&
                        GetClipboardSequenceNumber() != sequence, "Stack did not start.");
                    Keys(Open(), 0x1B);
                    Until(() => Desktop.GetForegroundWindow() == form.Handle && edit.Focused, "Escape did not restore EDIT.");
                    Burst(2);
                    Until(() => edit.Text == first + first, "Reopening the picker did not cancel the stack.", 3);
                    Check(true, "Reopening cancels staging and restores ordinary Ctrl+V");
                }
            } finally {
                if (backup == null) Stop();
                else backup.Finish(Stop);
                if (Directory.Exists(dir) && Path.GetDirectoryName(dir) == Path.GetTempPath().TrimEnd('\\'))
                    Directory.Delete(dir, true);
            }
        }
    }
}
