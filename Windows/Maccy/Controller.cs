using System;
using System.ComponentModel;
using System.Collections.Generic;
using Icon = System.Drawing.Icon;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Threading;
using Forms = System.Windows.Forms;

namespace Maccy.Windows;

internal sealed class Controller : IDisposable
{
    internal History History { get; }
    private readonly Application application;
    private readonly Picker picker;
    private readonly StartupRegistration startup;
    private readonly ReleaseChecker releases;
    private readonly DispatcherTimer updateTimer = new() { Interval = TimeSpan.FromDays(1) };
    private bool checkingUpdates;
    private readonly HwndSource source;
    private readonly Forms.NotifyIcon tray;
    private readonly Forms.ContextMenuStrip trayMenu = new();
    private readonly Icon icon;
    private readonly DispatcherTimer captureTimer = new();
    private uint seenSequence;
    private bool skipNext, listening, choosing, disposed;
    private int captureAttempts, hotkeyId;
    private IntPtr target;
    private IntPtr targetControl;
    private Window dialog;
    private readonly HashSet<Guid> ocrAttempted = new();
    private bool indexing;
    private PasteShortcut stackShortcut;
    private Queue<Guid> stack;
    private bool stackPlain;
    private uint stackSequence;
    private readonly SemaphoreSlim pasteTurn = new(1, 1);

    internal Controller(Application application, History history, StartupRegistration startup = null, ReleaseChecker releases = null)
    {
        this.application = application;
        History = history;
        this.startup = startup ?? new StartupRegistration();
        this.releases = releases ?? new ReleaseChecker();
        L.Language = history.Options.Language;
        picker = new Picker(this);
        source = HwndSource.FromHwnd(picker.Handle);
        source.AddHook(Receive);
        seenSequence = WindowsClipboard.GetClipboardSequenceNumber();
        listening = Desktop.AddClipboardFormatListener(source.Handle);
        if (!listening) throw new Win32Exception();
        captureTimer.Interval = TimeSpan.FromMilliseconds(35);
        captureTimer.Tick += (_, _) => Capture();
        icon = Icon.ExtractAssociatedIcon(Assembly.GetExecutingAssembly().Location);
        tray = new Forms.NotifyIcon { Icon = icon, Text = "Maccy", ContextMenuStrip = trayMenu, Visible = true };
        tray.MouseClick += (_, e) => { if (e.Button == Forms.MouseButtons.Left) Open(); };
        trayMenu.Opening += (_, _) => BuildTrayMenu();
        application.DispatcherUnhandledException += OnError;
        if (Desktop.RegisterHotKey(source.Handle, 1, 0x4000u | (uint)history.Options.Opening.Modifiers, (uint)history.Options.Hotkey)) hotkeyId = 1;
        else Notice("The opening shortcut is in use. Choose another in Preferences.");
        updateTimer.Tick += (_, _) => CheckForUpdates();
        if (history.Options.AutoUpdate) { updateTimer.Start(); application.Dispatcher.BeginInvoke(new Action(CheckForUpdates)); }
        application.Dispatcher.BeginInvoke(new Action(IndexImages), DispatcherPriority.Background);
    }

    private async void CheckForUpdates()
    {
        if (checkingUpdates || disposed || !History.Options.AutoUpdate) return;
        var repo = ReleaseChecker.RepositoryFor(History.Options.UpdateRepository);
        checkingUpdates = true;
        try
        {
            var result = await releases.Latest(repo);
            if (!disposed && History.Options.AutoUpdate && repo == ReleaseChecker.RepositoryFor(History.Options.UpdateRepository) && result.version > ReleaseChecker.Installed)
                Notice(string.Format(L.T("Version {0} is available."), result.version.ToString(3)));
        }
        catch (Exception ex) when (ex is System.Net.Http.HttpRequestException || ex is TaskCanceledException ||
            ex is IOException || ex is ArgumentException || ex is System.Runtime.Serialization.SerializationException) { }
        finally { checkingUpdates = false; }
    }

    private void OnError(object sender, DispatcherUnhandledExceptionEventArgs args)
    {
        if (args.Exception is IOException || args.Exception is UnauthorizedAccessException ||
            args.Exception is System.Security.Cryptography.CryptographicException || args.Exception is Win32Exception)
        {
            args.Handled = true;
            Notice(L.T("Maccy could not finish that operation. ") + args.Exception.Message);
        }
    }

