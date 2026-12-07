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
        Inlines.Clear();
        if (row == null || row.HasThumbnail) return;
        string title = row.Entry.Title;
        int offset = 0;
        foreach (var (start, length) in Search.HighlightRanges(title, row.Query, row.MatchedBy))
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
