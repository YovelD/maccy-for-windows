using System.Windows;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Media;

namespace Maccy.Windows;

public sealed class RowTitleBlock : TextBlock
{
    public static readonly DependencyProperty ItemProperty = DependencyProperty.Register(nameof(Item), typeof(object),
        typeof(RowTitleBlock), new PropertyMetadata(null, (obj, args) => ((RowTitleBlock)obj).Render(args.NewValue as Row)));
    public object Item { get => GetValue(ItemProperty); set => SetValue(ItemProperty, value); }

    private void Render(Row row)
    {
        // Accessing Inlines makes WPF use its rich text model even for a single run.
        if (row == null || row.HasThumbnail || string.IsNullOrEmpty(row.Query))
        {
            Text = row == null || row.HasThumbnail ? "" : row.Entry.Title;
            return;
        }
        string title = row.Entry.Title;
        var ranges = Search.HighlightRanges(title, row.Query, row.MatchedBy);
        if (ranges.Count == 0) { Text = title; return; }
        Inlines.Clear();
        int offset = 0;
        foreach (var (start, length) in ranges)
        {
            if (start > offset) Inlines.Add(new Run(title.Substring(offset, start - offset)));
            var run = new Run(title.Substring(start, length));
            switch (row.History.Options.Highlight)
            {
                case MatchStyle.Color: run.Background = Brushes.Gold; run.Foreground = Brushes.Black; break;
                case MatchStyle.Italic: run.FontStyle = FontStyles.Italic; break;
                case MatchStyle.Underline: run.TextDecorations = System.Windows.TextDecorations.Underline; break;
                default: run.FontWeight = FontWeights.Bold; break;
            }
            Inlines.Add(run);
            offset = start + length;
        }
        if (offset < title.Length) Inlines.Add(new Run(title.Substring(offset)));
    }
}
