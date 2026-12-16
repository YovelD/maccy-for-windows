using System;
using System.Linq;
using System.Windows;
using System.Windows.Input;

namespace Maccy.Windows;

public partial class PinEditor : Window
{
    private readonly History history;
    private readonly Entry entry;
    private readonly string original;
    private readonly bool rich;

    internal PinEditor(History history, Entry entry)
    {
        InitializeComponent();
        L.Translate(this);
        this.history = history;
        this.entry = entry;
        if (entry.Pin == null)
        {
            Title = L.T("Edit item") + " · Maccy";
            ShortcutPanel.Visibility = Visibility.Collapsed;
        }
        Alias.Text = entry.Title;
        PinKey.ItemsSource = new[] { "" }.Concat(history.AvailableKeys(entry.Id)).ToList();
        PinKey.SelectedItem = entry.Pin;
        var clip = history.Load(entry);
        rich = clip.Kind == "Rich text";
        Body.IsReadOnly = !(rich || clip.Kind == "Text");
        Body.Text = clip.HasImage ? entry.RecognizedText ?? "Image" : clip.PreviewText();
        original = Body.Text;
        Body.TextChanged += (_, _) => Status.Text = rich && Body.Text != original
            ? L.T("Saving edited content converts this item to plain text.") : "";
        Loaded += (_, _) => { Alias.Focus(); Alias.SelectAll(); };
        PreviewKeyDown += (_, e) =>
        {
            if (e.Key == Key.Enter && Keyboard.Modifiers == ModifierKeys.Control) { Save(this, e); e.Handled = true; }
        };
    }

    private void Save(object sender, RoutedEventArgs args)
    {
        try
        {
            history.EditItem(entry.Id, Alias.Text, (string)PinKey.SelectedItem,
                Body.IsReadOnly || Body.Text == original ? null : Body.Text);
            DialogResult = true;
        }
        catch (InvalidOperationException ex) { Status.Text = L.T(ex.Message); }
    }
}
