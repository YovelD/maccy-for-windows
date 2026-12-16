using System;
using System.Linq;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Threading.Tasks;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Windows.Graphics.Imaging;
using Windows.Media.Ocr;
using Windows.Globalization;

namespace Maccy.Windows;

internal static class ImageOcr
{
    // Called on a worker thread. A null result allows a retry after a language pack is installed.
    internal static async Task<string> Recognize(Clip clip)
    {
        var installed = OcrEngine.AvailableRecognizerLanguages;
        var engine = OcrEngine.TryCreateFromUserProfileLanguages();
        if (engine == null && installed.FirstOrDefault() is { } language)
            engine = OcrEngine.TryCreateFromLanguage(language);
        if (engine == null) return null;
        var image = clip.ImagePreview((int)OcrEngine.MaxImageDimension);
        if (image == null) return null;
        var gray = new FormatConvertedBitmap(image, PixelFormats.Gray8, null, 0);
        byte[] pixels = new byte[checked(gray.PixelWidth * gray.PixelHeight)];
        gray.CopyPixels(pixels, gray.PixelWidth, 0);
        using var bitmap = new SoftwareBitmap(BitmapPixelFormat.Gray8, gray.PixelWidth, gray.PixelHeight);
        bitmap.CopyFromBuffer(pixels.AsBuffer());
        async Task<string> Read(OcrEngine recognizer) => string.Join(Environment.NewLine,
            (await recognizer.RecognizeAsync(bitmap)).Lines.Select(line => line.Text));
        string text = await Read(engine);
        if (installed.Count < 2) return text;
        string detected = LanguageDetection.Detect(text);
        bool Matches(Language candidate) => detected != null && (candidate.LanguageTag.Equals(detected, StringComparison.OrdinalIgnoreCase) ||
            candidate.LanguageTag.StartsWith(detected + "-", StringComparison.OrdinalIgnoreCase));
        if (Matches(engine.RecognizerLanguage)) return text;
        foreach (var candidate in installed.Where(lang => lang.LanguageTag != engine.RecognizerLanguage.LanguageTag &&
            (Matches(lang) || string.IsNullOrWhiteSpace(text))))
        {
            var alternate = OcrEngine.TryCreateFromLanguage(candidate);
            if (alternate == null) continue;
            string retry = await Read(alternate);
            if (!string.IsNullOrWhiteSpace(retry)) return retry;
        }
        return text;
    }
}
