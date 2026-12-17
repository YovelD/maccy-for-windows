using System;
using System.IO;
using System.Windows;
using System.Windows.Media.Imaging;

namespace Maccy.Windows;

// File-drop targets may open the path asynchronously after DoDragDrop returns.
internal sealed class TransferFiles
{
    private readonly string directory;
    private readonly string prefix = "Maccy-";
    internal TransferFiles(string directory) => this.directory = directory;

    internal string Create(byte[] bytes, string extension)
    {
        if (extension != ".txt" && extension != ".png") throw new ArgumentException(nameof(extension));
        Directory.CreateDirectory(directory);
        var path = Path.Combine(directory, prefix + Guid.NewGuid().ToString("N") + extension);
        using var file = new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.None);
        file.Write(bytes, 0, bytes.Length);
        return path;
    }

    internal DataObject ImageData(BitmapSource picture, out string path)
    {
        path = Create(SmartActions.Encode(picture, ".png"), ".png");
        var data = new DataObject();
        data.SetData(DataFormats.FileDrop, new[] { path });
        data.SetImage(picture);
        return data;
    }

    internal void Clean(bool all = false)
    {
        try
        {
            if (!Directory.Exists(directory)) return;
            var cutoff = DateTime.UtcNow.AddMinutes(-2);
            foreach (var file in Directory.EnumerateFiles(directory, prefix + "*"))
            {
                if (Path.GetExtension(file) is not (".png" or ".txt") ||
                    !Guid.TryParseExact(Path.GetFileNameWithoutExtension(file).Substring(prefix.Length), "N", out _)) continue;
                if (all || File.GetLastWriteTimeUtc(file) <= cutoff) Discard(file);
            }
        }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
    }

    internal static void Discard(string file)
    {
        try { File.Delete(file); }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
    }
}
