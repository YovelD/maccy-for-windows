using System;
using System.Linq;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Threading.Tasks;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Windows.Graphics.Imaging;
using Windows.Media.Ocr;

namespace Maccy.Windows;

internal static class ImageOcr
{
    // Called on a worker thread. A null result allows a retry after a language pack is installed.
    internal static async Task<string> Recognize(Clip clip)
    {
        var engine = OcrEngine.TryCreateFromUserProfileLanguages();
        if (engine == null && OcrEngine.AvailableRecognizerLanguages.FirstOrDefault() is { } language)
            engine = OcrEngine.TryCreateFromLanguage(language);
        if (engine == null) return null;
        var image = clip.ImagePreview((int)OcrEngine.MaxImageDimension);
        if (image == null) return null;
        var gray = new FormatConvertedBitmap(image, PixelFormats.Gray8, null, 0);
        byte[] pixels = new byte[checked(gray.PixelWidth * gray.PixelHeight)];
        gray.CopyPixels(pixels, gray.PixelWidth, 0);
        using var bitmap = new SoftwareBitmap(BitmapPixelFormat.Gray8, gray.PixelWidth, gray.PixelHeight);
        bitmap.CopyFromBuffer(pixels.AsBuffer());
        var result = await engine.RecognizeAsync(bitmap);
        return string.Join(Environment.NewLine, result.Lines.Select(line => line.Text));
    }
}
