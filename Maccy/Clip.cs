using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.Serialization;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Windows.Media.Imaging;

namespace Maccy.Windows;

internal enum ClipFormat { Text, Html, Rtf, Files, Png, Dib, DibV5, LocalOnly, Jpeg, Tiff, Gif }

// Older portable builds use the same encrypted profile. Their enum reader cannot
// skip a new key inside Parts/Formats, but it can skip an optional data member.
internal static class StoredFormats
{
    internal static Dictionary<ClipFormat, T> Split<T>(Dictionary<ClipFormat, T> parts, bool extended)
    {
        bool IsNew(ClipFormat key) => key is ClipFormat.Jpeg or ClipFormat.Tiff or ClipFormat.Gif;
        if (parts == null || !parts.Keys.Any(IsNew)) return extended ? null : parts;
        return parts.Where(pair => IsNew(pair.Key) == extended).ToDictionary(pair => pair.Key, pair => pair.Value);
    }

    internal static Dictionary<ClipFormat, T> Merge<T>(Dictionary<ClipFormat, T> existing, Dictionary<ClipFormat, T> incoming)
    {
        if (existing == null) return incoming;
        if (incoming != null) foreach (var pair in incoming) existing[pair.Key] = pair.Value;
        return existing;
    }
}

[DataContract]
internal sealed class Clip
{
    public Dictionary<ClipFormat, byte[]> Parts { get; private set; } = new();
    [DataMember(Name = "Parts")] private Dictionary<ClipFormat, byte[]> LegacyParts
    {
        get => StoredFormats.Split(Parts, false);
        set => Parts = StoredFormats.Merge(Parts, value);
    }
    [DataMember(EmitDefaultValue = false)] private Dictionary<ClipFormat, byte[]> ExtendedParts
    {
        get => StoredFormats.Split(Parts, true);
        set => Parts = StoredFormats.Merge(Parts, value);
    }

    [DataMember(EmitDefaultValue = false)] public Dictionary<string, byte[]> NativeParts { get; set; }
    internal static Clip FromText(string text)
    {
        var clip = new Clip();
        clip.Parts[ClipFormat.Text] = Encoding.Unicode.GetBytes(text + "\0");
        return clip;
    }

    public string PlainText => Parts.TryGetValue(ClipFormat.Text, out var text)
        ? Encoding.Unicode.GetString(text).TrimEnd('\0') : null;

    internal Clip InheritPrivacy(Clip source)
    {
        if (source.Parts.ContainsKey(ClipFormat.LocalOnly)) Parts[ClipFormat.LocalOnly] = new byte[4];
        return this;
    }

    internal static Clip FromFile(string path)
    {
        var clip = new Clip();
        using var buffer = new MemoryStream();
        using var writer = new BinaryWriter(buffer);
        writer.Write(20); // DROPFILES.pFiles
        writer.Write(new byte[12]);
        writer.Write(1); // fWide
        writer.Write(Encoding.Unicode.GetBytes(path + "\0\0"));
        clip.Parts[ClipFormat.Files] = buffer.ToArray();
        return clip;
    }

    internal static readonly ClipFormat[] ImageFormats = { ClipFormat.Png, ClipFormat.Jpeg, ClipFormat.Tiff, ClipFormat.Gif, ClipFormat.DibV5, ClipFormat.Dib };
    public bool HasImage => ImageFormats.Any(Parts.ContainsKey);

    public string Kind => Parts.ContainsKey(ClipFormat.Files) ? "Files" : HasImage ? "Image"
        : Parts.ContainsKey(ClipFormat.Rtf) || Parts.ContainsKey(ClipFormat.Html) ? "Rich text" : "Text";

    public IEnumerable<KeyValuePair<ClipFormat, byte[]>> RestoreParts(bool plain)
    {
        if (plain && Parts.TryGetValue(ClipFormat.Text, out var text))
        {
            if (Parts.TryGetValue(ClipFormat.Files, out var files)) yield return new(ClipFormat.Files, files);
            yield return new(ClipFormat.Text, text);
            if (Parts.ContainsKey(ClipFormat.LocalOnly)) yield return new(ClipFormat.LocalOnly, new byte[4]);
            yield break;
        }
        // Applications can take the first native format they recognize. Offer rich formats before text.
        foreach (var format in new[] { ClipFormat.Files, ClipFormat.Png, ClipFormat.Jpeg, ClipFormat.Gif, ClipFormat.Tiff, ClipFormat.DibV5, ClipFormat.Dib,
                                        ClipFormat.Html, ClipFormat.Rtf, ClipFormat.Text, ClipFormat.LocalOnly })
            if (Parts.TryGetValue(format, out var value)) yield return new(format, value);
    }