    private IntPtr Receive(IntPtr handle, int message, IntPtr wParam, IntPtr lParam, ref bool handled)
    {
        if (message == Desktop.HotkeyMessage && wParam.ToInt32() == hotkeyId)
        {
            application.Dispatcher.BeginInvoke(new Action(() => { if (picker.IsVisible) Dismiss(); else Open(); }));
            handled = true;
        }
        else if (message == Desktop.ClipboardMessage)
        {
            captureAttempts = 0;
            captureTimer.Stop();
            // Defer reading until the source has released the clipboard.
            captureTimer.Start();
        }
        else if (message == 0x0112 && (wParam.ToInt64() & 0xFFF0) == 0xF060) // WM_SYSCOMMAND / SC_CLOSE (Alt+F4)
        {
            Dismiss();
            handled = true;
        }
        return IntPtr.Zero;
    }

    private void Capture()
    {
        captureTimer.Stop();
        uint current = WindowsClipboard.GetClipboardSequenceNumber();
        if (current == seenSequence) return;
        if (stack != null)
        {
            if (WindowsClipboard.IsCurrent(stackSequence)) { seenSequence = current; return; }
            CancelStack();
        }
        if (History.Options.Paused || skipNext)
        {
            seenSequence = current;
            skipNext = false;
            return;
        }
        try
        {
            var clip = WindowsClipboard.Capture(source.Handle, History.Options, out string name, out seenSequence);
            if (clip == null) return;
            History.Add(clip, name);
            Refresh();
            if (clip.HasImage) IndexImages();
        }
        catch (ClipboardBusyException)
        {
            if (++captureAttempts < 20) captureTimer.Start();
            else Notice("Another app kept the clipboard busy. This copy was skipped.");
        }
    }

    private async void IndexImages()
    {
        if (indexing || disposed) return;
        indexing = true;
        try
        {
            ocrAttempted.IntersectWith(History.Items.Select(item => item.StoredId));
            while (!disposed)
            {
                var entry = History.Items.FirstOrDefault(item => item.Thumbnail != null && item.RecognizedText == null
                    && !ocrAttempted.Contains(item.StoredId));
                if (entry == null) break;
                ocrAttempted.Add(entry.StoredId);
                try
                {
                    var text = await Task.Run(() => ImageOcr.Recognize(History.Load(entry)));
                    if (disposed) return;
                    History.SetRecognizedText(entry, text);
                    Refresh();
                }
                catch (Exception ex) when (ex is IOException || ex is System.Runtime.InteropServices.COMException ||
                    ex is ArgumentException || ex is NotSupportedException || ex is UnauthorizedAccessException)
                { /* Keep the original image available and retry on the next launch. */ }
            }
        }
        finally { indexing = false; }
    }

    private void Notice(string message) => tray.ShowBalloonTip(3500, "Maccy", L.T(message), Forms.ToolTipIcon.Info);
    private void Refresh() { if (picker.IsVisible) picker.Refresh(picker.Selected?.Id); }
    private void BuildTrayMenu()
    {
        foreach (var item in trayMenu.Items.Cast<Forms.ToolStripItem>().ToArray())
            item.Dispose();
        trayMenu.Items.Add(L.T("Open history"), null, (_, _) => Open());
        if (stack != null) trayMenu.Items.Add(string.Format(L.T("Cancel paste stack ({0} remaining)"), stack.Count), null, (_, _) => CancelStack());
        var pause = (Forms.ToolStripMenuItem)trayMenu.Items.Add(L.T("Pause capture"), null, (_, _) =>
        {
            var options = History.Options.Copy();
            options.Paused = !options.Paused;
            History.Configure(options);
            seenSequence = WindowsClipboard.GetClipboardSequenceNumber();
            skipNext = false;
            Refresh();
        });
        pause.Checked = History.Options.Paused;
        var skip = (Forms.ToolStripMenuItem)trayMenu.Items.Add(L.T("Ignore next copy"), null, (_, _) => skipNext = !skipNext);
        skip.Checked = skipNext;
        skip.Enabled = !pause.Checked;
        trayMenu.Items.Add(L.T("Preferences…"), null, (_, _) => Settings());
        trayMenu.Items.Add(L.T("Quit Maccy"), null, (_, _) => application.Shutdown());
    }

