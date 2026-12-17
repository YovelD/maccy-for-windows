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
    private readonly ClipboardOutput output;
    private readonly Action<string> notify;
    private readonly DispatcherTimer updateTimer = new() { Interval = TimeSpan.FromDays(1) };
    private bool checkingUpdates;
    private readonly HwndSource source;
    private readonly Forms.NotifyIcon tray;
    private readonly Forms.ContextMenuStrip trayMenu = new();
    private readonly Icon icon;
    private Icon alternateIcon;
    private readonly DispatcherTimer captureTimer = new();
    private readonly DispatcherTimer maintenance = new() { Interval = TimeSpan.FromSeconds(30) };
    internal TransferFiles Transfers => History.Transfers;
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
    private Dictionary<Guid, Clip> stackTemplates;
    private bool stackPlain;
    private uint stackSequence;
    private readonly SemaphoreSlim pasteTurn = new(1, 1);

    internal Controller(Application application, History history, StartupRegistration startup = null, ReleaseChecker releases = null,
        ClipboardOutput output = null, Action<string> notify = null)
    {
        this.application = application;
        History = history;
        this.startup = startup ?? new StartupRegistration();
        this.releases = releases ?? new ReleaseChecker();
        this.output = output ?? new ClipboardOutput();
        L.Language = history.Options.Language;
        picker = new Picker(this);
        source = HwndSource.FromHwnd(picker.Handle);
        source.AddHook(Receive);
        picker.MouseEnter += (_, _) =>
        {
            // On cross-process clicks the previous window can already be
            // deactivating when WM_MOUSEACTIVATE arrives.
            if (picker.KeepOpen && !picker.IsActive && !choosing && dialog == null && !picker.Confirming)
                RememberForeground();
        };
        seenSequence = WindowsClipboard.GetClipboardSequenceNumber();
        listening = Desktop.AddClipboardFormatListener(source.Handle);
        if (!listening) throw new Win32Exception();
        captureTimer.Interval = TimeSpan.FromMilliseconds(35);
        captureTimer.Tick += (_, _) => Capture();
        Transfers.Clean();
        maintenance.Tick += (_, _) => { Transfers.Clean(); ExpireHistory(); };
        maintenance.Start();
        icon = Icon.ExtractAssociatedIcon(Assembly.GetExecutingAssembly().Location);
        tray = new Forms.NotifyIcon { Icon = icon, Text = "Maccy", ContextMenuStrip = trayMenu, Visible = true };
        this.notify = notify ?? (text => tray.ShowBalloonTip(3500, "Maccy", text, Forms.ToolTipIcon.Info));
        UpdateTrayAppearance();
        Microsoft.Win32.SystemEvents.UserPreferenceChanged += SystemAppearanceChanged;
        tray.MouseClick += (_, e) => {
            if (e.Button != Forms.MouseButtons.Left) return;
            if (Forms.Control.ModifierKeys == (Forms.Keys.Alt | Forms.Keys.Shift)) skipNext = !History.Options.Paused && !skipNext;
            else if (Forms.Control.ModifierKeys == Forms.Keys.Alt) SetPaused(!History.Options.Paused);
            else Open();
        };
        trayMenu.Opening += (_, _) => BuildTrayMenu();
        application.DispatcherUnhandledException += OnError;
        if (history.Options.Hotkey != 0)
        {
            if (Desktop.RegisterHotKey(source.Handle, 1, 0x4000u | (uint)history.Options.Opening.Modifiers, (uint)history.Options.Hotkey)) hotkeyId = 1;
            else Notice("The opening shortcut is in use. Choose another in Preferences.");
        }
        updateTimer.Tick += (_, _) => CheckForUpdates();
        if (!Instance.IsPackaged && history.Options.AutoUpdate) { updateTimer.Start(); application.Dispatcher.BeginInvoke(new Action(CheckForUpdates)); }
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
        if (message == Desktop.HotkeyMessage && hotkeyId != 0 && wParam.ToInt32() == hotkeyId)
        {
            if (dialog is not PreferencesWindow settings || !settings.RecordActiveHotkey(History.Options.Opening))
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
        else if (message == Desktop.MouseActivate || message == Desktop.Activate)
        {
            if (picker.IsVisible && picker.KeepOpen && dialog == null && !picker.Confirming)
            {
                if (message == Desktop.MouseActivate)
                {
                    var foreground = output.ForegroundWindow();
                    if (!choosing && foreground != IntPtr.Zero) RememberDestination(Desktop.Destination(foreground));
                    const int clientLeftClick = (0x0201 << 16) | 1; // WM_LBUTTONDOWN, HTCLIENT
                    // If the editor has already lost activation, MA_NOACTIVATE can
                    // leave both windows inactive. Accept the click normally instead.
                    if (foreground != IntPtr.Zero && foreground == target &&
                        lParam.ToInt64() == clientLeftClick && picker.IsSelectionAt(Forms.Cursor.Position))
                    {
                        handled = true;
                        return (IntPtr)3; // MA_NOACTIVATE
                    }
                }
                else if (!choosing && (wParam.ToInt64() & 0xffff) != 0 && lParam != IntPtr.Zero && lParam != target)
                    RememberDestination(Desktop.Destination(lParam));
            }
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
            var clip = WindowsClipboard.Capture(source.Handle, History.Options, out string name, out seenSequence, out string sourcePath);
            if (clip == null) return;
            History.Add(clip, name, sourcePath);
            Feedback(true);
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

    private void Feedback(bool capture, string message = null)
    {
        if (capture ? History.Options.NotifyOnCapture : History.Options.NotifyOnSelection)
            Notice(message ?? (capture ? "Added to clipboard history" : "Copied from history"));
        if (History.Options.PlayFeedbackSound) System.Media.SystemSounds.Asterisk.Play();
    }

    internal void Notice(string message) => notify(L.T(message));
    private void SystemAppearanceChanged(object sender, Microsoft.Win32.UserPreferenceChangedEventArgs args) =>
        application.Dispatcher.BeginInvoke(new Action(() => {
            if (disposed) return;
            UpdateTrayAppearance();
            picker.UpdateTheme();
        }));

    private void UpdateTrayAppearance()
    {
        var next = Appearance.TrayIcon(History.Options.TrayIcon);
        tray.Icon = next ?? icon;
        alternateIcon?.Dispose();
        alternateIcon = next;
        tray.Visible = !History.Options.HideTray;
        UpdateTrayText();
    }

    private void UpdateTrayText()
    {
        string title = History.Options.RecentInTray && !History.Options.PresentationMode ? History.Items.Where(item => item.Pin == null)
            .OrderByDescending(item => item.Last).FirstOrDefault()?.Title : null;
        string tip = string.IsNullOrWhiteSpace(title) ? "Maccy" : "Maccy · " + title.Replace('\r', ' ').Replace('\n', ' ');
        tray.Text = tip.Length <= 63 ? tip : tip.Substring(0, char.IsHighSurrogate(tip[62]) ? 62 : 63);
    }

    private void Refresh() { UpdateTrayText(); if (picker.IsVisible) picker.Refresh(picker.Selected?.Id); }
    private void ExpireHistory()
    {
        if (!History.Expire()) return;
        if (stack != null && stack.Except(History.Items.Select(item => item.Id)).Any()) CancelStack();
        Refresh();
    }

    internal void TogglePresentation()
    {
        var options = History.Options.Copy();
        options.PresentationMode = !options.PresentationMode;
        History.Configure(options);
        Refresh();
    }

    private void BuildTrayMenu()
    {
        foreach (var item in trayMenu.Items.Cast<Forms.ToolStripItem>().ToArray())
            item.Dispose();
        trayMenu.Items.Add(L.T("Open history"), null, (_, _) => Open());
        if (stack != null) trayMenu.Items.Add(string.Format(L.T("Cancel paste stack ({0} remaining)"), stack.Count), null, (_, _) => CancelStack());
        var pause = (Forms.ToolStripMenuItem)trayMenu.Items.Add(L.T("Pause capture"), null, (_, _) => SetPaused(!History.Options.Paused));
        pause.Checked = History.Options.Paused;
        var skip = (Forms.ToolStripMenuItem)trayMenu.Items.Add(L.T("Ignore next copy"), null, (_, _) => skipNext = !skipNext);
        skip.Checked = skipNext;
        skip.Enabled = !pause.Checked;
        var presentation = (Forms.ToolStripMenuItem)trayMenu.Items.Add(L.T("Presentation mode"), null, (_, _) => TogglePresentation());
        presentation.Checked = History.Options.PresentationMode;
        presentation.Enabled = dialog == null;
        trayMenu.Items.Add(L.T("Preferences…"), null, (_, _) => Settings());
        trayMenu.Items.Add(L.T("Quit Maccy"), null, (_, _) => application.Shutdown());
    }

    private void SetPaused(bool paused)
    {
        if (History.Options.Paused == paused) return;
        var options = History.Options.Copy();
        options.Paused = paused;
        History.Configure(options);
        ResetCaptureSequence();
        Refresh();
    }

    private void ResetCaptureSequence()
    {
        seenSequence = WindowsClipboard.GetClipboardSequenceNumber();
        skipNext = false;
    }

    private void RememberDestination(IntPtr window)
    {
        if (window == source.Handle) return;
        if (target != window) picker.SetDestination(window);
        target = window;
        targetControl = Desktop.FocusedControl(window);
    }

    private void RememberForeground()
    {
        var foreground = output.ForegroundWindow();
        if (foreground != IntPtr.Zero) RememberDestination(Desktop.Destination(foreground));
    }

    internal void Open()
    {
        if (disposed || choosing) return;
        if (dialog != null) { dialog.Activate(); return; }
        if (picker.IsVisible && picker.KeepOpen)
        {
            picker.Activate();
            picker.Query.Focus();
            return;
        }
        CancelStack();
        ExpireHistory();
        if (!picker.IsVisible)
        {
            target = output.ForegroundDestination();
            targetControl = Desktop.FocusedControl(target);
        }
        picker.Present(target, History.Options.Position == 3 ? Appearance.TrayBounds(tray) : null);
    }
    private void ReturnFocus(bool selection = false)
    {
        if (target == IntPtr.Zero || !Desktop.IsWindow(target)) return;
        var foreground = output.ForegroundWindow();
        if (foreground == source.Handle || (foreground == IntPtr.Zero && (picker.IsActive || (selection && picker.KeepOpen))))
            Desktop.SetForegroundWindow(target);
    }

    internal void Dismiss()
    {
        ReturnFocus();
        picker.Hide();
    }

    internal async void Choose(Entry entry, ModifierKeys modifiers)
        => await ChooseEntries(entry == null ? Array.Empty<Entry>() : new[] { entry }, modifiers);

    internal async void SmartPaste()
    {
        if (picker.Selected is Entry entry) await ChooseEntries(new[] { entry }, ModifierKeys.None, true);
    }

    // Collect all fields before changing the clipboard, even for later items in a paste stack.
    private Dictionary<Guid, Clip> ResolveTemplates(IReadOnlyList<Entry> entries)
    {
        var templates = entries.Where(item => item.IsTemplate).ToDictionary(item => item.Id, History.Load);
        var fields = templates.Values.SelectMany(clip => Templates.Fields(clip.PreviewText()))
            .Distinct().ToDictionary(name => name, _ => "");
        if (fields.Count > 12) { Notice("Use at most 12 fields at a time."); return null; }
        if (fields.Count > 0 && !ShowPickerDialog(Templates.Prompt(fields))) return null;
        var now = DateTime.Now;
        try { return templates.ToDictionary(pair => pair.Key, pair => Templates.Render(pair.Value, now, fields)); }
        catch (InvalidOperationException ex) { Notice(ex.Message); return null; }
    }

    internal async Task ChooseEntries(IReadOnlyList<Entry> entries, ModifierKeys modifiers, bool smart = false)
    {
        if (entries.Count == 0 || choosing || dialog != null) return;
        ExpireHistory();
        if (entries.Any(item => !History.Items.Contains(item))) return;
        var entry = entries[0];
        choosing = true;
        try
        {
            if (picker.KeepOpen && !picker.IsActive) RememberForeground();
            var destination = target;
            var focus = targetControl;
            bool alt = modifiers.HasFlag(ModifierKeys.Alt), shift = modifiers.HasFlag(ModifierKeys.Shift);
            bool paste = alt ? !History.Options.PasteByDefault : History.Options.PasteByDefault;
            if (alt && shift) paste = true;
            bool plain = (paste || entries.Count > 1) && (History.Options.PlainByDefault ^ shift);
            var templates = ResolveTemplates(entries);
            if (templates == null) return;
            var clip = templates.TryGetValue(entry.Id, out var expanded) ? expanded : History.Load(entry);
            if (smart)
            {
                var window = new SmartPasteWindow(clip, entry.RecognizedText, History.Options, Transfers);
                if (!ShowPickerDialog(window)) return;
                paste = window.Paste;
                plain = false;
                clip = window.Result;
            }
            if (smart || templates.Count != 0)
            {
                ExpireHistory();
                if (entries.Any(item => !History.Items.Any(current => current.StoredId == item.StoredId))) return;
            }
            uint restored;
            for (int attempt = 0; ; attempt++)
            {
                if (!picker.IsVisible) return;
                try { restored = output.Restore(source.Handle, clip, plain); break; }
                catch (ClipboardBusyException) when (attempt < 9) { await System.Threading.Tasks.Task.Delay(35); }
            }
            CancelStack();
            seenSequence = restored;
            if (entries.Count > 1)
            {
                stackShortcut = new PasteShortcut(application.Dispatcher, () => pasteTurn.CurrentCount == 0,
                    (window, replay) => AdvanceStack(window, replay));
                stack = new Queue<Guid>(entries.Select(item => item.Id));
                stackTemplates = templates;
                stackPlain = plain;
                stackSequence = restored;
            }
            // After typing in the picker, let WPF finish dispatching the click/key
            // before returning focus so it cannot reclaim it during mouse-up.
            if (picker.KeepOpen && picker.IsActive) await Dispatcher.Yield(DispatcherPriority.Input);
            ReturnFocus(selection: true);
            picker.FinishSelection();
            if (stack != null)
            {
                if (paste) await AdvanceStack(destination, true, focus);
                return;
            }
            bool missed = paste && !await output.Paste(destination, restored, previousFocus: focus);
            History.Used(entry);
            Feedback(false, missed ? "Item copied. Press Ctrl+V in the destination app to paste." : null);
            Refresh();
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
                if (replay) await output.Paste(destination, WindowsClipboard.GetClipboardSequenceNumber(), true);
                return;
            }
            if (replay && !await output.Paste(destination, stackSequence, true, previousFocus))
            {
                if (pending == stack && History.Options.NotifyOnSelection)
                    Notice("The paste could not reach the destination. Focus it and press Ctrl+V to retry.");
                return;
            }
            // Let the destination read the current item before staging the next one.
            await Task.Delay(120);
            if (pending != stack) return;
            var used = pending.Dequeue();
            var entry = History.Items.FirstOrDefault(item => item.Id == used);
            if (entry != null) { History.Used(entry); Feedback(false); Refresh(); }
            if (pending.Count == 0) { CancelStack(); return; }
            var next = History.Items.FirstOrDefault(item => item.Id == pending.Peek());
            if (next == null) { CancelStack(); return; }
            var clip = stackTemplates.TryGetValue(next.Id, out var expanded) ? expanded : History.Load(next);
            for (int attempt = 0; ; attempt++)
            {
                if (stack != pending) return;
                try { stackSequence = output.Restore(source.Handle, clip, stackPlain, stackSequence); break; }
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
        stackTemplates = null;
    }

    internal async Task<object> Command(string command)
    {
        ExpireHistory();
        var parts = command.Split(' ');
        if (parts.Length > 2) throw new ArgumentException("Invalid command.");
        string action = parts[0], selector = parts.Length == 2 ? parts[1] : null;
        if (action == "capture")
        {
            switch (selector)
            {
                case null: break;
                case "pause": SetPaused(true); break;
                case "resume": SetPaused(false); break;
                case "skip-next": skipNext = !History.Options.Paused; break;
                default: throw new ArgumentException("Expected pause, resume, or skip-next.");
            }
            return new { paused = History.Options.Paused, skipNext };
        }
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
                .Select(pair => new KeyValuePair<string, byte[]>(pair.Key.ToString(), pair.Value))
                .Concat(clip.NativeParts ?? Enumerable.Empty<KeyValuePair<string, byte[]>>())
                .ToDictionary(pair => pair.Key, pair => Convert.ToBase64String(pair.Value)) };
        if (action != "select") throw new ArgumentException("Unknown command.");
        if (choosing || dialog != null) throw new InvalidOperationException(L.T("Maccy is busy."));
        if (entry.IsTemplate)
        {
            if (Templates.Fields(clip.PreviewText()).Length > 0)
                throw new InvalidOperationException(L.T("Open Maccy to fill in this template."));
            clip = Templates.Render(clip, DateTime.Now, null);
        }
        choosing = true;
        try
        {
            CancelStack();
            var fromPicker = picker.IsVisible && picker.IsActive;
            var destination = fromPicker ? target : output.ForegroundDestination();
            var focus = fromPicker ? targetControl : Desktop.FocusedControl(destination);
            seenSequence = output.Restore(source.Handle, clip, History.Options.PasteByDefault && History.Options.PlainByDefault);
            if (fromPicker) { ReturnFocus(); picker.FinishSelection(); }
            bool pasted = History.Options.PasteByDefault && await output.Paste(destination, seenSequence, previousFocus: focus);
            History.Used(entry);
            Feedback(false);
            Refresh();
            return new { id = entry.Id, pasted };
        }
        finally { choosing = false; }
    }

    private bool ShowPickerDialog(Window window)
    {
        window.Owner = picker;
        window.WindowStartupLocation = WindowStartupLocation.CenterOwner;
        picker.Confirming = true;
        dialog = window;
        try { return window.ShowDialog() == true; }
        finally { dialog = null; picker.Confirming = false; picker.Query.Focus(); }
    }

    internal void EditItem()
    {
        var entry = picker.Selected;
        if (entry?.CanEdit != true || dialog != null) return;
        ShowPickerDialog(new PinEditor(History, entry, picker.DestinationApp));
        picker.AfterEditing(entry.Id);
    }

    internal void MovePin(int direction)
    {
        var entry = picker.Selected;
        if (entry?.Pin == null) return;
        var neighbor = picker.NeighborPin(entry, direction);
        if (neighbor == null) return;
        History.MovePinTo(entry.Id, neighbor.Id);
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
        if (History.Options.SkipClearPrompt) { ClearHistory(includePins); return; }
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
        string destination = picker.IsVisible ? picker.DestinationApp : WindowsClipboard.WindowApp(Desktop.ForegroundDestination(), out _);
        var settings = new PreferencesWindow(History.Options, ApplySettings, startup, releases, History.StorageBytes, History, destination);
        if (picker.IsVisible && picker.KeepOpen) ShowPickerDialog(settings);
        else ShowDialog(settings);
        // Pin edits and removals are committed even if the settings dialog is cancelled.
        if (stack != null && stack.Except(History.Items.Select(item => item.Id)).Any()) CancelStack();
        Refresh();
    }
    private string ApplySettings(Preferences options)
    {
        bool pauseChanged = options.Paused != History.Options.Paused;
        bool change = (hotkeyId == 0 && options.Hotkey != 0) || options.Opening.ToString() != History.Options.Opening.ToString();
        int nextId = options.Hotkey == 0 ? 0 : (hotkeyId == 1 ? 2 : 1);
        if (change && nextId != 0 && !Desktop.RegisterHotKey(source.Handle, nextId, 0x4000u | (uint)options.Opening.Modifiers, (uint)options.Hotkey))
            return L.T("That shortcut is already in use.");
        try { History.Configure(options); }
        catch
        {
            if (change && nextId != 0) Desktop.UnregisterHotKey(source.Handle, nextId);
            throw;
        }
        if (change)
        {
            if (hotkeyId != 0) Desktop.UnregisterHotKey(source.Handle, hotkeyId);
            hotkeyId = nextId;
        }
        if (pauseChanged) ResetCaptureSequence();
        bool enableUpdateTimer = !Instance.IsPackaged && options.AutoUpdate;
        bool checkNow = enableUpdateTimer && !updateTimer.IsEnabled;
        updateTimer.IsEnabled = enableUpdateTimer;
        if (checkNow) CheckForUpdates();
        L.Language = options.Language;
        UpdateTrayAppearance();
        picker.UpdateTheme();
        picker.UpdateLabels();
        Refresh();
        return null;
    }
    internal void Preview() => picker.TogglePreview();

    private async void CopyRecognizedText(Entry entry)
    {
        if (string.IsNullOrWhiteSpace(entry.RecognizedText)) return;
        var text = Clip.FromText(entry.RecognizedText);
        if (entry.Formats.ContainsKey(ClipFormat.LocalOnly)) text.Parts.Add(ClipFormat.LocalOnly, new byte[4]);
        for (int attempt = 0; ; attempt++)
        {
            try { seenSequence = output.Restore(source.Handle, text, false); break; }
            catch (ClipboardBusyException) when (attempt < 9) { await Task.Delay(35); }
            catch (ClipboardBusyException) { Notice("The clipboard is busy. Select the item again to retry."); return; }
        }
        Feedback(false);
    }

    internal FrameworkElement PreviewContent(Entry entry)
    {
        var clip = History.Load(entry);
        var picture = clip.ImagePreview(1000, out int width, out int height, out int bytes);
        FrameworkElement content = picture != null ? new Image { Source = picture, Stretch = System.Windows.Media.Stretch.Uniform }
            : new TextBox { Text = clip.PreviewText(), IsReadOnly = true, TextWrapping = TextWrapping.Wrap, Padding = new Thickness(12),
                VerticalScrollBarVisibility = ScrollBarVisibility.Auto, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
        if (content is Image image) picker.EnableImageDrag(image, entry);
        if (picture != null && !string.IsNullOrEmpty(entry.RecognizedText))
        {
            var tabs = new TabControl();
            tabs.Items.Add(new TabItem { Header = L.T("Image"), Content = content });
            tabs.Items.Add(new TabItem { Header = L.T("Recognized text"), Content = new TextBox { Text = entry.RecognizedText,
                IsReadOnly = true, TextWrapping = TextWrapping.Wrap, VerticalScrollBarVisibility = ScrollBarVisibility.Auto } });
            content = tabs;
        }
        var panel = new DockPanel { Margin = new Thickness(8) };
        var actions = new WrapPanel();
        void ButtonAction(string label, Action action)
        {
            var button = new Button { Content = L.T(label), Padding = new Thickness(5, 2, 5, 2), Margin = new Thickness(0, 0, 4, 3) };
            if (label == "Copy recognized text") System.Windows.Automation.AutomationProperties.SetAutomationId(button, "CopyRecognizedText");
            button.Click += (_, _) => action();
            actions.Children.Add(button);
        }
        if (!string.IsNullOrWhiteSpace(entry.RecognizedText)) ButtonAction("Copy recognized text", () => CopyRecognizedText(entry));
        ButtonAction("Smart Paste…", SmartPaste);
        if (entry.CanEdit) ButtonAction(entry.Pin != null ? "Edit pin…" : "Edit item", EditItem);
        ButtonAction(entry.Pin == null ? "Pin" : "Unpin", Pin);
        ButtonAction("Delete item", Delete);
        DockPanel.SetDock(actions, Dock.Top);
        panel.Children.Add(actions);
        var details = new List<string>();
        void Detail(string label, object value) => details.Add(L.T(label) + "  " + value);
        if (!string.IsNullOrEmpty(entry.Source)) Detail("Application", entry.Source);
        if (picture != null)
        {
            Detail("Dimensions", $"{width} × {height}");
            Detail("Image size", string.Format(L.T("{0:N0} bytes"), bytes));
        }
        Detail("First copied", new DateTime(entry.First, DateTimeKind.Utc).ToLocalTime().ToString("g"));
        Detail("Last copied", new DateTime(entry.Last, DateTimeKind.Utc).ToLocalTime().ToString("g"));
        Detail("Number of copies", entry.Copies);
        var metadata = new TextBlock { Text = string.Join(Environment.NewLine, details), Margin = new Thickness(0, 5, 0, 0), TextWrapping = TextWrapping.Wrap };
        System.Windows.Automation.AutomationProperties.SetAutomationId(metadata, "CopyDetails");
        DockPanel.SetDock(metadata, Dock.Bottom);
        panel.Children.Add(metadata);
        panel.Children.Add(content);
        // Keep all controls reachable even in the smallest picker.
        return new ScrollViewer { Content = panel, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };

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
        maintenance.Stop();
        Transfers.Clean(true);
        updateTimer.Stop();
        if (!source.IsDisposed)
        {
            if (hotkeyId != 0) Desktop.UnregisterHotKey(source.Handle, hotkeyId);
            if (listening) Desktop.RemoveClipboardFormatListener(source.Handle);
            source.RemoveHook(Receive);
        }
        tray.Dispose();
        Microsoft.Win32.SystemEvents.UserPreferenceChanged -= SystemAppearanceChanged;
        alternateIcon?.Dispose();
        trayMenu.Dispose();
        icon?.Dispose();
    }
}
