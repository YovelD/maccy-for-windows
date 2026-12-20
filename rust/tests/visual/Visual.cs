// Test-only visual references for src/ui/bench.rs. The thread never calls
// SwitchDesktop. RenderTargetBitmap only renders our own synthetic windows.
using System;
using System.ComponentModel;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Runtime.Serialization;
using System.Text;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using Maccy.Windows;

internal static class VisualReference
{
    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr CreateDesktop(string name, IntPtr device, IntPtr mode, uint flags, uint access, IntPtr security);
    [DllImport("user32.dll")]
    private static extern bool CloseDesktop(IntPtr desktop);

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
    private static readonly string Target = Path.GetFullPath(
        Path.Combine(AppDomain.CurrentDomain.BaseDirectory, @"..\..\..\..\..\target"));
    private static string ObjectName(IntPtr obj)
    {
        var value = new StringBuilder(512);
        if (!GetUserObjectInformation(obj, 2, value, 1024, out _)) throw new Win32Exception();
        return value.ToString();
    }

    [STAThread]
    private static int Main(string[] args)
    {
        if (args.Length == 1 && args[0] == "--compare")
        {
            try { return Report.Compare(Target); }
            catch (Exception ex) { Console.Error.WriteLine(ex.Message); return 1; }
        }
        if (args.Length != 0)
        {
            if (args.Length != 1 || !args[0].StartsWith("Maccy-Wpf-", StringComparison.Ordinal)
                || ObjectName(GetThreadDesktop(GetCurrentThreadId())) != args[0]) return 2;
            try { Capture(); return 0; }
            catch (Exception ex) { Console.Error.WriteLine(ex); return 1; }
        }
        var name = "Maccy-Wpf-" + Guid.NewGuid().ToString("N");
        var desktop = CreateDesktop(name, IntPtr.Zero,
            IntPtr.Zero, 0, 0x1ff, IntPtr.Zero);
        if (desktop == IntPtr.Zero)
        {
            Console.Error.WriteLine(new Win32Exception());
            return 1;
        }
        try
        {
            var exe = typeof(VisualReference).Assembly.Location;
            var command = new StringBuilder("\"" + exe + "\" " + name);
            var startup = new Startup { Size = Marshal.SizeOf(typeof(Startup)), Desktop = ObjectName(GetProcessWindowStation()) + "\\" + name };
            if (!CreateProcess(exe, command, IntPtr.Zero, IntPtr.Zero, true, 0, IntPtr.Zero, null, ref startup, out var child))
                throw new Win32Exception();
            CloseHandle(child.Thread);
            try
            {
                WaitForSingleObject(child.Process, uint.MaxValue);
                if (!GetExitCodeProcess(child.Process, out int code)) throw new Win32Exception();
                return code;
            }
            finally { CloseHandle(child.Process); }
        }
        finally { CloseDesktop(desktop); }
    }

    private static void Capture()
    {
        var baseDir = AppDomain.CurrentDomain.BaseDirectory;
        Directory.CreateDirectory(Target);
        var id = Guid.NewGuid().ToString("N");
        var profile = Path.Combine(baseDir, "fixture-" + id);
        var app = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
        try
        {
            L.Language = "fr";
            var history = new History(profile);
            history.Configure(new Preferences
            {
                Limit = 1000, Hotkey = 0, Paused = true, HideTray = true,
                AutoPreview = false, AutoUpdate = false, Language = "fr", Theme = PickerTheme.Light
            });
            foreach (var s in new[]
            {
                "https://example.org/notes",
                "Rendez-vous à 14 h 30",
                "#245BD6",
                "Café, thé et chocolat",
                "Projet Maccy · Windows",
                "Ligne 1\r\nLigne 2",
                "Données de démonstration"
            }) history.Add(Clip.FromText(s), "Fixture");

            // Avoid Controller's hotkey, tray, clipboard listener and updater.
            // The real Picker and text preview read only Controller.History.
            var controller = (Controller)FormatterServices.GetUninitializedObject(typeof(Controller));
            typeof(Controller).GetField("<History>k__BackingField", BindingFlags.Instance | BindingFlags.NonPublic)
                .SetValue(controller, history);
            var picker = new Picker(controller);
            picker.Present();
            var selected = picker.Selected;
            history.TogglePin(selected);
            history.Items[0].Pin = "h"; // Match the fixed shortcut in src/ui/bench.rs.
            picker.Refresh(selected.Id);
            if (picker.Results.Items.Count != 7 || picker.Selected?.Pin == null)
                throw new InvalidOperationException("Unexpected picker selection");
            Save(picker, "picker-light");
            picker.TogglePreview();
            if (!picker.IsPreviewOpen) throw new InvalidOperationException("Missing preview");
            Save(picker, "picker-preview");
            picker.Close();

            // Read a fresh, nonexistent startup key. No Apply or Save action.
            var settings = new PreferencesWindow(history.Options, _ => throw new InvalidOperationException(),
                startup: new StartupRegistration(@"Software\MaccyVisualTest-" + id),
                history: history, storageBytes: history.StorageBytes);
            settings.Show();
            var tabs = new[] { "general", "privacy", "shortcuts", "appearance", "updates", "pins" };
            for (int i = 0; i < tabs.Length; i++)
            {
                settings.Categories.SelectedIndex = i;
                Save(settings, "settings-" + tabs[i]);
            }
            settings.Close();

            void Save(Window window, string name)
            {
                window.UpdateLayout();
                window.Dispatcher.Invoke(() => { }, DispatcherPriority.ContextIdle);
                window.UpdateLayout();
                var frame = (FrameworkElement)VisualTreeHelper.GetChild(window, 0);
                var bitmap = new RenderTargetBitmap((int)Math.Ceiling(frame.ActualWidth),
                    (int)Math.Ceiling(frame.ActualHeight), 96, 96, PixelFormats.Pbgra32);
                bitmap.Render(frame);
                var encoder = new PngBitmapEncoder();
                encoder.Frames.Add(BitmapFrame.Create(bitmap));
                using var output = File.Create(Path.Combine(Target, "wpf-" + name + ".png"));
                encoder.Save(output);
                Console.WriteLine($"{name} {bitmap.PixelWidth}x{bitmap.PixelHeight}");
            }
        }
        finally
        {
            app.Shutdown();
            if (Directory.Exists(profile)) Directory.Delete(profile, true);
        }
    }
}
