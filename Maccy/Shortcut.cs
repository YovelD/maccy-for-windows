using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows.Input;

namespace Maccy.Windows;

internal enum PickerCommand
{
    Pin, Delete, Preview, SmartPaste, Edit, Mark, MoveUp, MoveDown, ClearSearch, ClearUnpinned,
    ClearAll, Presentation, Preferences
}

internal static class PickerShortcuts
{
    internal static readonly Dictionary<PickerCommand, (string label, string gesture)> Defaults = new()
    {
        [PickerCommand.Pin] = ("Pin / unpin", "Alt+P"),
        [PickerCommand.Delete] = ("Delete item", "Alt+Delete"),
        [PickerCommand.Preview] = ("Preview", "F2"),
        [PickerCommand.SmartPaste] = ("Smart Paste…", "Ctrl+K"),
        [PickerCommand.Edit] = ("Edit item or pin", "Ctrl+F2"),
        [PickerCommand.Mark] = ("Mark / unmark for stack", "Ctrl+Space"),
        [PickerCommand.MoveUp] = ("Move pin up", "Alt+Up"),
        [PickerCommand.MoveDown] = ("Move pin down", "Alt+Down"),
        [PickerCommand.ClearSearch] = ("Clear search", "Ctrl+U"),
        [PickerCommand.ClearUnpinned] = ("Clear unpinned…", "Ctrl+Shift+Delete"),
        [PickerCommand.ClearAll] = ("Clear all…", "Ctrl+Shift+Backspace"),
        [PickerCommand.Presentation] = ("Presentation mode", ""),
        [PickerCommand.Preferences] = ("Preferences…", "Ctrl+,")
    };

    internal static bool Reserved(Shortcut gesture)
    {
        var key = gesture.Key;
        var mods = gesture.Modifiers;
        if (key is Key.Escape or Key.Tab or Key.Enter) return true;
        if (mods == ModifierKeys.Control && key is Key.P or Key.N or Key.C or Key.V or Key.X or Key.A or Key.Z or Key.Y) return true;
        return (mods is ModifierKeys.Control or ModifierKeys.Alt) && key >= Key.D1 && key <= Key.D9;
    }

    internal static HashSet<Shortcut> Assigned(Preferences options) =>
        new(Defaults.Keys.Select(options.Gesture).Append(options.Opening));

    // A pin can still be pasted with Alt when Ctrl is used by a picker action.
    internal static string PinLabel(string key, HashSet<Shortcut> assigned)
    {
        if (string.IsNullOrEmpty(key)) return "";
        var symbol = key.ToUpperInvariant();
        if (!char.IsLetter(key[0])) return "Ctrl+" + symbol;
        var letter = Key.A + (key[0] - 'a');
        var control = new Shortcut(letter, ModifierKeys.Control);
        if (!Reserved(control) && !assigned.Contains(control)) return "Ctrl+" + symbol;
        return assigned.Contains(new Shortcut(letter, ModifierKeys.Alt)) ? "" : "Alt+" + symbol;
    }
}

internal readonly struct Shortcut
{
    internal readonly Key Key;
    internal readonly ModifierKeys Modifiers;
    internal Shortcut(Key key, ModifierKeys modifiers) { Key = key; Modifiers = modifiers; }
    internal int VirtualKey => KeyInterop.VirtualKeyFromKey(Key);
    public override string ToString()
    {
        if (Key == Key.None) return "";
        var parts = new[] { (ModifierKeys.Control, "Ctrl"), (ModifierKeys.Alt, "Alt"),
            (ModifierKeys.Shift, "Shift"), (ModifierKeys.Windows, "Win") };
        var modifiers = Modifiers;
        return string.Concat(parts.Where(p => modifiers.HasFlag(p.Item1)).Select(p => p.Item2 + "+")) +
            (Key switch { Key.OemComma => ",", Key.Back => "Backspace", _ when Key >= Key.D0 && Key <= Key.D9 => (Key - Key.D0).ToString(), _ => Key.ToString() });
    }
    internal static bool TryParse(string text, out Shortcut shortcut)
    {
        shortcut = default;
        if (text == "") return true;
        var parts = (text ?? "").Split('+').Select(p => p.Trim()).ToArray();
        ModifierKeys mods = 0;
        foreach (var part in parts.Take(parts.Length - 1))
        {
            ModifierKeys flag = part.ToLowerInvariant() switch { "ctrl" => ModifierKeys.Control, "alt" => ModifierKeys.Alt,
                "shift" or "maj" => ModifierKeys.Shift, "win" => ModifierKeys.Windows, _ => 0 };
            if (flag == 0 || (flag & mods) != 0) return false;
            mods |= flag;
        }
        var name = parts.Last();
        if (name == ",") name = "OemComma";
        if (name.Equals("Backspace", StringComparison.OrdinalIgnoreCase)) name = "Back";
        if (name.Length == 1 && char.IsDigit(name[0])) name = "D" + name;
        if (!Enum.TryParse(name, true, out Key key) || !Enum.IsDefined(typeof(Key), key) || name.All(char.IsDigit) ||
            key == Key.None || KeyInterop.VirtualKeyFromKey(key) == 0 ||
            key is Key.LeftCtrl or Key.RightCtrl or Key.LeftAlt or Key.RightAlt or Key.LeftShift or Key.RightShift or Key.LWin or Key.RWin)
            return false;
        if (mods == ModifierKeys.None && (key < Key.F1 || key > Key.F24)) return false;
        shortcut = new Shortcut(key, mods);
        return true;
    }
    [System.Runtime.InteropServices.DllImport("user32", CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
    private static extern short VkKeyScan(char ch);

    internal static bool MatchesSymbol(string symbol, Key key, ModifierKeys mods)
    {
        if (symbol?.Length != 1 || char.IsLetterOrDigit(symbol[0])) return false;
        int chord = VkKeyScan(symbol[0]);
        if (chord == -1 || KeyInterop.VirtualKeyFromKey(key) != (chord & 255)) return false;
        var required = ModifierKeys.None;
        if ((chord & 0x100) != 0) required |= ModifierKeys.Shift;
        if ((chord & 0x200) != 0) required |= ModifierKeys.Control;
        if ((chord & 0x400) != 0) required |= ModifierKeys.Alt;
        return mods == (required | ModifierKeys.Control) || mods == (required | ModifierKeys.Alt);
    }
    internal bool Matches(Key key, ModifierKeys mods) => Key != Key.None && Key == key && Modifiers == mods;
}
