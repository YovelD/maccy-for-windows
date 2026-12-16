using System;
using System.Collections.Generic;
using System.Linq;
using System.Globalization;
using System.Text.RegularExpressions;

namespace Maccy.Windows;

internal static class Search
{
    // History.swift searches the pinned and unpinned collections independently.
    public static List<Entry> Filter(IEnumerable<Entry> items, string query, SearchMode mode)
        => Filter(items, query, mode, out _);

    internal static List<Entry> Filter(IEnumerable<Entry> items, string query, SearchMode mode, out SearchMode matchedBy)
    {
        matchedBy = mode;
        var all = items.ToList();
        if (query.Length == 0) return all;
        if (mode == SearchMode.Exact || mode == SearchMode.Mixed)
        {
            var matches = all.Where(item => item.SearchText.IndexOf(query, StringComparison.OrdinalIgnoreCase) >= 0).ToList();
            if (matches.Count > 0 || mode == SearchMode.Exact) { matchedBy = SearchMode.Exact; return matches; }
        }
        if (mode == SearchMode.Regex || mode == SearchMode.Mixed)
        {
            var matches = new List<Entry>();
            try
            {
                var regex = new Regex(query, RegexOptions.CultureInvariant, TimeSpan.FromMilliseconds(20));
                matches = all.Where(item => regex.IsMatch(item.SearchText)).ToList();
            }
            catch (ArgumentException) { } // Allow an unfinished expression while typing.
            catch (RegexMatchTimeoutException) { }
            if (matches.Count > 0 || mode == SearchMode.Regex) { matchedBy = SearchMode.Regex; return matches; }
        }
        matchedBy = SearchMode.Fuzzy;
        var pattern = new FuzzyPattern(query);
        return all.Select(item => (item, score: pattern.Score(item.SearchText, null)))
            .Where(hit => hit.score < 1).OrderBy(hit => hit.score).Select(hit => hit.item).ToList();
    }

    internal static List<(int start, int length)> HighlightRanges(string title, string query, SearchMode mode)
    {
        var ranges = new List<(int, int)>();
        if (string.IsNullOrEmpty(query) || string.IsNullOrEmpty(title)) return ranges;
        if (mode == SearchMode.Regex)
        {
            try
            {
                var match = Regex.Match(title, query, RegexOptions.CultureInvariant, TimeSpan.FromMilliseconds(20));
                if (match.Success && match.Length > 0) ranges.Add((match.Index, match.Length));
            }
            catch (ArgumentException) { }
            catch (RegexMatchTimeoutException) { }
            return ranges;
        }
        if (mode == SearchMode.Fuzzy)
        {
            new FuzzyPattern(query).Score(title, ranges);
            return ranges;
        }
        int index = title.IndexOf(query, StringComparison.OrdinalIgnoreCase);
        if (index >= 0) ranges.Add((index, query.Length));
        return ranges;
    }

    // Maccy 2.8.0 uses Fuse 1.4 with location 0, distance 100, threshold .7 and
    // a 64-bit pattern mask. Map character matches back to UTF-16 for WPF runs.
    private sealed class FuzzyPattern
    {
        private readonly string query;
        private readonly int length;
        private readonly ulong highBit;
        private readonly Dictionary<string, ulong> alphabet = new(StringComparer.OrdinalIgnoreCase);

        internal FuzzyPattern(string query)
        {
            this.query = query;
            var elements = StringInfo.ParseCombiningCharacters(query);
            length = elements.Length;
            if (length == 0 || length > 64) return;
            highBit = 1UL << (length - 1);
            for (int i = 0; i < length; i++)
            {
                string symbol = Element(query, elements, i);
                alphabet.TryGetValue(symbol, out var mask);
                alphabet[symbol] = mask | 1UL << (length - 1 - i);
            }
        }

        private static string Element(string value, int[] starts, int i) =>
            value.Substring(starts[i], (i + 1 == starts.Length ? value.Length : starts[i + 1]) - starts[i]);

        internal double Score(string text, List<(int, int)> ranges)
        {
            var offsets = StringInfo.ParseCombiningCharacters(text);
            if (offsets.Length > 5001)
            {
                text = text.Substring(0, offsets[5001]);
                Array.Resize(ref offsets, 5001);
            }
            if (string.Equals(text, query, StringComparison.OrdinalIgnoreCase))
            {
                ranges?.Add((0, text.Length));
                return 0;
            }
            if (highBit == 0 || offsets.Length == 0) return 1;
            var symbols = new ulong[Math.Min(offsets.Length, 71 + length)];
            for (int i = 0; i < symbols.Length; i++) alphabet.TryGetValue(Element(text, offsets, i), out symbols[i]);
            var hits = ranges == null ? null : new bool[offsets.Length];
            double threshold = 0.7, score = 1;
            int exact = text.IndexOf(query, StringComparison.OrdinalIgnoreCase);
            while (exact >= 0)
            {
                int start = Array.BinarySearch(offsets, exact);
                if (start >= 0 && start + length <= offsets.Length)
                {
                    threshold = Math.Min(threshold, start / 100.0);
                    if (hits != null) for (int i = start; i < start + length; i++) hits[i] = true;
                }
                if (hits == null) break;
                exact = text.IndexOf(query, exact + query.Length, StringComparison.OrdinalIgnoreCase);
            }

            // At this distance every additional character of offset costs 0.01.
            var previous = new ulong[symbols.Length + length + 2];
            var current = new ulong[previous.Length];
            for (int errors = 0; errors < length; errors++)
            {
                double penalty = (double)errors / length;
                if (penalty > threshold) break;
                int distance = (int)Math.Floor((threshold - penalty) * 100 + 1e-10);
                int finish = Math.Min(offsets.Length, distance) + length;
                current[finish] = (1UL << errors) - 1;
                for (int i = finish - 1; i >= 0; i--)
                {
                    ulong mask = i < symbols.Length ? symbols[i] : 0;
                    if (hits != null && mask != 0) hits[i] = true;
                    current[i] = ((current[i + 1] << 1) | 1) & mask;
                    if (errors > 0) current[i] |= ((previous[i + 1] | previous[i]) << 1) | 1 | previous[i + 1];
                    if ((current[i] & highBit) == 0) continue;
                    score = penalty + i / 100.0;
                    if (score <= threshold) threshold = score;
                }
                (previous, current) = (current, previous);
            }
            if (hits != null && score < 1)
                for (int i = 0; i < hits.Length;)
                {
                    if (!hits[i]) { i++; continue; }
                    int start = offsets[i++];
                    while (i < hits.Length && hits[i]) i++;
                    ranges.Add((start, (i == offsets.Length ? text.Length : offsets[i]) - start));
                }
            return score;
        }
    }
}
