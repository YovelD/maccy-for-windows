using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading.Tasks;

namespace Maccy.Windows;

internal sealed class ClipboardBusyException : IOException { }
internal sealed class ClipboardChangedException : IOException { }

// Keep native writes and keyboard input behind the same boundary so the picker can
// exercise its focus and selection logic without touching the interactive desktop.
internal class ClipboardOutput
{
    internal virtual IntPtr ForegroundWindow() => Desktop.GetForegroundWindow();
    internal IntPtr ForegroundDestination() => Desktop.Destination(ForegroundWindow());
    internal virtual bool IsCurrent(uint sequence) => WindowsClipboard.IsCurrent(sequence);
    internal virtual bool SendPaste(bool controlHeld) => Desktop.SendPaste(controlHeld);

    internal virtual uint Restore(IntPtr owner, Clip clip, bool plain, uint? expectedSequence = null) =>
        WindowsClipboard.Restore(owner, clip, plain, expectedSequence);

    internal async Task<bool> Paste(IntPtr target, uint sequence, bool allowHeldControl = false, IntPtr previousFocus = default)
    {
        if (target == IntPtr.Zero) return false;
        // Let the destination reclaim its caret after a keyboard selection. A passive
        // click on pinned history leaves the destination active throughout.
        await Task.Delay(previousFocus == IntPtr.Zero ? 20 : 120);
        for (int attempt = 0; attempt < 25 && ForegroundWindow() == IntPtr.Zero; attempt++)
            await Task.Delay(20);
        // Never send Ctrl+V to a different window or while the user's modifiers are down.
        int[] modifiers = { 0x10, 0x11, 0x12, 0x5B, 0x5C };
        for (int attempt = 0; attempt < 60; attempt++)
        {
            if (ForegroundWindow() != target || !IsCurrent(sequence)) return false;
            bool focusReady = previousFocus == IntPtr.Zero || !Desktop.IsWindow(previousFocus) ||
                Desktop.FocusedControl(target) == previousFocus;
            if (focusReady && !modifiers.Any(key => !(allowHeldControl && key == 0x11) && Desktop.Held(key)))
                return SendPaste(allowHeldControl && Desktop.Held(0x11));
            await Task.Delay(20);
        }
        return false;
    }
}

internal static class WindowsClipboard
{
    // Bound peak memory during encryption. Oversize representations do not discard smaller alternatives.
    private const int CaptureBudget = 128 * 1024 * 1024;
    private static readonly Dictionary<ClipFormat, uint> Formats = new()
    {
        [ClipFormat.Files] = 15, [ClipFormat.Png] = Register("PNG"), [ClipFormat.Jpeg] = Register("JFIF"),
        [ClipFormat.Gif] = Register("GIF"), [ClipFormat.Tiff] = 6,
        [ClipFormat.Html] = Register("HTML Format"), [ClipFormat.Rtf] = Register("Rich Text Format"), [ClipFormat.Text] = 13,
        [ClipFormat.DibV5] = 17, [ClipFormat.Dib] = 8
    };
    private static readonly uint Exclude = Register("ExcludeClipboardContentFromMonitorProcessing");
    private static readonly uint Ignore = Register("Clipboard Viewer Ignore");
    private static readonly uint HistoryAllowed = Register("CanIncludeInClipboardHistory");
    private static readonly uint CloudAllowed = Register("CanUploadToCloudClipboard");
    private static readonly uint OwnWrite = Register("Maccy.Windows.Restored");
    private static uint lastPublished;
    private static IntPtr publisher;

    internal static bool IsCurrent(uint sequence)
    {
        if (GetClipboardSequenceNumber() == sequence) return true;
        // Consumers can request a synthesized format, advancing the sequence without
        // replacing the item. Accept that only while this very write still owns the clipboard.
        return publisher != IntPtr.Zero && sequence == lastPublished && GetClipboardOwner() == publisher &&
            IsClipboardFormatAvailable(OwnWrite);
    }

    [DllImport("user32", CharSet = CharSet.Unicode, SetLastError = true, EntryPoint = "RegisterClipboardFormatW")]
    private static extern uint RegisterClipboardFormat(string name);
    [DllImport("user32")] private static extern bool OpenClipboard(IntPtr owner);
    [DllImport("user32")] private static extern bool CloseClipboard();
    [DllImport("user32", SetLastError = true)] private static extern bool EmptyClipboard();
    [DllImport("user32")] private static extern uint EnumClipboardFormats(uint previous);
    [DllImport("user32", CharSet = CharSet.Unicode)] private static extern int GetClipboardFormatName(uint format, System.Text.StringBuilder name, int capacity);
    [DllImport("user32")] private static extern bool IsClipboardFormatAvailable(uint format);
    [DllImport("user32")] private static extern IntPtr GetClipboardData(uint format);
    [DllImport("user32", SetLastError = true)] private static extern IntPtr SetClipboardData(uint format, IntPtr handle);
    [DllImport("user32")] internal static extern uint GetClipboardSequenceNumber();
    [DllImport("user32")] private static extern IntPtr GetClipboardOwner();
    [DllImport("user32")] private static extern uint GetWindowThreadProcessId(IntPtr handle, out int process);
    [DllImport("kernel32")] private static extern UIntPtr GlobalSize(IntPtr memory);
    [DllImport("kernel32", SetLastError = true)] private static extern IntPtr GlobalLock(IntPtr memory);
    [DllImport("kernel32")] private static extern bool GlobalUnlock(IntPtr memory);
    [DllImport("kernel32", SetLastError = true)] private static extern IntPtr GlobalAlloc(uint flags, UIntPtr size);
    [DllImport("kernel32")] private static extern IntPtr GlobalFree(IntPtr memory);

