using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using PhotoSauce.MagicScaler;
using PhotoSauce.NativeCodecs.Libwebp;

namespace Maccy.Windows;

internal enum SmartAction { CleanLink, Upper, Lower, SingleLine, Spaces, Json, TextFile, Qr, Image, Half, Jpeg, Ocr, Base64, Scan, Paths, Names }

internal static class SmartActions
{
    internal static IEnumerable<(SmartAction action, string label)> For(Clip clip, string ocr)
    {
        if (clip.Kind == "Files")
        {
            yield return (SmartAction.Paths, "Full paths");
            yield return (SmartAction.Names, "File names");
        }
        else if (clip.HasImage)
        {
            yield return (SmartAction.Image, "Original size");
            yield return (SmartAction.Half, "Resize to 50%");
            yield return (SmartAction.Jpeg, "Compress as JPEG");
            if (!string.IsNullOrWhiteSpace(ocr)) yield return (SmartAction.Ocr, "Recognized text");
            yield return (SmartAction.Base64, "PNG as Base64");
            yield return (SmartAction.Scan, "Read QR code");
        }
        else
        {
            if (IsLink(clip.PreviewText().Trim())) yield return (SmartAction.CleanLink, "Remove tracking parameters");
            yield return (SmartAction.Lower, "Lowercase");
            yield return (SmartAction.Upper, "Uppercase");
            yield return (SmartAction.SingleLine, "Remove line breaks");
            yield return (SmartAction.Spaces, "Trim extra spaces");
            yield return (SmartAction.Json, "Format JSON");
            yield return (SmartAction.TextFile, "Text file (.txt)");
            yield return (SmartAction.Qr, "Generate QR code");
        }
    }

    private static bool IsLink(string text) => Uri.TryCreate(text, UriKind.Absolute, out var url)
        && (url.Scheme == "http" || url.Scheme == "https") && !text.Any(char.IsWhiteSpace);

    private static bool IsTracking(string field)
    {
        var key = Uri.UnescapeDataString(field.Split('=')[0]).ToLowerInvariant();
        return key.StartsWith("utm_", StringComparison.Ordinal) ||
            key is "fbclid" or "gclid" or "msclkid" or "dclid" or "mc_eid" or "mc_cid" or "igshid";
    }

    // Preserve the encoding, order, repeated keys and fragment of the original link.
    internal static string CleanLink(string text)
    {
        if (!IsLink(text)) return text;
        int start = text.IndexOf('?');
        int end = text.IndexOf('#');
        if (end < 0) end = text.Length;
        if (start < 0 || start >= end) return text;
        var kept = text.Substring(start + 1, end - start - 1).Split('&').Where(field => !IsTracking(field)).ToArray();
        return text.Substring(0, start) + (kept.Length == 0 ? "" : "?" + string.Join("&", kept)) + text.Substring(end);
    }

    internal static string Transform(SmartAction action, string input)
    {
        switch (action)
        {
            case SmartAction.CleanLink: return CleanLink(input.Trim());
            case SmartAction.Lower: return input.ToLower();
            case SmartAction.Upper: return input.ToUpper();
            case SmartAction.SingleLine: return Regex.Replace(input, @"[\r\n]+[ \t]*", " ").Trim();
            case SmartAction.Spaces: return Regex.Replace(input.Trim(), @"[ \t]+", " ");
            case SmartAction.Json:
                if (input.Length > 1_000_000) throw new InvalidOperationException(L.T("This JSON is too large."));
                using (var json = JsonDocument.Parse(input))
                    return JsonSerializer.Serialize(json.RootElement, new JsonSerializerOptions { WriteIndented = true });
            case SmartAction.Names: return string.Join(Environment.NewLine, input.Split('\n').Select(Path.GetFileName));
            case SmartAction.Paths: return input.Replace("\n", Environment.NewLine);
            case SmartAction.TextFile: return input;
            default: throw new ArgumentOutOfRangeException(nameof(action));
        }
    }

    internal static BitmapSource GenerateQr(string text)
    {
        if (string.IsNullOrEmpty(text) || Encoding.UTF8.GetByteCount(text) > 2900)
            throw new InvalidOperationException(L.T("Choose a shorter, nonempty text for the QR code."));
        var picture = new ZXing.Presentation.BarcodeWriter {
            Format = ZXing.BarcodeFormat.QR_CODE,
            Options = new ZXing.QrCode.QrCodeEncodingOptions { Width = 512, Height = 512, Margin = 4, CharacterSet = "UTF-8" }
        }.Write(text);
        picture.Freeze();
        return picture;
    }

    internal static string ReadQr(BitmapSource picture)
    {
        var reader = new ZXing.Presentation.BarcodeReader();
        reader.Options.PossibleFormats = new[] { ZXing.BarcodeFormat.QR_CODE };
        var result = reader.Decode(picture)?.Text;
        if (string.IsNullOrEmpty(result) || result.Contains('\0')) throw new InvalidOperationException(L.T("No readable QR code found."));
        return result;
    }

    private static readonly Lazy<bool> Webp = new(() => {
        CodecManager.Configure(codecs => codecs.UseLibwebp());
        return true;
    });

    internal static byte[] Encode(BitmapSource image, string extension)
    {
        using var buffer = new MemoryStream();
        if (extension == ".webp")
        {
            _ = Webp.Value;
            var settings = new ProcessImageSettings();
            if (!settings.TrySetEncoderFormat("image/webp")) throw new NotSupportedException();
            using var png = new MemoryStream(Encode(image, ".png"));
            MagicImageProcessor.ProcessImage(png, buffer, settings);
        }
        else
        {
            BitmapEncoder encoder = extension switch {
                ".jpg" or ".jpeg" => new JpegBitmapEncoder { QualityLevel = 75 },
                ".png" => new PngBitmapEncoder(),
                ".bmp" => new BmpBitmapEncoder(),
                _ => throw new NotSupportedException()
            };
            encoder.Frames.Add(BitmapFrame.Create(image));
            encoder.Save(buffer);
        }
        return buffer.ToArray();
    }

    internal static Clip ImageClip(BitmapSource picture, byte[] jpeg = null)
    {
        var clip = new Clip();
        if (jpeg == null) clip.Parts[ClipFormat.Png] = Encode(picture, ".png");
        else clip.Parts[ClipFormat.Jpeg] = jpeg;
        // Include CF_DIB for consumers that do not understand registered PNG or JFIF formats.
        var rgb = new FormatConvertedBitmap(picture, System.Windows.Media.PixelFormats.Bgr24, null, 0);
        var bmp = Encode(rgb, ".bmp");
        var dib = new byte[bmp.Length - 14];
        Buffer.BlockCopy(bmp, 14, dib, 0, dib.Length);
        clip.Parts[ClipFormat.Dib] = dib;
        return clip;
    }
}
