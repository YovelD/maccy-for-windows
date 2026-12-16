using System.Windows;
using System.Windows.Media;
using Microsoft.Win32;

namespace Maccy.Windows;

internal static class PickerColors
{
    internal static PickerTheme Resolve(PickerTheme theme)
    {
        if (theme != PickerTheme.System) return theme;
        return Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "AppsUseLightTheme", 1) is int value && value == 0 ? PickerTheme.Dark : PickerTheme.Light;
    }

    private static SolidColorBrush Brush(string hex)
    {
        var brush = new SolidColorBrush((Color)ColorConverter.ConvertFromString(hex));
        brush.Freeze();
        return brush;
    }

    internal static ResourceDictionary Palette(PickerTheme theme, bool highContrast)
    {
        if (highContrast) return new ResourceDictionary {
            ["Surface"] = SystemColors.WindowBrush, ["Field"] = SystemColors.WindowBrush,
            ["Ink"] = SystemColors.WindowTextBrush, ["Muted"] = SystemColors.WindowTextBrush,
            ["Line"] = SystemColors.WindowTextBrush, ["Badge"] = SystemColors.WindowBrush,
            ["Accent"] = SystemColors.HighlightBrush, ["OnAccent"] = SystemColors.HighlightTextBrush,
            ["Selection"] = SystemColors.HighlightBrush, ["SelectedInk"] = SystemColors.HighlightTextBrush
        };

        return theme switch {
            PickerTheme.Dark => Create("#1D222C", "#282F3C", "#F2F5FC", "#B1BDCF", "#3A4455",
                "#2E3746", "#91BCFF", "#102446", "#2C4569", "#E1EEFF"),
            PickerTheme.Sage => Create("#F7FAF5", "#FFFFFF", "#193B32", "#4A6A5D", "#D1DFD5",
                "#E7EFE8", "#106950", "#FFFFFF", "#D5EFE0", "#094A37"),
            PickerTheme.Plum => Create("#271F32", "#352A43", "#FCF5FF", "#CCBBD9", "#504060",
                "#3D304B", "#DEB2FF", "#321443", "#53366A", "#FBEBFF"),
            _ => Create("#FFFFFF", "#F6F8FC", "#182339", "#576781", "#DCE3EF",
                "#EFF3F9", "#245BD6", "#FFFFFF", "#E4EEFF", "#144496")
        };
    }

    private static ResourceDictionary Create(string surface, string field, string ink, string muted, string line,
        string badge, string accent, string onAccent, string selection, string selectedInk) => new() {
        ["Surface"] = Brush(surface), ["Field"] = Brush(field), ["Ink"] = Brush(ink), ["Muted"] = Brush(muted),
        ["Line"] = Brush(line), ["Badge"] = Brush(badge), ["Accent"] = Brush(accent), ["OnAccent"] = Brush(onAccent),
        ["Selection"] = Brush(selection), ["SelectedInk"] = Brush(selectedInk)
    };
}