    private static uint Register(string name)
    {
        uint id = RegisterClipboardFormat(name);
        if (id == 0) throw new Win32Exception();
        return id;
    }

    internal static string WindowApp(IntPtr window, out string path)
    {
        path = null;
        if (window == IntPtr.Zero) return "";
        GetWindowThreadProcessId(window, out int pid);
        if (pid == 0) return "";
        try {
            using var process = Process.GetProcessById(pid);
            var name = process.ProcessName;
            try { path = process.MainModule?.FileName; }
            catch (Exception ex) when (ex is Win32Exception || ex is InvalidOperationException) { }
            return name;
        }
        catch (Exception ex) when (ex is ArgumentException || ex is InvalidOperationException || ex is Win32Exception) { return ""; }
    }

    internal static bool MatchesApp(string source, string ignoredApps) =>
        (ignoredApps ?? "").Split(new[] { ',', ';', '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries)
            .Select(name => name.Trim()).Any(name => !string.IsNullOrEmpty(source) && (name.Equals(source, StringComparison.OrdinalIgnoreCase)
                || name.Equals(source + ".exe", StringComparison.OrdinalIgnoreCase)));

    // Called while the clipboard is locked. The history opt-out applies to the whole item.
    private static bool Excluded()
    {
        if (IsClipboardFormatAvailable(OwnWrite) || IsClipboardFormatAvailable(Exclude) || IsClipboardFormatAvailable(Ignore)) return true;
        return OptedOut(HistoryAllowed);
    }

    private static bool OptedOut(uint format)
    {
        if (!IsClipboardFormatAvailable(format)) return false;
        IntPtr handle = GetClipboardData(format);
        if (handle == IntPtr.Zero || GlobalSize(handle).ToUInt64() < 4) return true;
        IntPtr address = GlobalLock(handle);
        if (address == IntPtr.Zero) return true;
        try { return Marshal.ReadInt32(address) != 1; }
        finally { GlobalUnlock(handle); }
    }

    private static byte[] ReadBytes(uint format, ref int remaining, out bool oversized)
    {
        var handle = GetClipboardData(format);
        ulong size = GlobalSize(handle).ToUInt64();
        oversized = size > (ulong)remaining;
        if (oversized || size == 0) return null;
        var pointer = GlobalLock(handle);
        if (pointer == IntPtr.Zero) return null;
        try
        {
            var bytes = new byte[(int)size];
            Marshal.Copy(pointer, bytes, 0, bytes.Length);
            remaining -= bytes.Length;
            return bytes;
        }
        finally { GlobalUnlock(handle); }
    }

    // Only copy self-contained data. OLE descriptors, delayed-render handles and shell
    // object IDs have lifetimes tied to their owner and cannot safely be replayed as bytes.
    private static bool IsPortableFormat(string name) =>
        name.StartsWith("text/", StringComparison.OrdinalIgnoreCase) ||
        name.StartsWith("image/", StringComparison.OrdinalIgnoreCase) ||
        name.StartsWith("application/", StringComparison.OrdinalIgnoreCase) ||
        name is "Csv" or "Biff8" or "Biff12" or "XML Spreadsheet" or "Rich Text Format Without Objects";

    private static void CaptureNativeParts(Clip clip, ref int remaining)
    {
        var name = new System.Text.StringBuilder(256);
        for (uint id = EnumClipboardFormats(0); id != 0; id = EnumClipboardFormats(id))
        {
            if (id < 0xC000 || Formats.ContainsValue(id) || GetClipboardFormatName(id, name, name.Capacity) == 0) continue;
            var key = name.ToString();
            if (!IsPortableFormat(key)) continue;
            var bytes = ReadBytes(id, ref remaining, out _);
            if (bytes != null) (clip.NativeParts ??= new Dictionary<string, byte[]>()).Add(key, bytes);
        }
    }

    public static Clip Capture(IntPtr owner, string ignoredApps, out string source, out uint sequence)
        => Capture(owner, new Preferences { IgnoredApps = ignoredApps }, out source, out sequence);

    public static Clip Capture(IntPtr owner, Preferences options, out string source, out uint sequence)
        => Capture(owner, options, out source, out sequence, out _);

    public static Clip Capture(IntPtr owner, Preferences options, out string source, out uint sequence, out string sourcePath)
    {
        if (!OpenClipboard(owner)) throw new ClipboardBusyException();
        try
        {
            source = WindowApp(GetClipboardOwner(), out sourcePath);
            if (Excluded() || MatchesApp(source, options.IgnoredApps) == !options.Allowlist) return null;
            if (CaptureRules.FormatNames(options.IgnoredFormats).Any(name => IsClipboardFormatAvailable(
                uint.TryParse(name, out var number) ? number : Register(name)))) return null;
            var clip = new Clip();
            int remaining = CaptureBudget;
            foreach (var pair in Formats)
            {
                if (!IsClipboardFormatAvailable(pair.Value)) continue;
                if (pair.Key switch { ClipFormat.Files => options.SkipFiles,
                    _ when Clip.ImageFormats.Contains(pair.Key) => options.SkipImages,
                    _ => options.SkipText && string.IsNullOrWhiteSpace(options.Patterns) }) continue;
                // Windows synthesizes both DIB versions. Keep one bitmap plus the original PNG, if advertised.
                if (pair.Key == ClipFormat.Dib && clip.Parts.ContainsKey(ClipFormat.DibV5)) continue;
                var bytes = ReadBytes(pair.Value, ref remaining, out bool oversized);
                if (bytes == null)
                {
                    if (oversized && !string.IsNullOrWhiteSpace(options.Patterns) &&
                        pair.Key is ClipFormat.Text or ClipFormat.Html or ClipFormat.Rtf) return null;
                    continue;
                }
                if (pair.Key == ClipFormat.Text)
                {
                    int end = 0;
                    while (end + 1 < bytes.Length && (bytes[end] != 0 || bytes[end + 1] != 0)) end += 2;
                    if (end == 0) continue;
                    Array.Resize(ref bytes, end + 2);
                    bytes[end] = bytes[end + 1] = 0;
                }
                clip.Parts.Add(pair.Key, bytes);
            }
            if (CaptureRules.ExcludesText(clip, options.Patterns)) return null;
            if (options.SkipText)
            {
                clip.Parts.Remove(ClipFormat.Text);
                clip.Parts.Remove(ClipFormat.Html);
                clip.Parts.Remove(ClipFormat.Rtf);
            }
            if (clip.Parts.Count == 0 || (clip.Parts.Count == 1 && clip.PlainText is string plain && string.IsNullOrWhiteSpace(plain))) return null;
            if (!options.SkipText && !options.SkipImages && !options.SkipFiles) CaptureNativeParts(clip, ref remaining);
            if (OptedOut(CloudAllowed)) clip.Parts.Add(ClipFormat.LocalOnly, new byte[4]);
            return clip;
        }
        finally
        {
            sequence = GetClipboardSequenceNumber();
            CloseClipboard();
        }
    }

    internal static void Clear(IntPtr owner)
    {
        if (!OpenClipboard(owner)) throw new ClipboardBusyException();
        try { if (!EmptyClipboard()) throw new Win32Exception(); }
        finally { CloseClipboard(); }
    }

    private static IntPtr Allocate(byte[] bytes)
    {
        var handle = GlobalAlloc(0x42, (UIntPtr)bytes.Length);
        if (handle == IntPtr.Zero) throw new Win32Exception();
        var pointer = GlobalLock(handle);
        if (pointer == IntPtr.Zero) { var error = new Win32Exception(); GlobalFree(handle); throw error; }
        try { Marshal.Copy(bytes, 0, pointer, bytes.Length); }
        finally { GlobalUnlock(handle); }
        return handle;
    }

    public static uint Restore(IntPtr owner, Clip clip, bool plain, uint? expectedSequence = null)
    {
        if (!OpenClipboard(owner)) throw new ClipboardBusyException();
        var buffers = new Dictionary<uint, IntPtr>();
        try
        {
            if (expectedSequence.HasValue && !IsCurrent(expectedSequence.Value))
                throw new ClipboardChangedException();
            if ((!plain || !clip.Parts.ContainsKey(ClipFormat.Text)) && clip.NativeParts != null)
                foreach (var pair in clip.NativeParts)
                    if (IsPortableFormat(pair.Key)) buffers.Add(Register(pair.Key), Allocate(pair.Value));
            foreach (var pair in clip.RestoreParts(plain))
                buffers.Add(pair.Key == ClipFormat.LocalOnly ? CloudAllowed : Formats[pair.Key], Allocate(pair.Value));
            buffers.Add(OwnWrite, Allocate(new byte[] { 1 }));
            if (!EmptyClipboard()) throw new Win32Exception();
            foreach (uint format in buffers.Keys.ToArray())
            {
                if (SetClipboardData(format, buffers[format]) == IntPtr.Zero) throw new Win32Exception();
                buffers.Remove(format); // The clipboard now owns this handle.
            }
        }
        finally
        {
            foreach (var handle in buffers.Values) GlobalFree(handle);
            CloseClipboard();
        }
        // Closing publishes synthesized formats and increments the sequence again. Read the
        // published generation, then verify that another owner did not replace our write.
        uint published = GetClipboardSequenceNumber();
        if (GetClipboardOwner() != owner || !IsClipboardFormatAvailable(OwnWrite)) throw new ClipboardChangedException();
        publisher = owner;
        lastPublished = published;
        return published;
    }
}
