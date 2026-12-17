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

    internal PinEditor(History history, Entry entry, string destination = null)
    {
        InitializeComponent();
        L.Translate(this);
        this.history = history;
        this.entry = entry;
        if (entry.Pin == null)
        {
            Title = L.T("Edit item") + " · Maccy";
            ShortcutPanel.Visibility = Visibility.Collapsed;
            PinOptions.Visibility = Visibility.Collapsed;
            MinHeight = 280;
            Height = 360;
        }
        Alias.Text = entry.Title;
        if (string.IsNullOrWhiteSpace(destination)) AddDestination.Visibility = Visibility.Collapsed;
        else
        {
            DestinationName.Text = "+ " + destination;
            AddDestination.ToolTip = destination + ".exe";
            AddDestination.Click += (_, _) => Apps.Text = string.IsNullOrWhiteSpace(Apps.Text) ? destination :
                Apps.Text.TrimEnd() + ", " + destination;
            Apps.TextChanged += (_, _) => AddDestination.IsEnabled = !WindowsClipboard.MatchesApp(destination, Apps.Text);
        }
        Apps.Text = entry.PinApps;
        TemplateMode.IsChecked = entry.IsTemplate;
        var assigned = PickerShortcuts.Assigned(history.Options);
        PinKey.SelectionChanged += (_, _) => KeyHint.Text = PickerShortcuts.PinLabel(PinKey.SelectedItem as string, assigned);
        PinKey.ItemsSource = new[] { "" }.Concat(history.AvailableKeys(entry.Id)).ToList();
        PinKey.SelectedItem = entry.Pin;
        var clip = history.Load(entry);
        rich = clip.Kind == "Rich text";
        Body.IsReadOnly = !(rich || clip.Kind == "Text");
        if (Body.IsReadOnly) TemplateMode.Visibility = TemplateHint.Visibility = Visibility.Collapsed;
        Body.Text = clip.HasImage ? entry.RecognizedText ?? L.T("Image") : clip.PreviewText();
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
                Body.IsReadOnly || Body.Text == original ? null : Body.Text, Apps.Text, TemplateMode.IsChecked == true);
            DialogResult = true;
        }
        catch (InvalidOperationException ex) { Status.Text = L.T(ex.Message); }
    }
}
