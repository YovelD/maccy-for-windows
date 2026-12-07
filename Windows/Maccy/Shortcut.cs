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
        if (Key == Key.None) return "";
        var parts = new[] { (ModifierKeys.Control, "Ctrl"), (ModifierKeys.Alt, "Alt"),
            (ModifierKeys.Shift, "Shift"), (ModifierKeys.Windows, "Win") };
        var modifiers = Modifiers;
        return string.Concat(parts.Where(p => modifiers.HasFlag(p.Item1)).Select(p => p.Item2 + "+")) +
            (Key >= Key.D0 && Key <= Key.D9 ? (Key - Key.D0).ToString() : Key.ToString());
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
