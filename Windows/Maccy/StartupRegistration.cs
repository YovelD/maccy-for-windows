using Microsoft.Win32;

namespace Maccy.Windows;

internal sealed class StartupRegistration
{
    private readonly string keyPath;
    private const string Name = "Maccy for Windows";
    internal StartupRegistration(string keyPath = @"Software\Microsoft\Windows\CurrentVersion\Run") => this.keyPath = keyPath;
    internal bool Enabled
    {
        get { using var key = Registry.CurrentUser.OpenSubKey(keyPath); return key?.GetValue(Name) is string; }
        set
        {
            using var key = Registry.CurrentUser.CreateSubKey(keyPath);
            if (value) key.SetValue(Name, "\"" + typeof(StartupRegistration).Assembly.Location + "\"", RegistryValueKind.String);
            else key.DeleteValue(Name, false);
        }
    }
}
