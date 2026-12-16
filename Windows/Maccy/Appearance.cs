using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace Maccy.Windows;

internal static class Appearance
{
    [DllImport("user32.dll")] private static extern bool DestroyIcon(IntPtr handle);
    [StructLayout(LayoutKind.Sequential)]
    private struct IconIdentifier { public uint Size; public IntPtr Window; public int Id; public Guid Guid; }
    [DllImport("shell32", ExactSpelling = true)]
    private static extern int Shell_NotifyIconGetRect(ref IconIdentifier icon, out Desktop.Rect bounds);

    internal static Rectangle? TrayBounds(System.Windows.Forms.NotifyIcon icon)
    {
        // Framework 4.8.1 registers its NotifyIcon by HWND and integer ID.
        // The shell cannot return bounds for every hidden/overflow icon.
        const System.Reflection.BindingFlags fields = System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic;
        if (!icon.Visible || icon.GetType().GetField("window", fields)?.GetValue(icon) is not System.Windows.Forms.NativeWindow window ||
            icon.GetType().GetField("id", fields)?.GetValue(icon) is not int id) return null;
        var key = new IconIdentifier { Size = (uint)Marshal.SizeOf<IconIdentifier>(), Window = window.Handle, Id = id };
        if (Shell_NotifyIconGetRect(ref key, out var rect) != 0 || rect.Right <= rect.Left || rect.Bottom <= rect.Top) return null;
        return Rectangle.FromLTRB(rect.Left, rect.Top, rect.Right, rect.Bottom);
    }
    private static readonly Dictionary<string, (ImageSource image, DateTime retry)> sourceIcons = new(StringComparer.OrdinalIgnoreCase);

    internal static Icon TrayIcon(TrayIconStyle style)
    {
        if (style == TrayIconStyle.Maccy) return null;
        var theme = Microsoft.Win32.Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "SystemUsesLightTheme", 1) is int value && value == 0 ? "dark" : "light";
        string asset = style switch {
            TrayIconStyle.Clipboard => $"clipboard.fill.{theme}_32",
            TrayIconStyle.Scissors => $"scissors_{theme}_32",
            TrayIconStyle.Paperclip => theme == "dark" ? "clip.fill.dark_32 1" : "clip.fill.light_32",
            _ => null
        };
        using var stream = typeof(Appearance).Assembly.GetManifestResourceStream($"Tray.{asset}.png");
        if (stream == null) return null;
        using var bitmap = new Bitmap(stream);
        var handle = bitmap.GetHicon();
        try { using var borrowed = Icon.FromHandle(handle); return (Icon)borrowed.Clone(); }
        finally { DestroyIcon(handle); }
    }

    internal static ImageSource SourceIcon(Entry entry)
    {
        string key = entry.SourcePath ?? entry.Source;
        if (string.IsNullOrEmpty(key)) return null;
        // Async bindings can request the same process concurrently. Cache misses briefly
        // too, since an older entry's source application may no longer be running.
        lock (sourceIcons)
        {
            if (sourceIcons.TryGetValue(key, out var cached) && (cached.image != null || cached.retry > DateTime.UtcNow))
                return cached.image;
            var image = LoadSourceIcon(entry);
            if (sourceIcons.Count >= 256) sourceIcons.Clear();
            sourceIcons[key] = (image, DateTime.UtcNow.AddMinutes(1));
            return image;
        }
    }

    private static ImageSource LoadSourceIcon(Entry entry)
    {
        string path = entry.SourcePath;
        try
        {
            if (path == null) // Earlier histories saved only the process name.
            {
                var processes = Process.GetProcessesByName(entry.Source);
                try { path = processes.FirstOrDefault()?.MainModule?.FileName; }
                finally { foreach (var process in processes) process.Dispose(); }
            }
            if (path == null || !Path.IsPathRooted(path) || path.StartsWith(@"\\") ||
                new DriveInfo(Path.GetPathRoot(path)).DriveType != DriveType.Fixed || !File.Exists(path)) return null;
            using var icon = Icon.ExtractAssociatedIcon(path);
            if (icon == null) return null;
            var image = Imaging.CreateBitmapSourceFromHIcon(icon.Handle, Int32Rect.Empty, BitmapSizeOptions.FromWidthAndHeight(16, 16));
            image.Freeze();
            return image;
        }
        catch (Exception ex) when (ex is IOException || ex is ArgumentException || ex is Win32Exception ||
            ex is InvalidOperationException || ex is UnauthorizedAccessException || ex is NotSupportedException) { return null; }
    }

    internal static SolidColorBrush HexSwatch(string title)
    {
        string hex = title.Trim();
        if (hex.StartsWith("#")) hex = hex.Substring(1);
        if ((hex.Length != 3 && hex.Length != 6) || !hex.All(Uri.IsHexDigit)) return null;
        if (hex.Length == 3) hex = string.Concat(hex.Select(c => new string(c, 2)));
        var brush = new SolidColorBrush((System.Windows.Media.Color)System.Windows.Media.ColorConverter.ConvertFromString("#" + hex));
        brush.Freeze();
        return brush;
    }
}
