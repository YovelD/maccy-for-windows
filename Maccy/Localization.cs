using System;
using System.Collections.Generic;
using System.IO;
using System.Text.RegularExpressions;
using System.Globalization;
using System.Linq;
using System.Windows;
using System.Windows.Controls;

namespace Maccy.Windows;

internal static class L
{
    internal static string Language { get; set; }
    private static readonly Dictionary<string, Dictionary<string, string>> Catalogs = new(StringComparer.OrdinalIgnoreCase);
    internal static readonly string[] Languages;

    static L()
    {
        var assembly = typeof(L).Assembly;
        foreach (var resource in assembly.GetManifestResourceNames())
        {
            var name = resource.Replace('\\', '/');
            if (!name.StartsWith("MaccyLabels/", StringComparison.Ordinal)) continue;
            var parts = name.Split('/');
            if (parts.Length != 3 || !parts[1].EndsWith(".lproj", StringComparison.Ordinal)) continue;
            var language = Path.GetFileNameWithoutExtension(parts[1]);
            var labels = new Dictionary<string, string>();
            Catalogs.Add(language, labels);
            using var reader = new StreamReader(assembly.GetManifestResourceStream(resource));
            foreach (Match match in Regex.Matches(reader.ReadToEnd(), @"""([^""]+)""\s*=\s*""((?:\\.|[^""\\])*)""\s*;"))
                labels.Add(match.Groups[1].Value, match.Groups[2].Value.Replace("\\\"", "\"").Replace("\\n", "\n"));
        }
        Languages = new[] { "en", "fr" }.Concat(Catalogs.Keys.Where(code => code != "en" && code != "fr").OrderBy(LanguageName)).ToArray();
    }
    internal static string LanguageName(string code)
    {
        try { return CultureInfo.GetCultureInfo(code).NativeName; }
        catch (CultureNotFoundException) { return code; }
    }

    private static string CurrentLanguage()
    {
        if (Language != null) return Language;
        var culture = CultureInfo.CurrentUICulture;
        while (culture.Name.Length > 0 && !Catalogs.ContainsKey(culture.Name)) culture = culture.Parent;
        return culture.Name;
    }

    internal static string T(string text)
    {
        if (text == null) return null;
        return Catalogs.TryGetValue(CurrentLanguage(), out var labels) && labels.TryGetValue(text, out var value) ? value : text;
    }

    internal static IReadOnlyDictionary<string, string> Labels(string code) => Catalogs[code];
    internal static FlowDirection Direction => CurrentLanguage() is "ar" or "ckb" or "fa" or "he"
        ? FlowDirection.RightToLeft : FlowDirection.LeftToRight;

    internal static void Translate(DependencyObject node)
    {
        if (node is Window window)
        {
            window.Title = T(window.Title);
            window.FlowDirection = Direction;
        }
        if (node is HeaderedContentControl header && header.Header is string title) header.Header = T(title);
        if (node is ContentControl content && content.Content is string label) content.Content = T(label);
        if (node is TextBlock block) block.Text = T(block.Text);
        foreach (var child in LogicalTreeHelper.GetChildren(node).OfType<DependencyObject>().ToArray()) Translate(child);
    }
}
