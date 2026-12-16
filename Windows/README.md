# Maccy for Windows

Run `Maccy.exe`, copy something, then press **Ctrl+Shift+C** to open your history. You can also click the Maccy icon in the notification area. Right-click the icon for preferences, capture controls, and Quit.

This is an unofficial native Windows port of [Maccy 2.8.0](https://github.com/p0deje/Maccy/releases/tag/2.8.0). The Windows target translates the Swift history, sorting, search, and pinning behavior into C#. It uses WPF for the picker, Win32 for clipboard updates and shortcuts, and the original Maccy app icon. The upstream MIT license is included.

## Run and build

Install [Maccy for Windows (Unofficial) from the Microsoft Store](https://apps.microsoft.com/detail/9n862vr5mks2) or download the [portable ZIP](https://github.com/YovelD/maccy-for-windows/releases/latest/download/Maccy-Windows.zip). Each edition keeps its own history and preferences. The portable executable requires Windows with [.NET Framework 4.8.1](https://dotnet.microsoft.com/en-us/download/dotnet-framework/net481). Extract the archive and run the executable from the extracted folder.

To build the Microsoft Store edition, see [Package and publish the MSIX](Store/PUBLISHING.md). It targets Windows 11 22H2 or later, keeps its history in the package’s local app data, and uses Microsoft Store for updates and Windows Settings for startup.

To build from source, install the .NET Framework 4.8.1 Developer Pack, a .NET 8 or newer SDK, and a Windows 10 or 11 SDK with versioned WinRT metadata. Run these commands from the repository root.

```powershell
dotnet build Windows/Maccy/Maccy.csproj -c Release
.\Windows\Maccy\bin\Release\net481\Maccy.exe
```

## Keyboard controls

| Action | Default shortcut |
| --- | --- |
| Open or dismiss history | Ctrl+Shift+C |
| Search | Type in the picker |
| Move the selection | Up / Down, Ctrl+P / Ctrl+N, or hover over a row |
| Jump to the first / last result | Page Up / Page Down |
| Clear the search | Ctrl+U |
| Copy the selection | Enter or click |
| Paste into the previously focused app | Alt+Enter or Alt+click |
| Paste with the alternate formatting mode | Alt+Shift+Enter or Alt+Shift+click |
| Choose one of the first nine unpinned results | Ctrl+1 through Ctrl+9 |
| Choose a pin | Its displayed shortcut, including punctuation |
| Paste a numbered item or pin | Alt + its displayed key |
| Pin or unpin | Alt+P |
| Edit a text clip or pin | Ctrl+F2 |
| Move a pin up or down | Alt+Up / Alt+Down, or drag with the search field empty |
| Mark or unmark a stack item | Ctrl+Space or Ctrl+click |
| Toggle the attached preview | F2 |
| Delete the selection | Alt+Delete |
| Clear unpinned items | Ctrl+Shift+Delete |
| Clear all items, including pins | Ctrl+Shift+Backspace |
| Open preferences | Ctrl+, |
| Dismiss | Esc |

With **Paste automatically on selection** enabled, Enter pastes and Alt+Enter copies. By default Alt+Shift+Enter pastes plain text. With **Remove formatting by default** enabled, an ordinary paste omits formatting and Shift restores the original formatting for that paste. Copying an individual item retains its original formats. If Windows prevents automatic paste into the destination, the item stays on the clipboard for Ctrl+V.

If Excel shows a moving border around a copied range, press Esc in Excel before choosing a history item. Excel can otherwise paste its own selected range. [Microsoft's Excel copy guide](https://support.microsoft.com/en-us/excel/move-or-copy-cells-rows-and-columns)

## History and privacy

- Captures Unicode text, HTML, RTF, file paths, PNG, GIF, JPEG, TIFF and Windows bitmaps. Whitespace-only plain text is skipped. When all capture types are enabled, Maccy also preserves companion MIME formats and selected self-contained Office formats. Each copy has a 128 MiB capture budget. If one format is too large, Maccy can still keep smaller representations. When a text exclusion cannot be checked because the text is too large, Maccy skips the copy.
- Keeps 200 unpinned entries by default. Preferences support limits from 1 to 999, three sort orders, pin placement, four search modes, and a configurable opening shortcut. An existing limit of 1,000 remains usable.
- A full history makes room for a new copy before ranking it, including with **Most copied**. A repeated copy updates its count and recency. A plain copy matching an existing rich entry retains its original formatting and pin.
- Stores clipboard payloads and the history index under `%LOCALAPPDATA%\Maccy\History`, encrypted for the current Windows user with DPAPI. Ordinary clearing keeps pinned entries. The privacy settings can also empty the Windows clipboard when history is cleared, or remove unpinned entries at normal exit.
- Honors Windows clipboard-history exclusions and preserves the cloud-clipboard opt-out on restore. Use **Pause capture**, **Ignore next copy**, or the ignored process list for apps that do not mark sensitive copies.
- Alt+click the tray icon to pause or resume capture. Alt+Shift+click skips the next copy. Scripts can use `Maccy.Cli.exe capture` to read the state or add `pause`, `resume`, or `skip-next` to change it.

## Images, paste stacks, and pins

**Image search.** Maccy recognizes text in copied images on this PC using an installed Windows OCR language. Search for a word in the image to find it. Press F2 to see the picture, its original dimensions and byte size, its source, and its copy dates and count. Choose **Copy recognized text** to put the OCR result on the clipboard. The pane stays open as you navigate. Selecting the result copies the original image. Existing images are indexed when Maccy starts. If no OCR language is installed, add optical character recognition for a language in Windows Settings and restart Maccy.

**Paste stacks.** Mark entries with Ctrl+Space or Ctrl+click in the order you want to paste them. You can search between marks. Press Enter to start the stack, then press Ctrl+V once per item in the destination apps. With automatic paste enabled, the first item pastes immediately. A new copy or reopening the picker cancels the stack. You can also cancel it from the tray menu.

**Item editing.** Select a text clip or a pin and press Ctrl+F2 to edit it. Unpinned clips stay unpinned. Pins also have a shortcut field with letters and punctuation. Ctrl+Enter saves. Editing rich-text content converts it to plain text. Editing only the alias or shortcut preserves formatting. Alt+Up and Alt+Down change the order of pinned items. With an empty search you can also drag a pin onto another pin.

## Preferences

The interface follows the Windows display language. In **Preferences → General**, you can choose among 43 locales for shared Maccy controls. Windows-specific controls use English when a translation is unavailable. This tab also controls per-user launch at sign-in. Keep the executable in a stable location when enabling startup.

- **Privacy** controls text, image and file capture independently. The applications field takes process names with or without `.exe`. Turn on **Capture only from the listed apps** to use an allowlist. Add text exclusions as one .NET regular expression per line and custom clipboard format exclusions as one registered name or numeric Windows format ID per line. Filters apply to new copies.
- **Shortcuts** records a key combination for opening history, pinning, deleting and previewing. Focus the field and press the desired keys, or press Backspace to clear it. The opening shortcut is global.
- Click the palette in the history window to change themes without clearing your search. You can also use **Appearance → History theme**. **System** follows the Windows app mode by default. Choose **Light**, **Dark**, **Sage** or **Plum** to keep a fixed palette. Windows high contrast takes priority.
- **Appearance → Maximum history image height** changes thumbnails already in history and new copies. The range is 1–200 Windows display units and the default is 40. Try 16 for compact rows. Images retain their proportions and pasting restores the original image.
- Uncheck **Appearance → Show item type icons** to hide the text, rich text, image and file symbols and reclaim their space. Pin markers stay visible. **Show source application icons** controls app icons separately.
- **Preview pane width** controls the larger preview. Drag the right edge of the attached F2 pane to save a new width. New profiles open the preview automatically after 1,500 ms. Resize the picker to set its preferred dimensions. In **Last position** mode, drag the title to set the location or reset it in Appearance.
- **Appearance** also controls the title, footer, search field visibility, search highlighting, whitespace marks, source application icons, hex swatches, and notification-area icon. With the search field hidden, typing still filters history. Windows shows the optional recent-copy text in the icon tooltip. Earlier entries can show a source icon when the originating process can be identified.
- **Updates** checks [the Windows releases](https://github.com/YovelD/maccy-for-windows/releases) by default. You can check manually or enable checking at launch and every 24 hours while Maccy is running. If you have the original 2.8.0 portable build, enter `YovelD/maccy-for-windows` under **Preferences → Updates** and click **Check for updates**. An available version links to its release page. You can also configure another distributor that publishes numeric version tags and an asset named `Maccy-Windows.zip`.

### Where to find the Maccy 2.8.0 preferences

| macOS pane | Windows equivalent |
| --- | --- |
| General | **General** has launch at sign-in, optional capture and selection notifications, sounds, search mode and paste behavior. **Shortcuts** has the four recorders. **Updates** opens the Microsoft Store updates page in the Store edition or checks GitHub in the portable edition. |
| Appearance | **Appearance** has popup placement and display, image height, preview delay, highlighting, search visibility, title, source icons, swatches, whitespace, footer and tray options. Pin placement is in **General**. Windows displays recent-copy text on hover over the tray icon. |
| Storage | **General** shows the unpinned limit, disk usage and sort order. **Privacy** selects the content types to capture. |
| Ignore | **Privacy** has application inclusions and exclusions, text expressions and Windows clipboard format exclusions. Reset restores Maccy’s five named format exclusions. Windows clipboard-history opt-outs also apply. |
| Advanced | **Privacy** contains pause, clear on exit and clear system clipboard. The tray and CLI also control capture. |

Compared against the [Maccy 2.8.0 preferences source](https://github.com/p0deje/Maccy/tree/2.8.0/Maccy/Settings). Windows uses clipboard-change notifications, Windows process names and Windows clipboard formats.

See the [behavior comparison with macOS](PARITY.md) for remaining differences, test coverage and the versions that include these changes.

## PowerShell and other scripts

`Maccy.Cli.exe` uses the running user's Maccy instance and starts it in the background if necessary. Output is UTF-8 JSON. An invalid command or missing item returns a nonzero exit code. Item numbers start at one and follow the configured history order, including pins. A stable ID continues to identify an item when its position changes.

```powershell
$item = .\Maccy.Cli.exe get 1 | ConvertFrom-Json
.\Maccy.Cli.exe select $item.id
.\Maccy.Cli.exe get selected
.\Maccy.Cli.exe delete $item.id
.\Maccy.Cli.exe clear
```

`get` returns the ID, title, kind, pin, text, file paths and native clipboard formats encoded as base64. With no argument it reads the picker selection if open, otherwise the first entry. `select` restores the item and follows the automatic paste preference. `clear` keeps pins and `clear --all` includes them. Both honor the system clipboard clearing preference.

## Verification

The checks exercise the upstream history and search cases, encrypted persistence, native clipboard-format conversion, and the WPF picker on a hidden test desktop.

```powershell
dotnet build Windows/Checks/Maccy.Checks.csproj -c Release
.\Windows\Checks\bin\Release\net481\Maccy.Checks.exe
```

Run `Maccy.Checks.exe --performance` to exercise the picker with 1,000 synthetic entries on a hidden desktop. It compares text, unavailable source icons and a mix of text and wide images. For each history it measures warm reopening with and without a repeated copy. It scrolls 100 steps immediately after opening, 200 while filtering and 200 after clearing the search. Search keeps keyboard focus, so the maximum includes any pause when the caret starts blinking. The timings include WPF layout and the wait for the dispatcher to become idle. They exclude saving the copies. The check also verifies virtualization, search, pin order, shortcuts and stack selection.

For native clipboard notification and round-trip checks, run the checks executable with `--clipboard` in an elevated terminal. This creates a separate window station and clipboard for test data. Windows requires elevation to create a named window station. The application itself runs as a standard user. The same native checks can run on an unlocked desktop with `--desktop-clipboard`. This option backs up the clipboard in memory and restores it if the test still owns it.

For an interactive end-to-end check, run the checks executable with `--office` on an unlocked desktop with Word and Excel installed. It launches the built Maccy executable with a temporary history, opens scratch documents, drives the picker and paste shortcuts, and checks the contents received by each application. It saves the existing clipboard in memory for restoration at the end. The interactive checks cover allowlists, text and format exclusions, formatting defaults, custom shortcuts, script commands and clearing on exit. The isolated settings checks exercise the French UI, position and preview delay, a disposable startup registry key, and a loopback release server.
