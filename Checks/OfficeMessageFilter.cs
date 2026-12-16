using System;
using System.Runtime.InteropServices;

// Office briefly rejects automation calls while handling a paste or changing focus.
[ComImport, Guid("00000016-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
internal interface IOleMessageFilter
{
    [PreserveSig] int HandleInComingCall(int type, IntPtr caller, int ticks, IntPtr info);
    [PreserveSig] int RetryRejectedCall(IntPtr callee, int ticks, int rejection);
    [PreserveSig] int MessagePending(IntPtr callee, int ticks, int pending);
}

internal sealed class OfficeMessageFilter : IOleMessageFilter, IDisposable
{
    [DllImport("ole32")] private static extern int CoRegisterMessageFilter(IOleMessageFilter filter, out IOleMessageFilter previous);
    private readonly IOleMessageFilter previous;
    internal OfficeMessageFilter() => Marshal.ThrowExceptionForHR(CoRegisterMessageFilter(this, out previous));
    public int HandleInComingCall(int type, IntPtr caller, int ticks, IntPtr info) => 0;
    public int RetryRejectedCall(IntPtr callee, int ticks, int rejection) => ticks < 8000 ? 120 : -1;
    public int MessagePending(IntPtr callee, int ticks, int pending) => 2;
    public void Dispose() => CoRegisterMessageFilter(previous, out _);
}
