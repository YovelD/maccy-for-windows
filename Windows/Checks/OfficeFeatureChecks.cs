using System;
using System.Collections.Specialized;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading;
using System.Windows.Automation;
using Maccy.Windows;
using Forms = System.Windows.Forms;

internal static partial class OfficeChecks
{
    private static void Fields(Process app, IntPtr target, Action<IntPtr> edit, string category = "Privacy")
    {
        var picker = OpenPicker(app, target);
        Keys(picker, 0x11, 0xBC);
        IntPtr dialog = IntPtr.Zero;
        Until(() => {
            dialog = Desktop.GetForegroundWindow();
            ClipboardBackup.GetWindowThreadProcessId(dialog, out int pid);
            return pid == app.Id && Element(dialog, "Categories") != null;
        }, "Preferences did not open.");
        var tab = Element(dialog, "Categories").FindFirst(TreeScope.Descendants,
            new PropertyCondition(AutomationElement.NameProperty, category));
        ((SelectionItemPattern)tab.GetCurrentPattern(SelectionItemPattern.Pattern)).Select();
        edit(dialog);
        ((InvokePattern)Element(dialog, "SaveButton").GetCurrentPattern(InvokePattern.Pattern)).Invoke();
        Until(() => !IsWindowVisible(dialog), "Settings were not saved.");
    }

    private static void Set(IntPtr dialog, string field, string value) =>
        ((ValuePattern)Element(dialog, field).GetCurrentPattern(ValuePattern.Pattern)).SetValue(value);
    private static void Toggle(IntPtr dialog, string field, bool value)
    {
        var toggle = (TogglePattern)Element(dialog, field).GetCurrentPattern(TogglePattern.Pattern);
        if ((toggle.Current.ToggleState == ToggleState.On) != value) toggle.Toggle();
    }

