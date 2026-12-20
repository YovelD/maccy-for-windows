# Maccy for Windows user guide

## Install and run

Install [Maccy for Windows (Unofficial) from the Microsoft Store](https://apps.microsoft.com/detail/9n862vr5mks2) or download the [portable ZIP](https://github.com/YovelD/maccy-for-windows/releases/latest/download/Maccy-Windows.zip). Each edition keeps its own history and preferences. The version 3 portable app and CLI run on Windows x64 without .NET. Extract the archive and run `Maccy.exe` from the extracted folder.

Open Maccy, copy something, then press **Ctrl+Shift+C** to open your history. You can also click the Maccy icon in the notification area. Right-click the icon for preferences, capture controls, and Quit.

## Upgrading from version 2

1. Keep the same edition. For the Store edition, update through Microsoft Store. For the portable edition, disable launch at sign-in if enabled, quit Maccy from the tray, then unpack the new ZIP into a fresh folder. You can re-enable startup from the new folder.
2. Leave enough free space for both histories. On first launch, version 3 copies the previous encrypted history, pins and preferences into a separate profile. Wait for the import to finish. If an error appears, keep both folders and quit the old app before retrying.
3. Check your pins and privacy rules. Some .NET regular expressions are unsupported. An incompatible exclusion blocks capture until you correct it in **Preferences → Privacy**.

The two profiles evolve independently. Clearing or expiring items in one leaves the other intact. Returning to version 2 opens the original profile. Run only one version at a time. If you set `MACCY_HISTORY_DIRECTORY`, that folder is used directly and automatic import is disabled.

## Move the history window or keep it open

Drag the title or the empty space to the left of the top buttons, even if the title is hidden. You can move the window in every opening mode. Choose **Preferences → Appearance → Open history at → Last position** to restore the location the next time you open it.

Click the **pushpin beside the palette** to keep Maccy above other windows. Your search stays in place after a copy or paste. Place the cursor or select text in the destination field, then **Alt+click** an item to paste it there. The field regains focus after each paste, so you can paste several items in a row without clicking back into it. If **Paste automatically on selection** is enabled, a plain click pastes and Alt+click copies.

Click the pushpin again to restore automatic dismissal. **Esc** while Maccy has focus or the global shortcut hides the window. The pushpin stays enabled until you turn it off or quit Maccy.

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
| Open Smart Paste for the highlighted item | Ctrl+K |
| Move a pin up or down | Alt+Up / Alt+Down, or drag with the search field empty |
| Mark or unmark a stack item | Ctrl+Space or Ctrl+click |
| Toggle the attached preview | F2 |
| Delete the selection | Alt+Delete |
| Clear unpinned items | Ctrl+Shift+Delete |
| Clear all items, including pins | Ctrl+Shift+Backspace |
| Open preferences | Ctrl+, |
| Dismiss | Esc |

With **Paste automatically on selection** enabled, Enter pastes and Alt+Enter copies. By default Alt+Shift+Enter pastes plain text. With **Remove formatting by default** enabled, an ordinary paste omits formatting and Shift restores the original formatting for that paste. Copying an individual item retains its original formats. If Windows prevents automatic paste into the destination, the item stays on the clipboard for Ctrl+V. The Ctrl+V reminder appears only when **Notify when an item is copied from history** is enabled.

If Excel shows a moving border around a copied range, press Esc in Excel before choosing a history item. Excel can otherwise paste its own selected range. [Microsoft's Excel copy guide](https://support.microsoft.com/en-us/excel/move-or-copy-cells-rows-and-columns)

## History and privacy

- Captures Unicode text, HTML, RTF, file paths, PNG, GIF, JPEG, TIFF and Windows bitmaps. Whitespace-only plain text is skipped. When all capture types are enabled, Maccy also preserves companion MIME formats and selected self-contained Office formats. Each copy has a 128 MiB capture budget. If one format is too large, Maccy can still keep smaller representations. When a text exclusion cannot be checked because the text is too large, Maccy skips the copy.
- Keeps 200 unpinned entries by default. Preferences support limits from 1 to 999, three sort orders, pin placement, four search modes, and a configurable opening shortcut. An existing limit of 1,000 remains usable.
- A full history makes room for a new copy before ranking it, including with **Most copied**. A repeated copy updates its count and recency. A plain copy matching an existing rich entry retains its original formatting and pin.
- Version 3 encrypts clipboard payloads and the history index for the current Windows user with DPAPI. The portable profile is `%LOCALAPPDATA%\Maccy\History-Rust`. The Store profile is `History-Rust` in the package’s local app data. Version 2 uses the adjacent `History` folder. Ordinary clearing keeps pinned entries. The privacy settings can also empty the Windows clipboard when history is cleared, or remove unpinned entries at normal exit.
- Honors Windows clipboard-history exclusions and preserves the cloud-clipboard opt-out on restore. Use **Pause capture**, **Ignore next copy**, or the ignored process list for apps that do not mark sensitive copies.
- Alt+click the tray icon to pause or resume capture. Alt+Shift+click skips the next copy. Scripts can use `Maccy.Cli.exe capture` to read the state or add `pause`, `resume`, or `skip-next` to change it.

**Temporary history.** In **Preferences → Privacy**, enable **Delete unpinned items after their last copy**, enter a positive whole number and select hours, days, weeks or months. Days last 24 hours. Calendar months end on the corresponding date or the last day of a shorter month, using UTC. Saving a time limit immediately removes older unpinned entries and their stored payloads. Copying an item again or selecting it for reuse restarts its timer. Maccy checks at startup, when opening history and every 30 seconds while running. Pins are exempt. Expiration leaves the Windows clipboard and files saved elsewhere alone. This setting starts off.

**Presentation mode.** Turn this on before sharing your screen, using the history menu, tray menu or **Preferences → Privacy**. It starts off. A notice above the list explains why text and images are blurred, even when the title and footer are hidden. Moving the pointer over a row reveals it until the pointer leaves. Other rows stay blurred. The tray and row tooltips omit clipboard content, automatic previews stop and Smart Paste hides its preview until requested. F2 explicitly shows the selected item. Editing, filling in a template, typing in the search box and pasting can still show content. This visual setting does not stop capture or detect screen sharing.

## Smart Paste and dragging images

Select one item and press **Ctrl+K**, or use **Smart Paste** in the menu or preview. Move through actions with the arrow keys to preview the result. Choose **Copy** or **Paste**. Enter follows the automatic paste preference and Alt+Enter chooses the other action. Esc cancels. The original remains in history. Smart Paste uses the highlighted row even when other items are marked for a stack.

- For text, change case, collapse spaces, join lines, format JSON, generate a QR code or copy the text as a UTF-8 file. HTTP and HTTPS links also offer removal of common tracking parameters such as `utm_source`, `fbclid` and `gclid`. Review the result before using a signed link.
- For images, choose full size, half size, JPEG compression, recognized text when available, PNG as Base64 or QR decoding. Decoding shows the text without opening links. **Save as** exports a picture or generated QR code as PNG, JPEG or WebP. Images use a single frame.
- For copied files, choose full paths or names, one per line.

Drag a screenshot from its row or the F2 preview into File Explorer or an app that accepts file drops. Maccy offers a full-size PNG and a bitmap. Dropping a row on another pin in the same group with an empty search reorders pins. A drag and the text-file action use unencrypted temporary files in the Windows temporary directory. Paste or finish importing within two minutes. Maccy cleans up expired transfers periodically, on startup and at normal exit. A file saved or copied into a destination folder stays there.

## Templates and contextual pins

Pin a text item with **Alt+P**, then open **Preferences → Pins**, select the pin and click **Edit pin**. You can also double-click the pin in Preferences or select it in history and press **Ctrl+F2**. The editor saves the pin immediately. Enable **Use as a dynamic template** and enter a message such as `Hello {name}, your appointment is on {date} at {time}.` Save with **Ctrl+Enter**. Ordinary pins keep braces literally.

In **Preferences → Pins**, **Unpin** removes the pin, app priorities and template settings. The item becomes subject to the normal history limit and expiration rules. **Delete item** or the **Delete** key asks for confirmation before removing the entire entry from Maccy. These actions take effect immediately, even if you later cancel Preferences.

On reuse, Maccy inserts the local date and time using Windows regional settings. Other fields, such as `{name}` or `{project}`, prompt for input. Use letters, digits or underscores and start with a letter or underscore. Names are case-sensitive and limited to 40 characters. A paste stack prompts once per distinct name, up to 12, before changing the clipboard. The output is plain text. The saved template stays unchanged. CLI `get` reads the original. CLI `select` expands automatic fields and asks you to use the picker if a field needs input.

For any pin, click **+** beside the app field to add the active process, or enter names such as `outlook, WINWORD.exe`. Open Maccy from one of those apps to see matching pins first in the pin group, marked with the accent color. Other pins stay available. Manual order is preserved within each group. The saved order is used when no app matches. To paste a pin assigned to K, use **Alt+K**. Ctrl+K opens Smart Paste. Unpinning clears both options.

## Images, paste stacks, and pins

**Image search.** Maccy recognizes text in copied images on this PC using an installed Windows OCR language. Search for a word in the image to find it. Press F2 to see the picture, its original dimensions and byte size, its source, and its copy dates and count. Choose **Copy recognized text** to put the OCR result on the clipboard. The pane stays open as you navigate. Selecting the result copies the original image. Existing images are indexed when Maccy starts. If no OCR language is installed, add optical character recognition for a language in Windows Settings and restart Maccy.

**Preview while scrolling.** With F2 open, Maccy shows an available thumbnail first and loads the detailed picture when the selection settles. Pasting uses the original image. Closing the pane releases the detailed previews.

**Paste stacks.** Mark entries with Ctrl+Space or Ctrl+click in the order you want to paste them. You can search between marks. Click **Start stack** or press **Enter** to activate the stack. Press Ctrl+V once per item in the destination apps. With automatic paste enabled, the first item pastes immediately. A new copy or reopening the picker cancels the stack. You can also cancel it from the tray menu.

**Item editing.** Select a text clip or a pin and press Ctrl+F2 to edit it. Unpinned clips stay unpinned. Pins also have a shortcut field with letters and punctuation. Ctrl+Enter saves. Editing rich-text content converts it to plain text. Editing only the alias or shortcut preserves formatting. Alt+Up and Alt+Down change the order of pinned items. With an empty search you can also drag a pin onto another pin.

## Preferences

The interface follows the Windows display language. In **Preferences → General**, you can choose among 43 locales for the Windows interface, including Smart Paste, keyboard shortcuts and all preferences tabs. This tab also controls per-user launch at sign-in. Keep the executable in a stable location when enabling startup.

- **Privacy** controls text, image and file capture independently. The applications field takes process names with or without `.exe`. Turn on **Capture only from the listed apps** to use an allowlist. Add text exclusions as one regular expression per line and custom clipboard format exclusions as one registered name or numeric Windows format ID per line. Filters apply to new copies.
- **Shortcuts** lists the global opening shortcut, customizable history actions and fixed controls. Focus a field and press the desired keys, or press Backspace to clear it. You can assign an optional shortcut to presentation mode. To restore only the global shortcut, choose **Restore Ctrl+Shift+C** and save. **Reset all shortcuts** restores the global and history action defaults. Edit individual pin keys in **Pins**.
- Click the palette in the history window to change themes without clearing your search. You can also use **Appearance → History theme**. **System** follows the Windows app mode by default. Choose **Light**, **Dark**, **Sage** or **Plum** to keep a fixed palette. Windows high contrast takes priority.
- **Appearance → Maximum history image height** changes thumbnails already in history and new copies. The range is 1–200 Windows display units and the default is 40. Try 16 for compact rows. Images retain their proportions and pasting restores the original image.
- Uncheck **Appearance → Show item type icons** to hide the text, rich text, image and file symbols and reclaim their space. Pin markers stay visible. **Show source application icons** controls app icons separately.
- **Preview pane width** controls the larger preview. Drag the right edge of the attached F2 pane to save a new width. New profiles open the preview automatically after 1,500 ms. Resize the picker to set its preferred dimensions. In **Last position** mode, drag the title to set the location or reset it in Appearance.
- **Appearance** also controls the title, footer, search field visibility, search highlighting, whitespace marks, source application icons, hex swatches, and notification-area icon. With the search field hidden, typing still filters history. Windows shows the optional recent-copy text in the icon tooltip. Earlier entries can show a source icon when the originating process can be identified.
- **Updates** checks [the Windows releases](https://github.com/YovelD/maccy-for-windows/releases) by default. You can check manually or enable checking at launch and every 24 hours while Maccy is running. If you have the original 2.8.0 portable build, enter `YovelD/maccy-for-windows` under **Preferences → Updates** and click **Check for updates**. An available version links to its release page. You can also configure another distributor that publishes numeric version tags and an asset named `Maccy-Windows.zip`.

### Where to find the Maccy 2.8.0 preferences

| macOS pane | Windows equivalent |
| --- | --- |
| General | **General** has launch at sign-in, optional capture and selection notifications, sounds, search mode and paste behavior. **Shortcuts** lists global and history controls. **Updates** opens the Microsoft Store updates page in the Store edition or checks GitHub in the portable edition. |
| Pins | **Pins** lists pinned items and their app priorities. Double-click one to edit its alias, shortcut, content and template settings. |
| Appearance | **Appearance** has popup placement and display, image height, preview delay, highlighting, search visibility, title, source icons, swatches, whitespace, footer and tray options. Pin placement is in **General**. Windows displays recent-copy text on hover over the tray icon. |
| Storage | **General** shows the unpinned limit, disk usage and sort order. **Privacy** selects the content types to capture. |
| Ignore | **Privacy** has application inclusions and exclusions, text expressions and Windows clipboard format exclusions. Reset restores Maccy’s five named format exclusions. Windows clipboard-history opt-outs also apply. |
| Advanced | **Privacy** contains pause, clear on exit and clear system clipboard. The tray and CLI also control capture. |

Compared against the [Maccy 2.8.0 preferences source](https://github.com/p0deje/Maccy/tree/2.8.0/Maccy/Settings). Windows uses clipboard-change notifications, Windows process names and Windows clipboard formats.

See the [behavior comparison with macOS](PARITY.md) for remaining differences, test coverage and the versions that include these changes.

## PowerShell and other scripts

`Maccy.Cli.exe` uses the running user's Maccy instance and starts it in the background if necessary. Output is UTF-8 JSON. An invalid command or missing item returns a nonzero exit code. Item numbers start at one and follow the configured history order, including pins. A stable ID continues to identify an item when its position changes.

Open PowerShell in the folder containing `Maccy.Cli.exe`. To check whether capture is paused or the next copy will be skipped, run this command. It reads the capture status without reading any clips.

```powershell
.\Maccy.Cli.exe capture | ConvertFrom-Json
```

`get` returns the ID, title, kind, pin, text, file paths and native clipboard formats encoded as base64. With no argument it reads the picker selection if open, otherwise the first entry. Keep this output private. `select` restores the item and follows the automatic paste preference.

**Deletion commands take effect immediately without confirmation.** `delete` removes one item by number or ID. `clear` removes all unpinned items and `clear --all` also removes pins. Both clear commands can empty the Windows clipboard if you enabled that preference.