    public string PreviewText()
    {
        if (Parts.TryGetValue(ClipFormat.Files, out var files))
        {
            // DROPFILES is followed by double-null-terminated paths (UTF-16 or ANSI).
            if (files.Length < 20) return "Files";
            int offset = BitConverter.ToInt32(files, 0);
            if (offset < 20 || offset >= files.Length) return "Files";
            var encoding = BitConverter.ToInt32(files, 16) != 0 ? Encoding.Unicode : Encoding.Default;
            return encoding.GetString(files, offset, files.Length - offset).TrimEnd('\0').Replace("\0", "\n");
        }
        if (PlainText is string plain) return plain;
        if (Parts.TryGetValue(ClipFormat.Rtf, out var rtf))
        {
            try
            {
                using var box = new System.Windows.Forms.RichTextBox { DetectUrls = false };
                box.Rtf = Encoding.Default.GetString(rtf).TrimEnd('\0');
                if (box.Text.Length > 0) return box.Text;
            }
            catch (ArgumentException) { }
        }
        if (Parts.TryGetValue(ClipFormat.Html, out var html))
        {
            string value = Encoding.UTF8.GetString(html).TrimEnd('\0');
            const string begin = "<!--StartFragment-->", end = "<!--EndFragment-->";
            int start = value.IndexOf(begin, StringComparison.OrdinalIgnoreCase);
            int finish = value.IndexOf(end, StringComparison.OrdinalIgnoreCase);
            if (start >= 0 && finish >= start + begin.Length)
                value = value.Substring(start + begin.Length, finish - start - begin.Length);
            else if ((start = value.IndexOf('<')) > 0) value = value.Substring(start);
            var result = new StringBuilder();
            for (int i = 0; i < value.Length; i++)
            {
                if (value[i] != '<') { result.Append(value[i]); continue; }
                int close = value.IndexOf('>', i + 1);
                if (close < 0) { result.Append(value, i, value.Length - i); break; }
                int length = close - i - 1;
                if (length <= 6)
                {
                    string tag = value.Substring(i + 1, length).Trim().TrimEnd('/').TrimEnd().ToLowerInvariant();
                    if (tag == "br" || tag == "/p" || tag == "/div") result.AppendLine();
                }
                i = close;
            }
            return System.Net.WebUtility.HtmlDecode(result.ToString());
        }
        return Kind;
    }

    public string Title(bool specialSymbols = true)
    {
        string title = PreviewText();
        if (title.Length > 1000) title = title.Substring(0, char.IsHighSurrogate(title[999]) ? 999 : 1000);
        title = title.Replace("\uFFFC", "");
        if (!specialSymbols) return title.Trim();
        title = title.Replace("\r\n", "⏎").Replace("\n", "⏎").Replace("\r", "⏎").Replace("\t", "⇥");
        return Regex.Replace(title, @"^ +| +$", match => new string('·', match.Length));
    }

    public Dictionary<ClipFormat, string> Fingerprints()
    {
        using var sha = SHA256.Create();
        return Parts.ToDictionary(pair => pair.Key, pair => Convert.ToBase64String(sha.ComputeHash(pair.Value)));
    }

    // WIC accepts a BMP file header. Clipboard DIBs start directly at the info header.
    private static byte[] AsBitmapFile(byte[] dib)
    {
        if (dib.Length < 40) return null;
        int header = BitConverter.ToInt32(dib, 0);
        if (header < 40 || header > dib.Length) return null;
        int bits = BitConverter.ToUInt16(dib, 14);
        uint compression = BitConverter.ToUInt32(dib, 16);
        uint colors = BitConverter.ToUInt32(dib, 32);
        if (colors == 0 && bits <= 8) colors = 1u << bits;
        long offset = 14L + header + colors * 4L;
        if (header == 40 && compression == 3) offset += 12;
        if (header == 40 && compression == 6) offset += 16;
        if (offset >= dib.Length + 14L) return null;
        using var stream = new MemoryStream(14 + dib.Length);
        using var writer = new BinaryWriter(stream);
        writer.Write((ushort)0x4D42);
        writer.Write(14 + dib.Length);
        writer.Write(0);
        writer.Write((int)offset);
        writer.Write(dib);
        return stream.ToArray();
    }

    public BitmapSource ImagePreview(int maxSide) => ImagePreview(maxSide, out _, out _, out _);

    public BitmapSource ImagePreview(int maxSide, out int width, out int height, out int byteCount)
    {
        width = height = byteCount = 0;
        foreach (var format in ImageFormats)
        {
            if (!Parts.TryGetValue(format, out var data)) continue;
            var bytes = format == ClipFormat.Dib || format == ClipFormat.DibV5 ? AsBitmapFile(data) : data;
            if (bytes == null) continue;
            var image = Decode(bytes, maxSide, out width, out height);
            if (image != null) { byteCount = data.Length; return image; }
        }
        return null;
    }

    private static BitmapSource Decode(byte[] bytes, int maxSide, out int width, out int height)
    {
        width = height = 0;
        try
        {
            using var stream = new MemoryStream(bytes, false);
            var frame = BitmapFrame.Create(stream, BitmapCreateOptions.DelayCreation, BitmapCacheOption.None);
            if (frame.PixelWidth <= 0 || frame.PixelHeight <= 0 || (long)frame.PixelWidth * frame.PixelHeight > 64000000) return null;
            stream.Position = 0;
            var image = new BitmapImage();
            image.BeginInit();
            image.StreamSource = stream;
            image.CacheOption = BitmapCacheOption.OnLoad;
            if (frame.PixelWidth >= frame.PixelHeight) image.DecodePixelWidth = Math.Min(frame.PixelWidth, maxSide);
            else image.DecodePixelHeight = Math.Min(frame.PixelHeight, maxSide);
            image.EndInit();
            image.Freeze();
            width = frame.PixelWidth;
            height = frame.PixelHeight;
            return image;
        }
        catch (Exception ex) when (ex is IOException || ex is NotSupportedException || ex is FormatException ||
                                    ex is ArgumentException || ex is System.Runtime.InteropServices.COMException)
        {
            return null;
        }
    }
}
