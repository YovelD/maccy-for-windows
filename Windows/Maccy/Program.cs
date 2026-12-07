using System;
using System.IO;
using System.Threading;
using System.Windows;

namespace Maccy.Windows;

internal static class Program
{
    [STAThread]
    private static void Main(string[] args)
    {
        string instance = @"Local\" + Instance.Name;
        string directory = Instance.DirectoryPath;
        if (Instance.IsPackaged && string.IsNullOrWhiteSpace(Environment.GetEnvironmentVariable("MACCY_HISTORY_DIRECTORY")))
            directory = Path.Combine(global::Windows.Storage.ApplicationData.Current.LocalFolder.Path, "History");
        using var opener = new EventWaitHandle(false, EventResetMode.AutoReset, instance + ".Open");
        using var mutex = new Mutex(true, instance, out bool first);
        if (!first) { if (Array.IndexOf(args, "--background") < 0) opener.Set(); return; }
        try
        {
            var application = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
            Directory.CreateDirectory(directory);
            using var storageLock = new FileStream(Path.Combine(directory, "session.lock"), FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.None);
            using var controller = new Controller(application, new History(directory));
            using var commands = new Commands(application.Dispatcher, controller);
            application.Exit += (_, _) => { if (controller.History.Options.ClearOnQuit) controller.ClearHistory(false); };
            var wait = ThreadPool.RegisterWaitForSingleObject(opener,
                (_, _) => application.Dispatcher.BeginInvoke(new Action(controller.Open)), null, Timeout.Infinite, false);
            try { application.Run(); }
            finally { wait.Unregister(null); }
        }
        catch (Exception ex) { MessageBox.Show(ex.Message, L.T("Maccy could not start"), MessageBoxButton.OK, MessageBoxImage.Error); }
        finally { mutex.ReleaseMutex(); }
    }
}
