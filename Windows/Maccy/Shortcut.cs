using System;
using System.Linq;
using System.Windows.Input;

namespace Maccy.Windows;

internal readonly struct Shortcut
{
    internal readonly Key Key;
    internal readonly ModifierKeys Modifiers;
    internal Shortcut(Key key, ModifierKeys modifiers) { Key = key; Modifiers = modifiers; }
    internal int VirtualKey => KeyInterop.VirtualKeyFromKey(Key);
    public override string ToString()
    {
        var parts = new[] { (ModifierKeys.Control, "Ctrl"), (ModifierKeys.Alt, "Alt"),
            (ModifierKeys.Shift, "Shift"), (ModifierKeys.Windows, "Win") };
        var modifiers = Modifiers;
        return string.Concat(parts.Where(p => modifiers.HasFlag(p.Item1)).Select(p => p.Item2 + "+")) +
            (Key >= Key.D0 && Key <= Key.D9 ? (Key - Key.D0).ToString() : Key.ToString());
    }
    internal static bool TryParse(string text, out Shortcut shortcut)
    {
        shortcut = default;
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
        if (name.Length == 1 && char.IsDigit(name[0])) name = "D" + name;
        if (!Enum.TryParse(name, true, out Key key) || !Enum.IsDefined(typeof(Key), key) || name.All(char.IsDigit) ||
            key == Key.None || KeyInterop.VirtualKeyFromKey(key) == 0 ||
            key is Key.LeftCtrl or Key.RightCtrl or Key.LeftAlt or Key.RightAlt or Key.LeftShift or Key.RightShift or Key.LWin or Key.RWin)
            return false;
        if (mods == ModifierKeys.None && (key < Key.F1 || key > Key.F24)) return false;
        shortcut = new Shortcut(key, mods);
        return true;
    }
    internal bool Matches(Key key, ModifierKeys mods) => Key == key && Modifiers == mods;
}
