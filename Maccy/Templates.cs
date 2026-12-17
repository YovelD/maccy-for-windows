using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Controls;

namespace Maccy.Windows;

internal static class Templates
{
    // Only opted-in pins expand. Never evaluate expressions or recursively expand field values.
    private static readonly Regex Token = new(@"(?<!\{)\{([\p{L}_][\p{L}\d_]{0,39})\}(?!\})");

    internal static string[] Fields(string text) => Token.Matches(text).Cast<Match>()
        .Select(match => match.Groups[1].Value).Where(name => name != "date" && name != "time")
        .Distinct(StringComparer.Ordinal).Take(13).ToArray();

    internal static string Expand(string text, DateTime now, IReadOnlyDictionary<string, string> fields)
    {
        int length = text.Length;
        return Token.Replace(text, match => {
            var name = match.Groups[1].Value;
            string value = name switch {
                "date" => now.ToString("d"),
                "time" => now.ToString("t"),
                _ => fields[name]
            };
            length += value.Length - match.Length;
            if (length > 4_000_000) throw new InvalidOperationException(L.T("The template is too long."));
            return value;
        });
    }

    internal static Clip Render(Clip source, DateTime now, IReadOnlyDictionary<string, string> fields) =>
        Clip.FromText(Expand(source.PreviewText(), now, fields)).InheritPrivacy(source);

    internal static Window Prompt(Dictionary<string, string> fields)
    {
        var panel = new StackPanel { Margin = new Thickness(18, 8, 18, 14) };
        var inputs = new Dictionary<string, TextBox>();
        foreach (string name in fields.Keys)
        {
            var input = new TextBox { Padding = new Thickness(5), MaxLength = 1000 };
            inputs.Add(name, input);
            panel.Children.Add(new Label { Content = name, Target = input });
            panel.Children.Add(input);
        }
        var buttons = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 14, 0, 0) };
        var ok = new Button { Content = L.T("Continue"), IsDefault = true, Padding = new Thickness(12, 4, 12, 4) };
        buttons.Children.Add(new Button { Content = L.T("Cancel"), IsCancel = true, Padding = ok.Padding, Margin = new Thickness(0, 0, 8, 0) });
        buttons.Children.Add(ok);
        panel.Children.Add(buttons);
        var window = new Window {
            Title = L.T("Fill in template") + " · Maccy", FlowDirection = L.Direction, Width = 400, MaxHeight = SystemParameters.WorkArea.Height * .85,
            SizeToContent = SizeToContent.Height, ResizeMode = ResizeMode.NoResize, ShowInTaskbar = false, FontSize = 13,
            Content = new ScrollViewer { Content = panel, VerticalScrollBarVisibility = ScrollBarVisibility.Auto }
        };
        window.Loaded += (_, _) => inputs.Values.First().Focus();
        ok.Click += (_, _) => {
            foreach (var pair in inputs) fields[pair.Key] = pair.Value.Text;
            window.DialogResult = true;
        };
        return window;
    }
}
