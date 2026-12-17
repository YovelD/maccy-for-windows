using System;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media.Imaging;
using ClipboardItem = Maccy.Windows.Clip;

namespace Maccy.Windows;

public partial class SmartPasteWindow : Window
{
    private readonly Clip source;
    private readonly string ocr;
    private readonly SmartAction[] actions;
    private readonly TransferFiles transfers;
    private int revision;
    private string text;
    private BitmapSource picture;
    private byte[] jpeg;
    internal Clip Result { get; private set; }
    internal bool Paste { get; private set; }
    private SmartAction Current => actions[Actions.SelectedIndex];

    internal SmartPasteWindow(Clip source, string ocr, Preferences options, TransferFiles transfers)
    {
        this.source = source;
        this.ocr = ocr;
        this.transfers = transfers;
        InitializeComponent();
        Resources.MergedDictionaries.Add(PickerColors.Palette(PickerColors.Resolve(options.Theme), SystemParameters.HighContrast));
        L.Translate(this);
        var list = SmartActions.For(source, ocr).ToArray();
        actions = list.Select(a => a.action).ToArray();
        Actions.ItemsSource = list.Select(a => L.T(a.label)).ToList();
        var primary = options.PasteByDefault ? PasteButton : CopyButton;
        primary.IsDefault = true;
        primary.Background = (System.Windows.Media.Brush)FindResource("Accent");
        primary.Foreground = (System.Windows.Media.Brush)FindResource("OnAccent");
        Reveal.Visibility = options.PresentationMode ? Visibility.Visible : Visibility.Collapsed;
        ResultPanel.Visibility = options.PresentationMode ? Visibility.Collapsed : Visibility.Visible;
        Loaded += (_, _) => {
            Actions.SelectedIndex = 0;
            ((ListBoxItem)Actions.ItemContainerGenerator.ContainerFromIndex(0))?.Focus();
        };
        Closed += (_, _) => revision++;
        PreviewKeyDown += (_, e) => {
            if (e.Key == Key.System && e.SystemKey == Key.Enter && CopyButton.IsEnabled)
            {
                Finish(options.PasteByDefault ? CopyButton : PasteButton, e);
                e.Handled = true;
            }
        };
    }

    private void RevealPreview(object sender, RoutedEventArgs e)
    {
        Reveal.Visibility = Visibility.Collapsed;
        ResultPanel.Visibility = Visibility.Visible;
    }

    private static bool Recoverable(Exception ex) => ex is IOException or UnauthorizedAccessException or NotSupportedException
        or InvalidOperationException or ArgumentException or FormatException or COMException or JsonException or ZXing.WriterException
        or DllNotFoundException or BadImageFormatException or TypeInitializationException;

    private void Report(Exception ex) => Status.Text = ex switch {
        JsonException => L.T("Invalid JSON."),
        InvalidOperationException => ex.Message,
        _ => L.T("Could not complete this action.")
    };

    private async void ActionChanged(object sender, SelectionChangedEventArgs args)
    {
        int request = ++revision;
        CopyButton.IsEnabled = PasteButton.IsEnabled = false;
        Export.Visibility = Visibility.Collapsed;
        TextPreview.Text = text = null;
        PicturePreview.Source = picture = null;
        jpeg = null;
        Status.Text = "";
        if (Actions.SelectedIndex < 0) return;
        try
        {
            var action = Current;
            string result = null;
            BitmapSource image = null;
            byte[] compressed = null;
            if (action == SmartAction.Ocr) result = ocr;
            else if (source.Kind == "Image")
            {
                Status.Text = L.T("Processing…");
                // Coalesce arrow-key repeats before decoding a large capture.
                await Task.Delay(80);
                if (revision != request) return;
                await Task.Run(() => {
                    var original = source.ImagePreview(action == SmartAction.Scan ? 2400 : int.MaxValue);
                    if (original == null) throw new InvalidOperationException(L.T("Could not decode this image."));
                    switch (action)
                    {
                        case SmartAction.Scan: result = SmartActions.ReadQr(original); break;
                        case SmartAction.Base64: result = Convert.ToBase64String(SmartActions.Encode(original, ".png")); break;
                        case SmartAction.Jpeg:
                            compressed = SmartActions.Encode(original, ".jpg");
                            var encoded = new Clip();
                            encoded.Parts[ClipFormat.Jpeg] = compressed;
                            image = encoded.ImagePreview(int.MaxValue);
                            break;
                        case SmartAction.Half:
                            image = new TransformedBitmap(original, new System.Windows.Media.ScaleTransform(.5, .5));
                            image.Freeze();
                            break;
                        default: image = original; break;
                    }
                });
            }
            else if (action == SmartAction.Qr) image = SmartActions.GenerateQr(source.PreviewText());
            else result = SmartActions.Transform(action, source.PreviewText());
            if (revision != request) return;
            text = result;
            picture = image;
            jpeg = compressed;
            TextPreview.Visibility = image == null ? Visibility.Visible : Visibility.Collapsed;
            TextPreview.Text = result?.Length > 4000 ? result.Substring(0, 4000) + "…" : result;
            PicturePreview.Source = image;
            Export.Visibility = image == null ? Visibility.Collapsed : Visibility.Visible;
            Status.Text = image != null ? $"{image.PixelWidth} × {image.PixelHeight}" +
                (jpeg == null ? "" : " · " + string.Format(L.T("{0:N0} bytes"), jpeg.Length)) :
                action == SmartAction.TextFile ? L.T("Temporary file · Paste within 2 minutes.") :
                result?.Length > 4000 ? L.T("Preview shortened. The full result will be copied.") : "";
            CopyButton.IsEnabled = PasteButton.IsEnabled = image != null || !string.IsNullOrEmpty(result);
        }
        catch (Exception ex) when (Recoverable(ex)) { if (revision == request) Report(ex); }
    }

    private void Finish(object sender, RoutedEventArgs args)
    {
        try
        {
            Paste = sender == PasteButton;
            Result = (picture != null ? SmartActions.ImageClip(picture, jpeg) :
                Current == SmartAction.TextFile ? ClipboardItem.FromFile(transfers.Create(Encoding.UTF8.GetBytes(text), ".txt")) :
                ClipboardItem.FromText(text)).InheritPrivacy(source);
            DialogResult = true;
        }
        catch (Exception ex) when (Recoverable(ex)) { Report(ex); }
    }

    private async void ExportImage(object sender, RoutedEventArgs e)
    {
        var save = new Microsoft.Win32.SaveFileDialog {
            Filter = "PNG|*.png|JPEG|*.jpg;*.jpeg|WebP|*.webp", FilterIndex = jpeg == null ? 1 : 2,
            FileName = "Maccy-" + DateTime.Now.ToString("yyyyMMdd-HHmmss")
        };
        if (save.ShowDialog(this) != true) return;
        var image = picture;
        var compressed = jpeg;
        int request = revision;
        Export.IsEnabled = false;
        try
        {
            var extension = Path.GetExtension(save.FileName).ToLowerInvariant();
            await Task.Run(() => {
                var bytes = compressed != null && extension is ".jpg" or ".jpeg" ? compressed : SmartActions.Encode(image, extension);
                File.WriteAllBytes(save.FileName, bytes);
            });
            if (request == revision) Status.Text = L.T("Image saved.");
        }
        catch (Exception ex) when (Recoverable(ex)) { Report(ex); }
        finally { Export.IsEnabled = true; }
    }
}
