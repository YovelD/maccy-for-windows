using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;

namespace Maccy.Windows;

internal static class CaptureRules
{
    internal static IEnumerable<string> Lines(string text) => (text ?? "").Split(new[] { '\r', '\n' },
        StringSplitOptions.RemoveEmptyEntries).Where(line => !string.IsNullOrWhiteSpace(line));
    internal static IEnumerable<string> FormatNames(string text) => Lines(text).Select(line => line.Trim());
    private static Regex Expression(string pattern) => new(pattern, RegexOptions.CultureInvariant, TimeSpan.FromMilliseconds(100));
    internal static bool ValidFormatNames(string value) => FormatNames(value).All(name =>
        name.Length <= 255 && (!name.All(char.IsDigit) || (ushort.TryParse(name, out var id) && id > 0)));

    internal static void Validate(string patterns)
    {
        foreach (var line in Lines(patterns)) Expression(line);
    }
    internal static bool ExcludesText(Clip clip, string patterns)
    {
        if (string.IsNullOrWhiteSpace(patterns)) return false;
        string text = clip.PlainText;
        if (text == null)
        {
            var rich = new Clip();
            foreach (var format in new[] { ClipFormat.Rtf, ClipFormat.Html })
                if (clip.Parts.TryGetValue(format, out var bytes)) rich.Parts.Add(format, bytes);
            if (rich.Parts.Count > 0) text = rich.PreviewText();
        }
        if (text == null) return false;
        try { return Lines(patterns).Any(line => Expression(line).IsMatch(text)); }
        catch (RegexMatchTimeoutException) { return true; }
    }
}
