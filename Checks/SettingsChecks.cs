using System;
using System.IO;
using System.Linq;
using System.Net.Sockets;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using Maccy.Windows;

internal static class SettingsChecks
{
    internal static void Run(Application app, Controller controller, History history, StartupRegistration startup,
        TcpListener server, string directory)
    {
        void Require(bool ok, string description)
        {
            if (!ok) throw new InvalidOperationException(description);
            Console.WriteLine("OK  " + description);
        }
        void Dialog(Action<PreferencesWindow> action)
        {
            Exception failure = null;
            app.Dispatcher.BeginInvoke(new Action(() => {
                var window = app.Windows.OfType<PreferencesWindow>().Single(w => w.IsVisible);
                try { action(window); }
                catch (Exception ex) { failure = ex; }
                finally { if (window.IsVisible) window.Close(); }
            }));
            controller.Settings();
            if (failure != null) throw failure;
        }
        void Click(Button button) => button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        var handle = app.Windows.OfType<Picker>().Single().Handle;
        bool IsFree(char key)
        {
            if (!Desktop.RegisterHotKey(handle, 42, 6, key)) return false;
            Desktop.UnregisterHotKey(handle, 42);
            return true;
        }
        void SetOpening(string text, bool reset = false)
        {
            Dialog(w => {
                w.Categories.SelectedItem = w.ShortcutsTab;
                if (reset) Click(w.ResetOpening);
                else w.Opening.Text = text;
                Click(w.SaveButton);
                Require(!w.IsVisible && new History(directory).Options.Opening.ToString() == text,
                    "Save and reload opening shortcut " + text + " " + w.Error.Text);
            });
        }
        // Global registrations are shared with an already running Maccy, even on a test desktop.
        var available = "CXQYJGW".Where(IsFree).Take(2).ToArray();
        if (available.Length != 2) throw new InvalidOperationException("Two free global shortcuts are required.");
        var first = "Ctrl+Shift+" + available[0];
        var second = "Ctrl+Shift+" + available[1];
        bool defaultAvailable = available[0] == 'C';
        if (!defaultAvailable)
        {
            Dialog(w => {
                Click(w.ResetOpening);
                Require(w.Opening.Text == "Ctrl+Shift+C", "Restore shows Ctrl+Shift+C even if Windows has reserved it");
                Click(w.SaveButton);
                Require(w.IsVisible && w.Error.Text == L.T("That shortcut is already in use.") &&
                    history.Options.Opening.ToString() != w.Opening.Text, "An occupied global shortcut preserves the previous binding");
            });
        }
        SetOpening(first, defaultAvailable);
        Dialog(w => {
            w.Categories.SelectedItem = w.ShortcutsTab;
            w.Activate();
            Program.Pump(60);
            Require(w.Opening.Focus() && w.Opening.IsKeyboardFocused, "Shortcut field receives keyboard focus after the dialog opens");
            w.Opening.Text = second;
            Program.PostMessage(handle, Desktop.HotkeyMessage, (IntPtr)2, IntPtr.Zero);
            Program.Pump(80);
            Require(w.Opening.Text == first, "The active global shortcut can be recorded again before saving");
        });
        SetOpening(second);
        Require(IsFree(available[0]) && !IsFree(available[1]), $"Windows released {first} and registered {second}");
        SetOpening(first);
        Require(!IsFree(available[0]) && IsFree(available[1]), $"Windows released {second} and registered {first} again");
        SetOpening(second);
        SetOpening(first, defaultAvailable);
        Dialog(w => {
            w.Categories.SelectedItem = w.ShortcutsTab;
            var smart = (TextBox)w.FindName("SmartPasteGesture");
            Require(smart.Text == "Ctrl+K" && w.ShortcutFields.Children.Count == PickerShortcuts.Defaults.Count,
                "The shortcuts tab lists all configurable picker commands");
            smart.Text = w.Opening.Text;
            Click(w.SaveButton);
            Require(w.IsVisible && w.Error.Text.Length > 0, "Duplicate global and picker shortcuts are rejected");
            smart.Text = "Ctrl+F10";
            Click(w.SaveButton);
            Require(!w.IsVisible && history.Options.Gesture(PickerCommand.SmartPaste).ToString() == "Ctrl+F10",
                "A custom Smart Paste shortcut persists");
        });
        Dialog(w => {
            Click(w.ResetShortcuts);
            Require(w.Opening.Text == "Ctrl+Shift+C", "Reset all shortcuts restores the default opening shortcut");
            if (!defaultAvailable) w.Opening.Text = first;
            Click(w.SaveButton);
            Require(!w.IsVisible && history.Options.Gesture(PickerCommand.SmartPaste).ToString() == "Ctrl+K",
                "The reset button restores picker shortcuts");
        });
        Dialog(w => {
            w.Lang.SelectedIndex = 2;
            w.Pinning.Text = "Ctrl+F7";
            w.Deleting.Text = "Ctrl+F8";
            w.Previewing.Text = "F6";
            w.Opening.Text = "Ctrl+Alt+F9";
            w.Allow.IsChecked = true;
            w.Ignored.Text = "WINWORD, Maccy.Checks";
            w.Patterns.Text = "[";
            Click(w.SaveButton);
            Require(w.IsVisible && w.Error.Text.Length > 0, "Invalid exclusion expression keeps settings open");
            w.Patterns.Text = "^secret";
            w.Formats.Text = "Maccy test exclusion";
            w.Images.IsChecked = false;
            w.Files.IsChecked = false;
            w.Plain.IsChecked = true;
            w.NotifyCaptured.IsChecked = w.NotifySelected.IsChecked = w.FeedbackSound.IsChecked = true;
            w.Login.IsChecked = true;
            w.ClearQuit.IsChecked = true;
            w.ClearSystem.IsChecked = true;
            w.AutoPreview.IsChecked = true;
            w.Delay.Text = "250";
            w.Position.SelectedIndex = 1;
            w.Monitor.SelectedIndex = 1;
            Click(w.SaveButton);
            Require(!w.IsVisible, "All settings tabs save together");
        });
        var options = new History(directory).Options;
        Require(options.NotifyOnCapture && options.NotifyOnSelection && options.PlayFeedbackSound && options.Language == "fr" && options.Opening.ToString() == "Ctrl+Alt+F9" && options.Previewing.ToString() == "F6" &&
            options.ClearOnQuit && options.ClearClipboard && options.Delay == 250 && options.AutoPreview && options.SkipFiles &&
            options.SkipImages && !options.SkipText && options.Allowlist && options.Patterns == "^secret" &&
            options.IgnoredFormats == "Maccy test exclusion" && options.PlainByDefault, "New options survive reopening encrypted history");
        Require(startup.Enabled, "Saving startup registers the executable in a disposable registry key");
        controller.Open();
        var picker = app.Windows.OfType<Picker>().Single();
        Require(picker.Placeholder.Text == "Rechercher dans l’historique", "French picker appears immediately after saving");
        var area = System.Windows.Forms.Screen.AllScreens.Single(s => s.DeviceName == options.Screen).WorkingArea;
        Desktop.GetWindowRect(picker.Handle, out var rect);
        Require(Math.Abs(rect.Left + rect.Right - area.Left - area.Right) <= 4 && Math.Abs(rect.Top + rect.Bottom - area.Top - area.Bottom) <= 4,
            "Picker opens at the center of the selected display");
        Program.Pump(400);
        Require(picker.IsPreviewOpen, "Selection opens a delayed preview while the picker stays active");
        picker.Query.Text = "☃☃☃☃☃";
        Require(!picker.IsPreviewOpen, "Changing to an empty result dismisses the automatic preview");
        Dialog(w => {
            Require(w.Title == "Préférences de Maccy" && Equals(w.SaveButton.Content, "Enregistrer"), "French preferences and controls");
            w.Repository.Text = "fixture/windows";
            w.Categories.SelectedIndex = 4;
            int requestNumber = 0;
            string installedTag = "v" + ReleaseChecker.Installed.ToString(3);
            foreach (var tag in new[] { "v9.0.0", installedTag, "mac" })
            {
                var task = Reply(server, tag);
                Click(w.CheckButton);
                var end = DateTime.UtcNow.AddSeconds(12);
                while (!w.CheckButton.IsEnabled && DateTime.UtcNow < end) Program.Pump(20);
                if (!task.IsCompleted) throw new TimeoutException(w.UpdateStatus.Text);
                task.GetAwaiter().GetResult();
                Require(w.UpdateStatus.Text == new[] { "La version 9.0.0 est disponible.", "Maccy est à jour.", "Aucune version Windows publiée." }[requestNumber++],
                    "Windows release check through HTTP and French settings: " + w.UpdateStatus.Text);
            }
            w.Login.IsChecked = false;
            w.Repository.Text = "fixture/windows";
            w.AutoUpdate.IsChecked = true;
            var automatic = Reply(server, installedTag);
            Click(w.SaveButton);
            var limit = DateTime.UtcNow.AddSeconds(8);
            while (!automatic.IsCompleted && DateTime.UtcNow < limit) Program.Pump(20);
            Require(automatic.IsCompleted && !automatic.IsFaulted, "Enabling automatic updates requests the configured release feed");
        });
        Require(!startup.Enabled, "Disabling startup removes the registration");
        AppearanceChecks.Run(app, controller, history, directory, Dialog);
    }

    private static async Task Reply(TcpListener server, string tag)
    {
        using var client = await server.AcceptTcpClientAsync().ConfigureAwait(false);
        using var stream = client.GetStream();
        using var reader = new StreamReader(stream, Encoding.ASCII, false, 1024, true);
        var path = await reader.ReadLineAsync().ConfigureAwait(false);
        if (!path.StartsWith("GET /repos/fixture/windows/releases?")) throw new InvalidDataException(path);
        while (!string.IsNullOrEmpty(await reader.ReadLineAsync().ConfigureAwait(false))) { }
        var body = "[{\"tag_name\":\"v99.0\",\"assets\":[{\"name\":\"Maccy.app.zip\"}]}" +
            (tag == "mac" ? "" : ",{\"tag_name\":\"" + tag + "\",\"assets\":[{\"name\":\"Maccy-Windows.zip\"}]}") + "]";
        var bytes = Encoding.ASCII.GetBytes("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: " +
            body.Length + "\r\n\r\n" + body);
        await stream.WriteAsync(bytes, 0, bytes.Length).ConfigureAwait(false);
    }
}
