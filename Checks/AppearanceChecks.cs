using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Maccy.Windows;

internal static class AppearanceChecks
{
    private static void Check(bool success, string name)
    {
        if (!success) throw new InvalidOperationException(name);
        Console.WriteLine("OK  " + name);
    }

    private static T Find<T>(DependencyObject root, Func<T, bool> predicate) where T : DependencyObject
    {
        if (root is T match && predicate(match)) return match;
        for (int i = 0; i < VisualTreeHelper.GetChildrenCount(root); i++)
        {
            var result = Find(VisualTreeHelper.GetChild(root, i), predicate);
            if (result != null) return result;
        }
        return null;
    }

    internal static void Run(Application app, Controller controller, History history, string directory,
        Action<Action<PreferencesWindow>> dialog)
    {
        var image = new Clip();
        using (var bitmap = new System.Drawing.Bitmap(150, 300))
        using (var stream = new MemoryStream())
        {
            bitmap.Save(stream, System.Drawing.Imaging.ImageFormat.Png);
            image.Parts.Add(ClipFormat.Png, stream.ToArray());
        }
        history.Add(image, "test");
        var original = history.Items.Single(i => i.Kind == "Image");
        var text = new Clip();
        text.Parts.Add(ClipFormat.Text, Encoding.Unicode.GetBytes("  #38796B\0"));
        history.Add(text, "test", typeof(Program).Assembly.Location);
        var picker = app.Windows.OfType<Picker>().Single();
        void Save(PreferencesWindow w) => w.SaveButton.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        TextBlock SymbolFor(Func<Row, bool> predicate)
        {
            var row = picker.Results.Items.Cast<Row>().Single(predicate);
            picker.Results.ScrollIntoView(row);
            picker.UpdateLayout();
            var container = picker.Results.ItemContainerGenerator.ContainerFromItem(row);
            return Find<TextBlock>(container, element => element.Name == "ItemSymbol");
        }
        Image RenderedThumbnail()
        {
            var item = picker.Results.Items.Cast<Row>().Single(r => r.Entry.Id == original.Id);
            picker.Results.ScrollIntoView(item);
            picker.UpdateLayout();
            var container = picker.Results.ItemContainerGenerator.ContainerFromItem(item);
            return Find<Image>(container, element => element.Name == "HistoryImage");
        }
        double RenderedHeight()
        {
            controller.Open();
            var rendered = RenderedThumbnail();
            Console.WriteLine($"Thumbnail setting {history.Options.ThumbnailHeight}, WPF maximum {rendered.MaxHeight}, rendered {rendered.ActualHeight:N2}");
            return rendered.ActualHeight;
        }
        Check(new Preferences().ThumbnailHeight == 40 && new Preferences().AutoPreview && new Preferences().Delay == 1500 &&
            Math.Abs(RenderedHeight() - 40) <= 1, "Fresh preferences and rendered 40-unit thumbnail match upstream defaults");
        Check(SymbolFor(row => row.HasThumbnail).IsVisible, "Image type icon is visible by default");
        Check(history.Options.Theme == PickerTheme.System &&
            PickerColors.Resolve(PickerTheme.System) is PickerTheme.Light or PickerTheme.Dark,
            "The default history theme follows the Windows app mode");
        var contrast = PickerColors.Palette(PickerTheme.Plum, true);
        Check(contrast["Surface"] == SystemColors.WindowBrush && contrast["SelectedInk"] == SystemColors.HighlightTextBrush,
            "High contrast overrides the custom history palette");
        picker.MenuButton.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Check(picker.ActionsMenu.IsOpen && picker.ActionsMenu.Items.OfType<Separator>().Any(), "History actions open with their separator");
        picker.ActionsMenu.IsOpen = false;
        picker.Query.Text = "#387";
        var selected = picker.Selected;
        picker.ThemeButton.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Check(picker.ThemeMenu.IsOpen && picker.ThemeMenu.Items.Count == Enum.GetValues(typeof(PickerTheme)).Length,
            "All history themes are available directly in the picker");
        var plum = (MenuItem)picker.ThemeMenu.Items[(int)PickerTheme.Plum];
        Check(picker.ThemeMenu.Items.OfType<MenuItem>().Single(item => item.IsChecked) == picker.ThemeMenu.Items[0],
            "The menu indicates the current theme");
        plum.RaiseEvent(new RoutedEventArgs(MenuItem.ClickEvent));
        picker.ThemeMenu.IsOpen = false;
        Program.Pump(40);
        var expected = PickerColors.Palette(PickerTheme.Plum, SystemParameters.HighContrast);
        Check(((SolidColorBrush)picker.Background).Color == ((SolidColorBrush)expected["Surface"]).Color &&
            picker.Query.Text == "#387" && picker.Selected == selected && new History(directory).Options.Theme == PickerTheme.Plum,
            "Switching themes recolors the picker, preserves the query and selection and saves the choice");
        picker.ClearButton.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Check(picker.Query.Text == "" && picker.Query.IsKeyboardFocused && picker.ClearButton.Visibility == Visibility.Collapsed,
            "Clearing the search restores keyboard input");
        var restoredImage = RenderedThumbnail();
        Check(restoredImage.IsVisible && restoredImage.Source is BitmapSource && Math.Abs(restoredImage.ActualHeight - 40) <= 1,
            "Clearing a text-only search restores the thumbnail without reopening history");
        dialog(w => {
            Check(w.Theme.SelectedIndex == (int)PickerTheme.Plum && Equals(w.Theme.SelectedItem, "Prune"),
                "The French preferences show the current theme");
            w.Theme.SelectedIndex = (int)PickerTheme.Sage;
            Check(w.TypeIcons.IsChecked == true && Equals(w.TypeIcons.Content, "Afficher les icônes de type d’entrée"),
                "The French appearance control starts checked");
            w.TypeIcons.IsChecked = false;
            w.ImageHeight.Text = "201";
            Save(w);
            Check(w.IsVisible && w.Error.Text.Length > 0, "Invalid image height keeps Preferences open");
            w.ImageHeight.Text = "1";
            w.PreviewWidth.Text = "450";
            w.Lang.SelectedIndex = 1;
            w.AutoUpdate.IsChecked = false;
            w.ShowTitle.IsChecked = w.ShowFooter.IsChecked = w.Symbols.IsChecked = false;
            w.AppIcons.IsChecked = w.RecentInTray.IsChecked = true;
            w.TrayIcon.SelectedIndex = (int)TrayIconStyle.Paperclip;
            w.ShowTray.IsChecked = false;
            w.Highlight.SelectedIndex = (int)MatchStyle.Underline;
            w.SearchField.SelectedIndex = (int)SearchFieldMode.DuringSearch;
            Save(w);
            Check(!w.IsVisible, "Valid appearance controls save");
        });
        Check(Math.Abs(RenderedHeight() - 1) < 0.1, "Smallest thumbnail setting renders at one unit");
        var sage = PickerColors.Palette(PickerTheme.Sage, SystemParameters.HighContrast);
        Check(((SolidColorBrush)picker.ActionButton.Background).Color == ((SolidColorBrush)sage["Accent"]).Color &&
            new History(directory).Options.Theme == PickerTheme.Sage, "Saving preferences updates and persists the picker accent");
        Check(SymbolFor(row => row.HasThumbnail).Visibility == Visibility.Collapsed &&
            SymbolFor(row => row.Entry.Pin != null).IsVisible, "Hiding image icons frees their space and preserves the pin marker");
        Check(picker.SearchPanel.ActualHeight == 0 && picker.Query.IsKeyboardFocused && picker.Footer.Visibility == Visibility.Collapsed &&
            picker.PickerTitle.Visibility == Visibility.Collapsed, "Compact picker keeps type-to-search focused");
        picker.Query.SelectedText = "#387";
        Program.Pump(40);
        picker.UpdateLayout();
        var row = (Row)picker.Results.SelectedItem;
        var title = Find<TextBlock>(picker.Results, block => block.Inlines.OfType<Run>().Any(run => run.Text == "#387"));
        Check(row?.Entry.Title == "#38796B" && picker.SearchPanel.ActualHeight > 0, "Typing reveals search and finds the title without whitespace markers");
        var sourceIcon = Find<Image>(picker.Results, icon => icon.DataContext == row && icon.MaxWidth == 16);
        var deadline = DateTime.UtcNow.AddSeconds(5);
        while (sourceIcon.Source == null && DateTime.UtcNow < deadline) Program.Pump(20);
        Check(sourceIcon.Source is BitmapSource { IsFrozen: true } && row.Swatch?.Color == Color.FromRgb(0x38, 0x79, 0x6B),
            "The source icon loads asynchronously alongside the matching hex swatch");
        Check(SymbolFor(item => item == row).Visibility == Visibility.Collapsed && new History(directory).Options.HideTypeIcons,
            "Filtered text rows hide type icons and the preference survives reopening the history");
        Check(title != null && title.Inlines.OfType<Run>().First().TextDecorations == TextDecorations.Underline,
            "Search match is underlined in the rendered row");
        foreach (var style in new[] { TrayIconStyle.Clipboard, TrayIconStyle.Scissors, TrayIconStyle.Paperclip })
            using (var icon = Appearance.TrayIcon(style)) Check(icon != null, "Loads packaged notification icon: " + style);
        dialog(w => {
            Check(w.TypeIcons.IsChecked == false, "Preferences remember hidden type icons");
            w.TypeIcons.IsChecked = true;
            w.ImageHeight.Text = "200";
            w.SearchField.SelectedIndex = (int)SearchFieldMode.Hidden;
            w.Swatches.IsChecked = false;
            w.ShowTray.IsChecked = true;
            w.Opening.Text = w.Pinning.Text = "";
            Save(w);
        });
        Check(Math.Abs(RenderedHeight() - 200) <= 1, "The indexed thumbnail immediately reserves the requested 200 units");
        var thumbnail = RenderedThumbnail();
        deadline = DateTime.UtcNow.AddSeconds(5);
        while ((thumbnail.Source as BitmapSource)?.PixelHeight != 300 && DateTime.UtcNow < deadline) Program.Pump(20);
        Check(thumbnail.Source is BitmapSource { PixelHeight: 300, IsFrozen: true } && Math.Abs(thumbnail.ActualHeight - 200) <= 1,
            "The original sharpens the visible thumbnail in place after scrolling stops");
        picker.Query.Text = original.Title;
        Check(RenderedThumbnail().Source is BitmapSource { PixelHeight: 300 },
            "An image search result immediately shows the cached high-resolution thumbnail");
        picker.Query.Clear();
        Check(SymbolFor(row => row.HasThumbnail).IsVisible && !new History(directory).Options.HideTypeIcons,
            "Re-enabling type icons restores the rendered icon and saves the choice");
        picker.Query.SelectedText = "#38";
        picker.UpdateLayout();
        Check(picker.SearchPanel.ActualHeight == 0 && picker.Selected?.Title == "#38796B" &&
            ((Row)picker.Results.SelectedItem).Swatch == null, "Hidden search filters while swatches are disabled");
        if (picker.IsPreviewOpen) controller.Preview();
        controller.Preview();
        Check(picker.IsPreviewOpen && picker.PreviewPane.Width == 450 && picker.IsVisible,
            "Manual preview opens alongside the active picker at the preferred width");
        picker.Query.Clear();
        picker.Results.SelectedItem = picker.Results.Items.Cast<Row>().Single(item => item.Entry.Id == original.Id);
        picker.UpdateLayout();
        var metadata = Find<TextBlock>(picker.PreviewBody, block => block.Text.Contains("150 × 300"));
        Check(metadata != null && metadata.Text.Contains("bytes") && metadata.Text.Contains("Number of copies") && metadata.Text.Contains("test"),
            "Preview follows selection and displays original dimensions, byte size, source and copy statistics");
        picker.PreviewPane.Width = 375;
        picker.PreviewGrip.RaiseEvent(new System.Windows.Controls.Primitives.DragCompletedEventArgs(0, 0, false) {
            RoutedEvent = System.Windows.Controls.Primitives.Thumb.DragCompletedEvent });
        controller.Preview();
        Check(!picker.IsPreviewOpen && picker.IsVisible && history.Options.PaneWidth == 375,
            "Closing the attached preview keeps the list active and its resized width is saved");
        var restored = new History(directory);
        Check(restored.Options.ThumbnailHeight == 200 && restored.Options.PaneWidth == 375 &&
            restored.Options.SearchField == SearchFieldMode.Hidden && restored.Options.Highlight == MatchStyle.Underline &&
            restored.Options.RecentInTray && restored.Options.TrayIcon == TrayIconStyle.Paperclip &&
            restored.Options.Opening.ToString() == "" && restored.Options.Pinning.ToString() == "" &&
            restored.Load(original).Parts[ClipFormat.Png].SequenceEqual(image.Parts[ClipFormat.Png]),
            "Appearance and disabled shortcuts survive restart with identical PNG payload");
        Check(Search.HighlightRanges("hello world", "w.r", SearchMode.Regex).Single() == (6, 3) &&
            Search.HighlightRanges("window", "wndow", SearchMode.Fuzzy).SequenceEqual(new[] { (0, 1), (2, 4) }),
            "Regex and fuzzy highlighting use the visible match ranges");
    }
}