    private static void AdditionalFeatures(Process app, string directory, IntPtr wordWindow, dynamic document)
    {
        const string visible = "Fixture budget", secret = "Fixture private 194", denied = "Fixture other app";
        const string vPin = "Reusable greeting";
        bool Contains(string title) => History.ReadIndex(directory).Items.Any(item => item.Title == title);
        void CopyWord(string text)
        {
            Focus(wordWindow);
            document.Content.Text = text;
            document.ActiveWindow.ActivePane.Activate();
            document.Range(0, text.Length).Copy();
            Thread.Sleep(320);
        }
        Fields(app, wordWindow, dialog => {
            Toggle(dialog, "Allow", true);
            Set(dialog, "Ignored", "WINWORD");
            Set(dialog, "Patterns", "^Fixture private");
            Set(dialog, "Formats", "Fixture omitted format");
            Toggle(dialog, "Files", false);
            Toggle(dialog, "Images", false);
            Toggle(dialog, "ClearQuit", true);
            Toggle(dialog, "ClearSystem", true);
        });
        Forms.Clipboard.SetText(denied);
        Thread.Sleep(280);
        CopyWord(secret);
        CopyWord(visible);
        Until(() => Contains(visible), "Allowlisted Word copy was not captured.");
        Check(!Contains(secret) && !Contains(denied), "Allowlist and regex exclude the other app and matching Word text");

        Fields(app, wordWindow, dialog => {
            Toggle(dialog, "Allow", false);
            Set(dialog, "Ignored", "");
        });
        var data = new Forms.DataObject();
        data.SetText("Fixture marker");
        data.SetData("Fixture omitted format", false, new MemoryStream(new byte[] { 1 }));
        Forms.Clipboard.SetDataObject(data, true);
        Thread.Sleep(280);
        var paths = new StringCollection { @"C:\MaccyFixture\skip.txt" };
        Forms.Clipboard.SetFileDropList(paths);
        Thread.Sleep(280);
        var imagesBefore = History.ReadIndex(directory).Items.Count(item => item.Kind == "Image");
        using (var picture = TextImage("Filtered image")) Forms.Clipboard.SetImage(picture);
        Thread.Sleep(350);
        Check(!Contains("Fixture marker") && !History.ReadIndex(directory).Items.Any(item => item.Kind == "Files") &&
            History.ReadIndex(directory).Items.Count(item => item.Kind == "Image") == imagesBefore,
            "Named clipboard format, file and image exclusions reach native capture");

        Fields(app, wordWindow, dialog => {
            Toggle(dialog, "Files", true);
            Toggle(dialog, "Images", true);
            Toggle(dialog, "TextCapture", false);
        });
        var mixed = new Forms.DataObject();
        mixed.SetText("Fixture private with file");
        mixed.SetFileDropList(new StringCollection { @"C:\MaccyFixture\confidential.txt" });
        Forms.Clipboard.SetDataObject(mixed, true);
        Thread.Sleep(320);
        Check(!History.ReadIndex(directory).Items.Any(item => item.Kind == "Files"),
            "A text exclusion also protects companion file formats when text storage is off");
        CopyWord("Fixture text disabled");
        Forms.Clipboard.SetFileDropList(paths);
        Until(() => History.ReadIndex(directory).Items.Any(item => item.Kind == "Files"), "Re-enabled file capture");
        Check(!Contains("Fixture text disabled"), "Disabling text capture leaves enabled files available");

        Fields(app, wordWindow, dialog => {
            var field = Element(dialog, "Deleting");
            field.SetFocus();
            Keys(dialog, 0x11, 0x79); // Ctrl+F10
            Until(() => ((ValuePattern)field.GetCurrentPattern(ValuePattern.Pattern)).Current.Value == "Ctrl+F10",
                "The shortcut recorder did not capture Ctrl+F10.");
        }, "Shortcuts");
        var picker = OpenPicker(app, wordWindow);
        SearchFor(picker, visible);
        Keys(picker, 0x75); // configured preview F6
        IntPtr preview = IntPtr.Zero;
        try
        {
            Until(() => {
                var window = AutomationElement.RootElement.FindFirst(TreeScope.Children, new AndCondition(
                    new PropertyCondition(AutomationElement.ProcessIdProperty, app.Id),
                    new PropertyCondition(AutomationElement.AutomationIdProperty, "ItemPreview")));
                if (window == null) return false;
                preview = (IntPtr)window.Current.NativeWindowHandle;
                return IsWindowVisible(preview);
            }, "Custom preview key did not open the preview.");
        }
        catch
        {
            var windows = AutomationElement.RootElement.FindAll(TreeScope.Children,
                new PropertyCondition(AutomationElement.ProcessIdProperty, app.Id)).Cast<AutomationElement>();
            Console.WriteLine("Fixture windows: " + string.Join(", ", windows.Select(w => w.Current.Name)) +
                "; saved key: " + History.ReadIndex(directory).Options.Previewing);
            throw;
        }
        Focus(preview);
        Check(true, "The custom preview shortcut opens the selected item");
        Keys(preview, 0x1B);
        picker = OpenPicker(app, wordWindow);
        SearchFor(picker, visible);
        string selected = ScriptChecks.RunClient(directory, "get selected");
        Check(selected.Contains(visible) && selected.Contains("formats"), "Command-line get selected reads the actual picker selection");
        Keys(picker, 0x11, 0x79); // Ctrl+F10 just recorded in Preferences
        Until(() => !Contains(visible), "Custom delete key did not delete the selection.");
        Keys(picker, 0x1B);
        var snapshot = History.ReadIndex(directory);
        var pin = snapshot.Items.Single(item => item.Title == vPin);
        Check(ScriptChecks.RunClient(directory, "get " + pin.Id).Contains("Edited in Maccy"), "Command-line get reads edited content by stable ID");
        ScriptChecks.RunClient(directory, "select " + pin.Id);
        Check(Forms.Clipboard.GetText() == "Edited in Maccy", "Command-line select restores the requested clipboard item");
        var files = snapshot.Items.Single(item => item.Kind == "Files");
        Check(ScriptChecks.RunClient(directory, "get " + files.Id).Contains("skip.txt"), "File paths are available to scripts");
        ScriptChecks.RunClient(directory, "delete " + files.Id);
        ScriptChecks.RunClient(directory, "get " + files.Id, false);
        Check(!History.ReadIndex(directory).Items.Any(item => item.Id == files.Id), "Command-line delete and missing-item exit code");
        ScriptChecks.RunClient(directory, "clear");
        Check(History.ReadIndex(directory).Items.All(item => item.Pin != null) && !Forms.Clipboard.ContainsText(),
            "Command-line clear preserves pins and empties the system clipboard when enabled");
        Fields(app, wordWindow, dialog => Toggle(dialog, "TextCapture", true));
        CopyWord("Fixture clear on exit");
        Until(() => Contains("Fixture clear on exit"), "Exit fixture was not captured");
        picker = OpenPicker(app, wordWindow);
        ((InvokePattern)Element(picker, "MenuButton").GetCurrentPattern(InvokePattern.Pattern)).Invoke();
        AutomationElement quit = null;
        Until(() => {
            var processOnly = new AndCondition(new PropertyCondition(AutomationElement.ProcessIdProperty, app.Id),
                new PropertyCondition(AutomationElement.NameProperty, "Quit Maccy"));
            quit = AutomationElement.RootElement.FindFirst(TreeScope.Descendants, processOnly);
            return quit != null;
        }, "Quit action was not available.");
        ((InvokePattern)quit.GetCurrentPattern(InvokePattern.Pattern)).Invoke();
        Until(() => app.HasExited, "Maccy did not exit.");
        Check(!Contains("Fixture clear on exit") && Contains(vPin) && !Forms.Clipboard.ContainsText(),
            "Normal exit clears unpinned history and clipboard while retaining the pin");
        // Give the backup helper an owned clipboard after the test process closed its last HWND.
        if (Forms.Clipboard.GetDataObject()?.GetFormats().Length == 0) Forms.Clipboard.SetText("Maccy end of fixture");
    }
}
