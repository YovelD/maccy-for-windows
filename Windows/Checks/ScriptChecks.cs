using System;
using System.Diagnostics;
using System.IO;
using System.IO.Pipes;
using System.Linq;
using System.Runtime.InteropServices;
using System.Security.Principal;
using System.Text;
using System.Threading.Tasks;
using Maccy.Windows;
using Microsoft.Win32.SafeHandles;

internal static class ScriptChecks
{
    [DllImport("kernel32", SetLastError = true)]
    private static extern bool GetNamedPipeServerProcessId(SafePipeHandle pipe, out int id);

    internal static string RunClient(string directory, string command, bool success = true)
    {
        var path = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "Maccy.Cli.exe");
        var info = new ProcessStartInfo(path, command) { UseShellExecute = false, CreateNoWindow = true,
            RedirectStandardOutput = true, RedirectStandardError = true, StandardOutputEncoding = Encoding.UTF8 };
        info.EnvironmentVariables["MACCY_HISTORY_DIRECTORY"] = directory;
        using var process = Process.Start(info);
        var output = process.StandardOutput.ReadToEndAsync();
        var error = process.StandardError.ReadToEndAsync();
        if (!process.WaitForExit(12000)) { process.Kill(); throw new TimeoutException(command); }
        if (!Task.WaitAll(new Task[] { output, error }, 4000)) throw new TimeoutException("Client streams did not close: " + command);
        if ((process.ExitCode == 0) != success) throw new InvalidOperationException(command + ": " + error.Result);
        return output.Result;
    }

    internal static void ColdStart(string directory)
    {
        var history = new History(directory);
        var options = history.Options.Copy();
        options.Paused = true;
        options.Hotkey = 'Z';
        history.Configure(options);
        var clip = new Clip();
        clip.Parts[ClipFormat.Text] = Encoding.Unicode.GetBytes("Épingle de test\0");
        history.Add(clip, "fixture");
        history.TogglePin(history.Items.Single());
        var previous = Environment.GetEnvironmentVariable("MACCY_HISTORY_DIRECTORY");
        Environment.SetEnvironmentVariable("MACCY_HISTORY_DIRECTORY", directory);
        try
        {
            using var shell = Process.Start(new ProcessStartInfo("powershell.exe",
                "-NoProfile -NonInteractive -Command \"$item = .\\Maccy.Cli.exe get 1 | ConvertFrom-Json; if ($item.id -ne '" +
                history.Items.Single().Id + "') { exit 1 }\"")
            {
                UseShellExecute = false, CreateNoWindow = true, WorkingDirectory = AppDomain.CurrentDomain.BaseDirectory
            });
            if (!shell.WaitForExit(15000)) { shell.Kill(); throw new TimeoutException("PowerShell cold-start pipeline"); }
            if (shell.ExitCode != 0) throw new InvalidOperationException("PowerShell did not receive the expected item");
            var json = RunClient(directory, "get 1");
            if (!json.Contains("Épingle de test")) throw new InvalidOperationException("Cold get returned the wrong content");
            if (!RunClient(directory, "capture").Contains("\"paused\":true") ||
                !RunClient(directory, "capture resume").Contains("\"paused\":false") ||
                !RunClient(directory, "capture skip-next").Contains("\"skipNext\":true") ||
                !RunClient(directory, "capture pause").Contains("\"skipNext\":false") ||
                !History.ReadIndex(directory).Options.Paused) throw new InvalidOperationException("Scripted capture controls failed");
            Console.WriteLine("OK  CLI queries, resumes, skips the next copy, and persists the pause state");
            RunClient(directory, "clear --all");
            RunClient(directory, "get 1", false);
            if (History.ReadIndex(directory).Items.Count != 0) throw new InvalidOperationException("Pinned item survived --all");
            Console.WriteLine("OK  PowerShell cold-start pipeline, UTF-8 get, clear --all and empty-history failure");
        }
        finally
        {
            try
            {
                using var pipe = new NamedPipeClientStream(".", Instance.Pipe, PipeDirection.InOut, PipeOptions.None, TokenImpersonationLevel.Identification);
                pipe.Connect(2000);
                if (!GetNamedPipeServerProcessId(pipe.SafePipeHandle, out int id)) throw new System.ComponentModel.Win32Exception();
                using var fixture = Process.GetProcessById(id);
                if (!string.Equals(fixture.MainModule.FileName, typeof(History).Assembly.Location, StringComparison.OrdinalIgnoreCase))
                    throw new InvalidOperationException("Unexpected test server executable.");
                fixture.Kill();
                fixture.WaitForExit(5000);
            }
            finally { Environment.SetEnvironmentVariable("MACCY_HISTORY_DIRECTORY", previous); }
        }
    }
}