    internal void Open()
    {
        if (disposed || choosing) return;
        if (dialog != null) { dialog.Activate(); return; }
        CancelStack();
        if (!picker.IsVisible)
        {
            target = Desktop.ForegroundDestination();
            targetControl = Desktop.FocusedControl(target);
        }
        picker.Present(target);
    }
    internal void Dismiss()
    {
        if (target != IntPtr.Zero && Desktop.IsWindow(target)) Desktop.SetForegroundWindow(target);
        picker.Hide();
    }

    internal async void Choose(Entry entry, ModifierKeys modifiers)
        => await ChooseEntries(entry == null ? Array.Empty<Entry>() : new[] { entry }, modifiers);

    internal async Task ChooseEntries(IReadOnlyList<Entry> entries, ModifierKeys modifiers)
    {
        if (entries.Count == 0 || choosing) return;
        var entry = entries[0];
        choosing = true;
        try
        {
            bool alt = modifiers.HasFlag(ModifierKeys.Alt), shift = modifiers.HasFlag(ModifierKeys.Shift);
            bool paste = alt ? !History.Options.PasteByDefault : History.Options.PasteByDefault;
            if (alt && shift) paste = true;
            bool plain = (paste || entries.Count > 1) && (History.Options.PlainByDefault ^ shift);
            var clip = History.Load(entry);
            uint restored;
            for (int attempt = 0; ; attempt++)
            {
                if (!picker.IsVisible) return;
                try { restored = WindowsClipboard.Restore(source.Handle, clip, plain); break; }
                catch (ClipboardBusyException) when (attempt < 9) { await System.Threading.Tasks.Task.Delay(35); }
            }
            seenSequence = restored;
            var destination = target;
            if (entries.Count > 1)
            {
                stackShortcut = new PasteShortcut(application.Dispatcher, () => pasteTurn.CurrentCount == 0,
                    (window, replay) => AdvanceStack(window, replay));
                stack = new Queue<Guid>(entries.Select(item => item.Id));
                stackPlain = plain;
                stackSequence = restored;
            }
            Dismiss();
            if (stack != null)
            {
                if (paste) await AdvanceStack(destination, true, targetControl);
                return;
            }
            if (paste && !await Desktop.Paste(destination, restored, previousFocus: targetControl))
                Notice("Item copied. Press Ctrl+V in the destination app to paste.");
            History.Used(entry);
        }
        catch (ClipboardBusyException) { Notice("The clipboard is busy. Select the item again to retry."); }
        catch (ClipboardChangedException) { Notice("Another app changed the clipboard. Select the item again to retry."); }
        finally { choosing = false; }
    }

    private async Task AdvanceStack(IntPtr destination, bool replay, IntPtr previousFocus = default)
    {
        var pending = stack;
        if (pending == null) return;
        await pasteTurn.WaitAsync();
        try
        {
            if (pending != stack || destination == IntPtr.Zero) return;
            if (!WindowsClipboard.IsCurrent(stackSequence))
            {
                CancelStack();
                if (replay) await Desktop.Paste(destination, WindowsClipboard.GetClipboardSequenceNumber(), true);
                return;
            }
            if (replay && !await Desktop.Paste(destination, stackSequence, true, previousFocus))
            {
                if (pending == stack) Notice("The paste could not reach the destination. Focus it and press Ctrl+V to retry.");
                return;
            }
            // Let the destination read the current item before staging the next one.
            await Task.Delay(120);
            if (pending != stack) return;
            var used = pending.Dequeue();
            var entry = History.Items.FirstOrDefault(item => item.Id == used);
            if (entry != null) History.Used(entry);
            if (pending.Count == 0) { CancelStack(); return; }
            var next = History.Items.FirstOrDefault(item => item.Id == pending.Peek());
            if (next == null) { CancelStack(); return; }
            var clip = History.Load(next);
            for (int attempt = 0; ; attempt++)
            {
                if (stack != pending) return;
                try { stackSequence = WindowsClipboard.Restore(source.Handle, clip, stackPlain, stackSequence); break; }
                catch (ClipboardBusyException) when (attempt < 19) { await Task.Delay(25); }
            }
            seenSequence = stackSequence;
        }
        catch (ClipboardChangedException) { CancelStack(); }
        catch (ClipboardBusyException) { CancelStack(); Notice("The clipboard stayed busy. Reopen history to select the remaining items."); }
        finally { pasteTurn.Release(); }
    }

