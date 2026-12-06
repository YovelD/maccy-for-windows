using System;
using System.IO;
using System.Security.Principal;
using System.Security.Cryptography;
using System.Text;

namespace Maccy.Windows;

internal static class Instance
{
    internal static string DirectoryPath => Path.GetFullPath(Environment.GetEnvironmentVariable("MACCY_HISTORY_DIRECTORY") is string path &&
        !string.IsNullOrWhiteSpace(path) ? path : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Maccy", "History"));
    internal static string Name
    {
        get
        {
            string name = "Maccy.Windows." + WindowsIdentity.GetCurrent().User.Value;
            if (string.IsNullOrWhiteSpace(Environment.GetEnvironmentVariable("MACCY_HISTORY_DIRECTORY"))) return name;
            using var sha = SHA256.Create();
            return name + "." + BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(DirectoryPath.ToUpperInvariant())));
        }
    }
    internal static string Pipe => Name + "." + System.Diagnostics.Process.GetCurrentProcess().SessionId + ".Commands";
}
