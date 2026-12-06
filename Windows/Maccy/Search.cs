using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;

namespace Maccy.Windows;

internal static class Search
{
    // History.swift searches the pinned and unpinned collections independently.
    public static List<Entry> Filter(IEnumerable<Entry> items, string query, SearchMode mode)
    {
        var all = items.ToList();
        if (query.Length == 0) return all;
        if (mode == SearchMode.Exact || mode == SearchMode.Mixed)
        {
            var matches = all.Where(item => item.SearchText.IndexOf(query, StringComparison.OrdinalIgnoreCase) >= 0).ToList();
            if (matches.Count > 0 || mode == SearchMode.Exact) return matches;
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
            if (matches.Count > 0 || mode == SearchMode.Regex) return matches;
        }
        string pattern = query.ToUpperInvariant();
        return all.Select(item => (item, score: FuzzyScore(item.SearchText.ToUpperInvariant(), pattern)))
            .Where(hit => hit.score <= 0.7).OrderBy(hit => hit.score).Select(hit => hit.item).ToList();
    }

    // Approximate substring matching with Fuse's error and start-position penalties.
    // Only the first 70 positions can meet Maccy's 0.7 threshold at distance 100.
    private static double FuzzyScore(string text, string pattern)
    {
        if (text == pattern) return 0;
        if (pattern.Length > 63)
        {
            int index = text.IndexOf(pattern, StringComparison.Ordinal);
            return index < 0 ? 1 : index / 100.0;
        }
        var masks = new Dictionary<char, ulong>();
        for (int i = 0; i < pattern.Length; i++)
        {
            masks.TryGetValue(pattern[i], out ulong mask);
            masks[pattern[i]] = mask | 1UL << (pattern.Length - i - 1);
        }
        ulong match = 1UL << (pattern.Length - 1);
        int length = Math.Min(text.Length, 71 + pattern.Length * 2);
        var previous = new ulong[length + 1];
        var current = new ulong[length + 1];
        double best = 1;
        for (int errors = 0; errors < pattern.Length && errors / (double)pattern.Length <= Math.Min(0.7, best); errors++)
        {
            current[length] = (1UL << errors) - 1;
            for (int i = length - 1; i >= 0; i--)
            {
                masks.TryGetValue(text[i], out ulong mask);
                current[i] = ((current[i + 1] << 1) | 1) & mask;
                if (errors > 0) current[i] |= ((previous[i + 1] | previous[i]) << 1) | 1 | previous[i + 1];
                if ((current[i] & match) != 0) best = Math.Min(best, errors / (double)pattern.Length + i / 100.0);
            }
            (previous, current) = (current, previous);
        }
        return best;
    }
}
