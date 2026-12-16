using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;
using System.Threading;
using System.Windows.Forms;

// Keep native formats in memory while the explicitly requested interactive test uses the clipboard.
internal sealed class ClipboardBackup : NativeWindow, IDisposable
{
    [DllImport("user32")] private static extern bool OpenClipboard(IntPtr owner);
    [DllImport("user32")] private static extern bool CloseClipboard();
    [DllImport("user32", SetLastError = true)] private static extern bool EmptyClipboard();
    [DllImport("user32")] private static extern uint EnumClipboardFormats(uint previous);
    [DllImport("user32")] private static extern IntPtr GetClipboardData(uint format);
    [DllImport("user32", SetLastError = true)] private static extern IntPtr SetClipboardData(uint format, IntPtr data);
    [DllImport("user32")] private static extern IntPtr GetClipboardOwner();
    [DllImport("user32")] internal static extern uint GetWindowThreadProcessId(IntPtr handle, out int pid);
    [DllImport("ole32")] private static extern IntPtr OleDuplicateData(IntPtr data, ushort format, uint flags);
    [DllImport("ole32")] private static extern void ReleaseStgMedium(ref STGMEDIUM medium);
    private readonly Dictionary<uint, IntPtr> copies = new();
    private readonly HashSet<int> owners = new();

    internal ClipboardBackup()
    {
        CreateHandle(new CreateParams());
        Open();
        try
        {
            uint format = 0;
            while ((format = EnumClipboardFormats(format)) != 0)
            {
                var data = GetClipboardData(format);
                var copy = data == IntPtr.Zero ? IntPtr.Zero : OleDuplicateData(data, checked((ushort)format), 0);
                if (copy == IntPtr.Zero) throw new InvalidOperationException("The current clipboard could not be backed up.");
                copies.Add(format, copy);
            }
        }
        catch { ReleaseCopies(); DestroyHandle(); throw; }
        finally { CloseClipboard(); }
    }

    private void Open()
    {
        for (int i = 0; i < 150; i++)
        {
            if (OpenClipboard(Handle)) return;
            // Another process may be waiting for this STA to render a clipboard format.
            Application.DoEvents();
            Thread.Sleep(20);
        }
        throw new InvalidOperationException("The desktop clipboard is busy.");
    }
    internal void Track(int pid) => owners.Add(pid);
    private void ReleaseCopies()
    {
        foreach (var pair in copies)
        {
            var type = pair.Key switch { 2 or 9 or 0x82 => TYMED.TYMED_GDI, 3 or 0x83 => TYMED.TYMED_MFPICT,
                14 or 0x8E => TYMED.TYMED_ENHMF, _ => TYMED.TYMED_HGLOBAL };
            var medium = new STGMEDIUM { tymed = type, unionmember = pair.Value };
            ReleaseStgMedium(ref medium);
        }
        copies.Clear();
    }
    public void Dispose() => Finish(null);
    internal void Finish(Action stop)
    {
        try
        {
            Open();
            try
            {
                GetWindowThreadProcessId(GetClipboardOwner(), out int pid);
                // Stop the disposable Maccy instance under the lock, before restoring anything
                // it could capture. No other owner can write between this check and the restore.
                var action = stop;
                stop = null;
                action?.Invoke();
                if (!owners.Contains(pid)) return; // A different app copied something during the test.
                if (!EmptyClipboard()) throw new Win32Exception();
                foreach (uint format in new List<uint>(copies.Keys))
                {
                    if (SetClipboardData(format, copies[format]) == IntPtr.Zero) throw new Win32Exception();
                    copies.Remove(format);
                }
                Console.WriteLine("OK  Original desktop clipboard restored");
            }
            finally { CloseClipboard(); }
        }
        finally { try { stop?.Invoke(); } finally { ReleaseCopies(); DestroyHandle(); } }
    }
}
