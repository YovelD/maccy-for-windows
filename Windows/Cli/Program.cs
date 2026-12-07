using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.IO;
using System.IO.Pipes;
using System.Linq;
using System.Security.Principal;
using System.Text;
using System.Threading;
using Maccy.Windows;

internal static class Program
{
    [StructLayout(LayoutKind.Sequential)] private struct StartupInfo
    {
        public int Size;
        public IntPtr Reserved, Desktop, Title;
        public int X, Y, Width, Height, CharactersX, CharactersY, Fill, Flags;
        public short Show, ReservedSize;
        public IntPtr ReservedData, Input, Output, Error;
    }
    [StructLayout(LayoutKind.Sequential)] private struct ProcessInfo
    {
        public IntPtr Process, Thread;
        public int ProcessId, ThreadId;
    }
    [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CreateProcess(string application, StringBuilder command, IntPtr processSecurity,
        IntPtr threadSecurity, bool inheritHandles, int flags, IntPtr environment, string directory,
        ref StartupInfo startup, out ProcessInfo process);
    [DllImport("kernel32")] private static extern bool CloseHandle(IntPtr handle);

    private static void StartBackground(string path)
    {
        // The long-lived tray process must not inherit the caller's redirected pipeline handles.
        var startup = new StartupInfo { Size = Marshal.SizeOf(typeof(StartupInfo)) };
        var command = new StringBuilder("\"" + path + "\" --background");
        if (!CreateProcess(path, command, IntPtr.Zero, IntPtr.Zero, false, 0, IntPtr.Zero, null, ref startup, out var process))
            throw new Win32Exception();
        CloseHandle(process.Thread);
        CloseHandle(process.Process);
    }
    private static int Main(string[] args)
    {
        const string usage = "Maccy.Cli get [selected|NUMBER|ID] | select NUMBER|ID | delete NUMBER|ID | clear [--all] | capture [pause|resume|skip-next]";
        if (args.Length == 0 || args.SequenceEqual(new[] { "--help" })) { Console.WriteLine(usage); return 0; }
        if (args.Length > 2 || args.Any(arg => arg.Length > 40 || arg.Any(char.IsWhiteSpace)) ||
            !(args[0] switch { "get" => true, "select" or "delete" => args.Length == 2,
                "clear" => args.Length == 1 || args[1] == "--all",
                "capture" => args.Length == 1 || args[1] is "pause" or "resume" or "skip-next", _ => false }))
        { Console.Error.WriteLine(usage); return 2; }
        try
        {
            if (!Mutex.TryOpenExisting(@"Local\" + Instance.Name, out var mutex))
            {
                var app = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "Maccy.exe");
                StartBackground(app);
            }
            mutex?.Dispose();
            using var pipe = new NamedPipeClientStream(".", Instance.Pipe, PipeDirection.InOut, PipeOptions.None, TokenImpersonationLevel.Identification);
            pipe.Connect(8000);
            byte[] request = Encoding.UTF8.GetBytes(string.Join(" ", args) + "\n");
            pipe.Write(request, 0, request.Length);
            using var input = new StreamReader(pipe, Encoding.UTF8);
            var status = input.ReadLine();
            if (status != "OK") { Console.Error.WriteLine(input.ReadToEnd()); return 1; }
            Console.OutputEncoding = new UTF8Encoding(false);
            Console.WriteLine(input.ReadToEnd());
            return 0;
        }
        catch (Exception ex) { Console.Error.WriteLine(ex.Message); return 1; }
    }
}