    private void CancelStack()
    {
        stackShortcut?.Dispose();
        stackShortcut = null;
        stack = null;
    }

    internal async Task<object> Command(string command)
    {
        var parts = command.Split(' ');
        if (parts.Length > 2) throw new ArgumentException("Invalid command.");
        string action = parts[0], selector = parts.Length == 2 ? parts[1] : null;
        if (action == "clear" && (selector == null || selector == "--all"))
        {
            ClearHistory(selector == "--all");
            return true;
        }
        var pins = History.Items.Where(item => item.Pin != null);
        var recent = History.Sort(History.Items.Where(item => item.Pin == null), History.Options.Sort);
        var items = History.Options.PinsAtBottom ? recent.Concat(pins) : pins.Concat(recent);
        Entry entry;
        if (action == "get" && (selector == null || selector == "selected"))
            entry = picker.IsVisible ? picker.Selected : selector == null ? items.FirstOrDefault() : null;
        else if (Guid.TryParse(selector, out var id)) entry = items.FirstOrDefault(item => item.Id == id);
        else if (int.TryParse(selector, out int index) && index >= 1) entry = items.Skip(index - 1).FirstOrDefault();
        else throw new ArgumentException("Expected a one-based item number or ID.");
        if (entry == null) throw new ArgumentException("Item not found.");
        if (action == "delete") { History.Delete(entry); Refresh(); return true; }
        var clip = History.Load(entry);
        if (action == "get") return new { id = entry.Id, title = entry.Title, kind = entry.Kind, pin = entry.Pin,
            text = clip.PlainText ?? (clip.Kind == "Rich text" ? clip.PreviewText() : null),
            files = clip.Parts.ContainsKey(ClipFormat.Files) ? clip.PreviewText().Split('\n') : null,
            formats = clip.Parts.Where(pair => pair.Key != ClipFormat.LocalOnly)
                .ToDictionary(pair => pair.Key.ToString(), pair => Convert.ToBase64String(pair.Value)) };
        if (action != "select") throw new ArgumentException("Unknown command.");
        if (choosing || dialog != null) throw new InvalidOperationException("Maccy is busy.");
        choosing = true;
        try
        {
            CancelStack();
            var destination = picker.IsVisible ? target : Desktop.ForegroundDestination();
            var focus = picker.IsVisible ? targetControl : Desktop.FocusedControl(destination);
            seenSequence = WindowsClipboard.Restore(source.Handle, clip, History.Options.PasteByDefault && History.Options.PlainByDefault);
            if (picker.IsVisible) Dismiss();
            bool pasted = History.Options.PasteByDefault && await Desktop.Paste(destination, seenSequence, previousFocus: focus);
            History.Used(entry);
            return new { id = entry.Id, pasted };
        }
        finally { choosing = false; }
    }

    internal void EditPin()
    {
        var entry = picker.Selected;
        if (entry?.Pin == null || dialog != null) return;
        var editor = new PinEditor(History, entry) { Owner = picker, WindowStartupLocation = WindowStartupLocation.CenterOwner };
        picker.Confirming = true;
        dialog = editor;
        try { editor.ShowDialog(); }
        finally { dialog = null; picker.Confirming = false; }
        picker.AfterEditing(entry.Id);
    }

    internal void MovePin(int direction)
    {
        var entry = picker.Selected;
        if (entry?.Pin == null) return;
        History.MovePin(entry.Id, direction);
        picker.Refresh(entry.Id);
    }

    internal void Pin()
    {
        var entry = picker.Selected;
        if (entry == null) return;
        History.TogglePin(entry);
        picker.Refresh(entry.Id);
    }
    internal void Delete()
    {
        if (picker.Selected == null) return;
        History.Delete(picker.Selected);
        Refresh();
    }
    internal void Clear(bool includePins)
    {
        string prompt = includePins ? "Clear all clipboard history, including pinned items?" : "Clear all unpinned clipboard history?";
        picker.Confirming = true;
        try
        {
            if (MessageBox.Show(picker, L.T(prompt), "Maccy", MessageBoxButton.OKCancel, MessageBoxImage.Question,
                MessageBoxResult.Cancel) == MessageBoxResult.OK) ClearHistory(includePins);
        }
        finally { picker.Confirming = false; }
        picker.Refresh(null);
    }

