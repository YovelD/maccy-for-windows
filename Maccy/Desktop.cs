using System;
using System.Runtime.InteropServices;
using System.Text;

namespace Maccy.Windows;

internal static class Desktop
{
    internal const int HotkeyMessage = 0x0312, ClipboardMessage = 0x031D, MouseActivate = 0x0021, Activate = 0x0006;
    [DllImport("user32", SetLastError = true)] internal static extern bool AddClipboardFormatListener(IntPtr window);
    [DllImport("user32")] internal static extern bool RemoveClipboardFormatListener(IntPtr window);
    [DllImport("user32")] internal static extern bool RegisterHotKey(IntPtr window, int id, uint modifiers, uint key);
    [DllImport("user32")] internal static extern bool UnregisterHotKey(IntPtr window, int id);
    [DllImport("user32")] internal static extern IntPtr GetForegroundWindow();
    [DllImport("user32", CharSet = CharSet.Unicode)] private static extern int GetClassName(IntPtr window, StringBuilder name, int capacity);
    [StructLayout(LayoutKind.Sequential)] internal struct Rect { internal int Left, Top, Right, Bottom; }
    [DllImport("user32")] internal static extern bool GetWindowRect(IntPtr window, out Rect rect);
    [DllImport("user32")] internal static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32")] private static extern uint GetWindowThreadProcessId(IntPtr window, IntPtr process);
    [DllImport("user32")] private static extern bool GetGUIThreadInfo(uint thread, ref GuiThreadInfo info);
    [StructLayout(LayoutKind.Sequential)] private struct GuiThreadInfo
    {
        public int Size, Flags;
        public IntPtr Active, Focus, Capture, MenuOwner, MoveSize, Caret;
        public int Left, Top, Right, Bottom;
    }
    [DllImport("user32")] internal static extern bool IsWindow(IntPtr window);
    [DllImport("user32")] internal static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);
    [DllImport("user32")] private static extern short GetAsyncKeyState(int key);
    [DllImport("user32", SetLastError = true)] private static extern uint SendInput(uint count, Input[] input, int size);

    [StructLayout(LayoutKind.Sequential)] private struct Input { public uint Type; public InputData Data; }
    [StructLayout(LayoutKind.Explicit)] private struct InputData
    {
        [FieldOffset(0)] public KeyboardInput Keyboard;
        [FieldOffset(0)] public MouseInput Mouse;
    }
    [StructLayout(LayoutKind.Sequential)] private struct KeyboardInput
    {
        public ushort Key, Scan;
        public uint Flags, Time;
        public UIntPtr Extra;
    }
    [StructLayout(LayoutKind.Sequential)] private struct MouseInput
    {
        public int X, Y;
        public uint Data, Flags, Time;
        public UIntPtr Extra;
    }
    private static Input Key(ushort key, bool up) => new() { Type = 1,
        Data = new InputData { Keyboard = new KeyboardInput { Key = key, Flags = up ? 2u : 0u, Extra = PasteShortcut.ReplayTag } } };

    internal static bool Held(int key) => GetAsyncKeyState(key) < 0;
    internal static IntPtr FocusedControl(IntPtr window)
    {
        if (window == IntPtr.Zero) return IntPtr.Zero;
        var info = new GuiThreadInfo { Size = Marshal.SizeOf(typeof(GuiThreadInfo)) };
        return GetGUIThreadInfo(GetWindowThreadProcessId(window, IntPtr.Zero), ref info) ? info.Focus : IntPtr.Zero;
    }

    internal static IntPtr ForegroundDestination() => Destination(GetForegroundWindow());

    internal static IntPtr Destination(IntPtr window)
    {
        if (window == IntPtr.Zero || !IsWindow(window)) return IntPtr.Zero;
        var name = new StringBuilder(128);
        GetClassName(window, name, name.Capacity);
        // A click in the notification area can make the taskbar the foreground window.
        return name.ToString() switch {
            "Shell_TrayWnd" or "Shell_SecondaryTrayWnd" or "NotifyIconOverflowWindow" or
                "TopLevelWindowForOverflowXamlIsland" => IntPtr.Zero,
            _ => window
        };
    }

    internal static bool SendPaste(bool controlHeld)
    {
        var keys = controlHeld ? new[] { Key(0x56, false), Key(0x56, true) }
            : new[] { Key(0x11, false), Key(0x56, false), Key(0x56, true), Key(0x11, true) };
        return SendInput((uint)keys.Length, keys, Marshal.SizeOf(typeof(Input))) == keys.Length;
    }
}
