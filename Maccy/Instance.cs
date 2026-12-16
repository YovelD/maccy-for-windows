using System;
using System.IO;
using System.Security.Principal;
using System.Security.Cryptography;
using System.Runtime.InteropServices;
using System.Text;

namespace Maccy.Windows;

internal static class Instance
{
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern int GetCurrentPackageFamilyName(ref uint length, StringBuilder name);

    internal static readonly string PackageFamily = ReadPackageFamily();
    internal static bool IsPackaged => PackageFamily != null;

    private static string ReadPackageFamily()
    {
        uint length = 0;
        if (GetCurrentPackageFamilyName(ref length, null) != 122) return null; // ERROR_INSUFFICIENT_BUFFER
        var buffer = new StringBuilder((int)length);
        int error = GetCurrentPackageFamilyName(ref length, buffer);
        if (error != 0) throw new System.ComponentModel.Win32Exception(error);
        return buffer.ToString();
    }

    internal static string DirectoryPath => Path.GetFullPath(Environment.GetEnvironmentVariable("MACCY_HISTORY_DIRECTORY") is string path &&
        !string.IsNullOrWhiteSpace(path) ? path : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Maccy", "History"));
    internal static string Name
    {
        get
        {
            string name = "Maccy.Windows." + WindowsIdentity.GetCurrent().User.Value;
            if (IsPackaged) name += "." + PackageFamily;
            if (string.IsNullOrWhiteSpace(Environment.GetEnvironmentVariable("MACCY_HISTORY_DIRECTORY"))) return name;
            using var sha = SHA256.Create();
            return name + "." + BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(DirectoryPath.ToUpperInvariant())));
        }
    }
    internal static string Pipe => Name + "." + System.Diagnostics.Process.GetCurrentProcess().SessionId + ".Commands";
}
