using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;

namespace Maccy.Windows;

internal sealed class ClipboardBusyException : IOException { }
internal sealed class ClipboardChangedException : IOException { }

internal static class WindowsClipboard
{
    private const int MaxBytes = 32 * 1024 * 1024;
    private static readonly Dictionary<ClipFormat, uint> Formats = new()
    {
        [ClipFormat.Files] = 15, [ClipFormat.Png] = Register("PNG"), [ClipFormat.DibV5] = 17, [ClipFormat.Dib] = 8,
        [ClipFormat.Html] = Register("HTML Format"), [ClipFormat.Rtf] = Register("Rich Text Format"), [ClipFormat.Text] = 13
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

    private static string SourceApp()
    {
        GetWindowThreadProcessId(GetClipboardOwner(), out int pid);
        if (pid == 0) return "";
        try { using var process = Process.GetProcessById(pid); return process.ProcessName; }
        catch (Exception ex) when (ex is ArgumentException || ex is InvalidOperationException || ex is Win32Exception) { return ""; }
    }

    internal static bool IsIgnoredApp(string source, string ignoredApps) =>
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

    public static Clip Capture(IntPtr owner, string ignoredApps, out string source, out uint sequence)
        => Capture(owner, new Preferences { IgnoredApps = ignoredApps }, out source, out sequence);

    public static Clip Capture(IntPtr owner, Preferences options, out string source, out uint sequence)
    {
        if (!OpenClipboard(owner)) throw new ClipboardBusyException();
        try
        {
            source = SourceApp();
            if (Excluded() || IsIgnoredApp(source, options.IgnoredApps) == !options.Allowlist) return null;
            if (CaptureRules.FormatNames(options.IgnoredFormats).Any(name => IsClipboardFormatAvailable(
                uint.TryParse(name, out var number) ? number : Register(name)))) return null;
            var clip = new Clip();
            int remaining = MaxBytes;
            foreach (var pair in Formats)
            {
                if (!IsClipboardFormatAvailable(pair.Value)) continue;
                if (pair.Key switch { ClipFormat.Files => options.SkipFiles,
                    ClipFormat.Png or ClipFormat.Dib or ClipFormat.DibV5 => options.SkipImages,
                    _ => options.SkipText && string.IsNullOrWhiteSpace(options.Patterns) }) continue;
                // Windows synthesizes both DIB versions. Keep one bitmap plus the original PNG, if advertised.
                if (pair.Key == ClipFormat.Dib && clip.Parts.ContainsKey(ClipFormat.DibV5)) continue;
                var handle = GetClipboardData(pair.Value);
                ulong size = GlobalSize(handle).ToUInt64();
                if (size == 0) continue;
                if (size > (ulong)remaining) return null;
                IntPtr pointer = GlobalLock(handle);
                if (pointer == IntPtr.Zero) continue;
                byte[] bytes = new byte[(int)size];
                try { Marshal.Copy(pointer, bytes, 0, bytes.Length); }
                finally { GlobalUnlock(handle); }
                remaining -= bytes.Length;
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
            if (clip.Parts.Count == 0) return null;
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
