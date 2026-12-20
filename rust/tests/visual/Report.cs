// Read-only comparison of native-size screenshots. Never open a desktop or a
// Maccy profile in report mode. Print Markdown to stdout for reproducible logs.
using System;
using System.Globalization;
using System.IO;
using System.Text;
using System.Windows.Media;
using System.Windows.Media.Imaging;

internal static class Report
{
    private const int Tolerance = 16;

    private static BitmapFrame Load(string path)
    {
        using var stream = File.OpenRead(path);
        return new PngBitmapDecoder(stream, BitmapCreateOptions.IgnoreColorProfile, BitmapCacheOption.OnLoad).Frames[0];
    }

    private static byte[] Pixels(BitmapSource frame)
    {
        int stride = checked(frame.PixelWidth * 4);
        var buffer = new byte[checked(stride * frame.PixelHeight)];
        var bgra = new FormatConvertedBitmap(frame, PixelFormats.Bgra32, null, 0);
        bgra.CopyPixels(buffer, stride, 0);
        return buffer;
    }

    private static string Size(BitmapSource frame) =>
        frame == null ? "absent" : $"{frame.PixelWidth}×{frame.PixelHeight}";

    internal static int Compare(string target)
    {
        Console.OutputEncoding = new UTF8Encoding(false);
        CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("fr-FR");
        Console.WriteLine("# Comparaison des captures WPF et Win32");
        Console.WriteLine();
        Console.WriteLine($"| Écran | WPF (px) | Rust (px) | Pixels différents | Écart > {Tolerance} | Erreur moyenne RVB |");
        Console.WriteLine("|---|---:|---:|---:|---:|---:|");
        bool complete = Pair("Historique", "picker-light", "picker-light");
        complete &= Pair("Aperçu", "picker-preview", "picker-preview");
        Pair("Général", "settings-general", "preferences-light");
        Pair("Confidentialité", "settings-privacy", "preferences-privacy");
        Pair("Raccourcis", "settings-shortcuts", "preferences-shortcuts", "preferences-rtl");
        Pair("Affichage", "settings-appearance", "preferences-appearance", "preferences-dark");
        Pair("Mises à jour", "settings-updates", "preferences-updates");
        Pair("Épingles", "settings-pins", "preferences-light-pins", "preferences-pins");
        Console.WriteLine();
        Console.WriteLine($"Un pixel dépasse la tolérance si au moins un canal RVBA varie de plus de {Tolerance} sur 255. " +
            "L’erreur moyenne est la moyenne des écarts absolus sur les trois canaux de couleur, sur une échelle de 0 à 255.");
        Console.WriteLine("Aucune mise à l’échelle. Le tiret indique des dimensions différentes ou une capture absente. " +
            "L’astérisque indique une autre langue, un autre thème ou un contenu différent. Seules les dimensions sont alors comparées.");
        Console.WriteLine("L’horodatage, le curseur de saisie et le lissage des polices peuvent faire varier ces mesures.");
        return complete ? 0 : 2;

        bool Pair(string title, string reference, string candidate, string alternate = null)
        {
            BitmapFrame Read(string name)
            {
                if (name == null) return null;
                var path = Path.Combine(target, name + ".png");
                return File.Exists(path) ? Load(path) : null;
            }
            var left = Read("wpf-" + reference);
            var right = Read(candidate);
            bool other = right == null && (right = Read(alternate)) != null;
            string label = other ? title + @" \*" : title;
            string prefix = $"| {label} | {Size(left)} | {Size(right)} |";
            if (other || left == null || right == null ||
                left.PixelWidth != right.PixelWidth || left.PixelHeight != right.PixelHeight)
            {
                Console.WriteLine(prefix + " — | — | — |");
                return false;
            }
            var a = Pixels(left);
            var b = Pixels(right);
            int count = a.Length / 4, different = 0, outside = 0;
            long absolute = 0;
            for (int i = 0; i < a.Length; i += 4)
            {
                int max = 0;
                for (int c = 0; c < 4; c++)
                {
                    int delta = Math.Abs(a[i + c] - b[i + c]);
                    max = Math.Max(max, delta);
                    if (c < 3) absolute += delta;
                }
                if (max != 0) different++;
                if (max > Tolerance) outside++;
            }
            string Rate(int n) => $"{n} ({100.0 * n / count:F2} %)";
            Console.WriteLine($"{prefix} {Rate(different)} | {Rate(outside)} | {absolute / (3.0 * count):F3} |");
            return true;
        }
    }
}