    internal void ClearHistory(bool includePins)
    {
        CancelStack();
        History.Clear(includePins);
        if (History.Options.ClearClipboard)
        {
            for (int attempt = 0; ; attempt++)
                try { WindowsClipboard.Clear(source.IsDisposed ? IntPtr.Zero : source.Handle); break; }
                catch (ClipboardBusyException) when (attempt < 10) { Thread.Sleep(20); }
        }
        Refresh();
    }

    internal void Quit() => application.Shutdown();

    internal void Settings()
    {
        if (dialog != null) { dialog.Activate(); return; }
        var settings = new PreferencesWindow(History.Options, ApplySettings, startup, releases);
        ShowDialog(settings);
    }
    private string ApplySettings(Preferences options)
    {
        bool change = hotkeyId == 0 || options.Opening.ToString() != History.Options.Opening.ToString();
        int nextId = hotkeyId == 1 ? 2 : 1;
        if (change && !Desktop.RegisterHotKey(source.Handle, nextId, 0x4000u | (uint)options.Opening.Modifiers, (uint)options.Hotkey))
            return L.T("That shortcut is already in use.");
        try { History.Configure(options); }
        catch
        {
            if (change) Desktop.UnregisterHotKey(source.Handle, nextId);
            throw;
        }
        if (change)
        {
            if (hotkeyId != 0) Desktop.UnregisterHotKey(source.Handle, hotkeyId);
            hotkeyId = nextId;
        }
        bool checkNow = options.AutoUpdate && !updateTimer.IsEnabled;
        updateTimer.IsEnabled = options.AutoUpdate;
        if (checkNow) CheckForUpdates();
        L.Language = options.Language;
        picker.UpdateLabels();
        Refresh();
        return null;
    }
    internal void Preview()
    {
        var entry = picker.Selected;
        if (entry == null || dialog != null) return;
        var preview = new Window { Title = "Maccy · " + L.T(entry.Kind), Width = 480, Height = 350, Content = PreviewContent(entry) };
        System.Windows.Automation.AutomationProperties.SetAutomationId(preview, "ItemPreview");
        preview.PreviewKeyDown += (_, e) => { if (e.Key == Key.Escape || History.Options.Previewing.Matches(e.Key == Key.System ? e.SystemKey : e.Key, Keyboard.Modifiers)) preview.Close(); };
        ShowDialog(preview);
    }
    internal FrameworkElement PreviewContent(Entry entry)
    {
        var clip = History.Load(entry);
        var picture = clip.ImagePreview(1000);
        FrameworkElement content = picture != null ? new Image { Source = picture, Stretch = System.Windows.Media.Stretch.Uniform }
            : new TextBox { Text = clip.PreviewText(), IsReadOnly = true, TextWrapping = TextWrapping.Wrap, Padding = new Thickness(12),
                VerticalScrollBarVisibility = ScrollBarVisibility.Auto, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
        if (picture != null && !string.IsNullOrEmpty(entry.RecognizedText))
        {
            var tabs = new TabControl();
            tabs.Items.Add(new TabItem { Header = "Image", Content = content });
            tabs.Items.Add(new TabItem { Header = L.T("Recognized text"), Content = new TextBox { Text = entry.RecognizedText,
                IsReadOnly = true, TextWrapping = TextWrapping.Wrap, VerticalScrollBarVisibility = ScrollBarVisibility.Auto } });
            return tabs;
        }
        return content;
    }
    private void ShowDialog(Window window)
    {
        picker.Hide();
        dialog = window;
        window.WindowStartupLocation = WindowStartupLocation.CenterScreen;
        window.ContentRendered += (_, _) => { window.Activate(); window.MoveFocus(new TraversalRequest(FocusNavigationDirection.First)); };
        try { window.ShowDialog(); }
        finally { dialog = null; }
    }

    public void Dispose()
    {
        if (disposed) return;
        disposed = true;
        CancelStack();
        application.DispatcherUnhandledException -= OnError;
        captureTimer.Stop();
        updateTimer.Stop();
        if (!source.IsDisposed)
        {
            if (hotkeyId != 0) Desktop.UnregisterHotKey(source.Handle, hotkeyId);
            if (listening) Desktop.RemoveClipboardFormatListener(source.Handle);
            source.RemoveHook(Receive);
        }
        tray.Dispose();
        trayMenu.Dispose();
        icon?.Dispose();
    }
}
