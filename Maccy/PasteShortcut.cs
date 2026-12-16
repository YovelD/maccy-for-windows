using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.Windows.Threading;

namespace Maccy.Windows;

// The staged item is already on the clipboard, so the destination normally receives the
// original Ctrl+V. Defer a fast second press only while the previous item is advancing.
internal sealed class PasteShortcut : IDisposable
{
    internal static readonly UIntPtr ReplayTag = new(0x4D435956u);
    private delegate IntPtr Hook(int code, IntPtr message, IntPtr data);
    [DllImport("user32", SetLastError = true)] private static extern IntPtr SetWindowsHookEx(int type, Hook hook, IntPtr module, uint thread);
    [DllImport("user32")] private static extern IntPtr CallNextHookEx(IntPtr handle, int code, IntPtr message, IntPtr data);
    [DllImport("user32")] private static extern bool UnhookWindowsHookEx(IntPtr handle);
    [DllImport("kernel32", CharSet = CharSet.Unicode)] private static extern IntPtr GetModuleHandle(string name);
    [StructLayout(LayoutKind.Sequential)] private struct KeyEvent { public uint Key, Scan, Flags, Time; public UIntPtr Extra; }
    private readonly Hook callback;
    private readonly Dispatcher dispatcher;
    private readonly Func<IntPtr, bool, Task> pasted;
    private readonly Func<bool> advancing;
    private IntPtr handle;
    private bool down, deferred;
    private int outstanding;
    private IntPtr destination;

    internal PasteShortcut(Dispatcher dispatcher, Func<bool> advancing, Func<IntPtr, bool, Task> pasted)
    {
        this.dispatcher = dispatcher;
        this.advancing = advancing;
        this.pasted = pasted;
        callback = OnKey;
        handle = SetWindowsHookEx(13, callback, GetModuleHandle(null), 0);
        if (handle == IntPtr.Zero) throw new Win32Exception();
    }

    private IntPtr OnKey(int code, IntPtr message, IntPtr data)
    {
        if (code >= 0 && Marshal.ReadInt32(data) == 0x56)
        {
            var key = Marshal.PtrToStructure<KeyEvent>(data);
            if (key.Extra != ReplayTag)
            {
                bool released = (key.Flags & 0x80) != 0;
                if (down)
                {
                    if (!released) return (IntPtr)1; // One paste per press, including when V is held down.
                    down = false;
                    var target = destination;
                    bool replay = deferred;
                    outstanding++;
                    dispatcher.BeginInvoke(new Action(async () =>
                    {
                        try { if (handle != IntPtr.Zero) await pasted(target, replay); }
                        finally { outstanding--; }
                    }));
                    if (replay) return (IntPtr)1;
                }
                else if (!released && Desktop.Held(0x11) && !Desktop.Held(0x10) && !Desktop.Held(0x12)
                    && !Desktop.Held(0x5B) && !Desktop.Held(0x5C))
                {
                    down = true;
                    destination = Desktop.ForegroundDestination();
                    deferred = outstanding > 0 || advancing();
                    if (deferred) return (IntPtr)1;
                }
            }
        }
        return CallNextHookEx(IntPtr.Zero, code, message, data);
    }
    public void Dispose()
    {
        if (handle != IntPtr.Zero) UnhookWindowsHookEx(handle);
        handle = IntPtr.Zero;
    }
}
