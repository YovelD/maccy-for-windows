# Differences from Maccy 2.8.0 for macOS

Both Windows editions use Maccy 2.8.0 as their upstream baseline. Several upstream release highlights concern previews, pin shortcuts, drag-and-drop and accessibility. [Official release notes](https://github.com/p0deje/Maccy/releases/tag/2.8.0)

## Windows v2.9.1

Image thumbnails now appear when you first open history, search for an image or clear a search. You no longer need to reopen the history window to see a missing thumbnail.

## Windows v2.9.0

Press **Ctrl+K** for Smart Paste, drag screenshots into other apps, or keep the history window above your work to paste several items into the same field. Drag the title bar to reposition the window. Preferences now lets you edit, unpin or delete pins, turn text pins into templates, and prioritize pins for specific apps.

Presentation mode blurs history and displays a reminder while active. Optional expiration removes unpinned items after a chosen number of hours, days, weeks or months. Both options start turned off. The Windows interface and preferences include 43 languages.

## Windows v2.8.4

The palette button changes the history window, menus and preview without clearing the search. System follows the Windows app mode. Light, Dark, Sage and Plum are also available under **Preferences → Appearance**. Windows high contrast takes priority.

## Windows v2.8.3

The history picker reuses unchanged rows, scrolls by pixel and loads source icons and larger thumbnails in the background. The search field keeps keyboard focus and the Windows caret blink interval while avoiding a rendering pause on opening. The [performance check](BUILDING.md#verification) exercises 1,000 entries before, during and after a search.

## Windows portable v2.8.2

The [v2.8.2 portable release](https://github.com/YovelD/maccy-for-windows/releases/tag/v2.8.2) includes the following changes. The original Store 2.8.1.0 package predates this work.

| Workflow | Windows implementation and remaining limits |
| --- | --- |
| History appearance | **Preferences → Appearance** controls thumbnail height and preview width. You can hide item type icons independently of application icons. Pins keep their markers. |
| History retention and editing | A fresh copy displaces an older unpinned item even under **Most copied**. Ctrl+F2 and the preview editor accept unpinned text and rich text. Editing content preserves the ID and copy history. Changing only an alias preserves the original formats. |
| Attached preview | F2 toggles the pane while the list stays active. It shows the source when available, both copy times, copy count, original image dimensions and image representation size. Its edge can be dragged to save a new width. |
| OCR | **Copy recognized text** copies the OCR result in one step and retains the cloud-clipboard opt-out. Selecting the image still restores the original. When multiple Windows OCR languages are installed, Maccy can use offline language detection on its first transcription and retry with a matching installed recognizer. Windows OCR and Apple Vision can still produce different results. |
| Pins and navigation | Drag pins with the search field empty, or use Alt+Up/Down. New pins get a random available key. The nine upstream punctuation choices are supported. Hover, Ctrl+N/P, Ctrl+U and Page Up/Down work in the list. Arrow keys also reach the footer action and history menu. Windows reserves native editing shortcuts and has different keyboard layouts. |
| Search | The fuzzy matcher uses the pinned Fuse version’s character masks, location penalty and 0.7 threshold. It highlights matching text elements and handles patterns beyond the 64-bit mask. Regex uses .NET. Unicode segmentation and OCR text can affect cross-platform results. [Upstream matcher](https://github.com/krisk/fuse-swift/blob/26ba868691b2d8b7bf2b1322951eb591be70ccca/Fuse/Classes/Fuse.swift) |
| Clipboard formats | JPEG, TIFF and GIF join the existing image formats. Qualified copies can retain self-contained MIME data, CSV, BIFF and XML Spreadsheet alongside primary formats. Auxiliary capture requires all content types to be enabled. Whitespace-only plain text is skipped. A rich-only copy retains its formats when no plain representation exists. Each capture has a 128 MiB budget and tries smaller alternatives when a format is too large. Windows shell handles and platform-specific Apple clipboard types have different semantics. |
| Feedback and language | General preferences include opt-in capture and selection notifications and sounds. Keyboard selection raises a Windows UI Automation announcement. Shared controls use the upstream localization tables across 43 locales. Windows-specific strings fall back to English where a translation is missing. Notification settings and assistive technology remain OS-specific. |
| System integration | The picker can use the tray icon bounds returned by the Windows shell, with a work-area fallback. Capture uses Windows clipboard notifications. Windows retains its CLI, Store and portable update channels, and enabled multi-item paste stacks. |

The regression suites exercise encrypted persistence, actual WPF controls, keyboard-driven editing, OCR, native clipboard formats, and pasting between scratch Word and Excel documents. The language detector recognized a French fixture. A separate compatibility check opened synthetic encrypted history with both the submitted Store executable and the new executable, including a JPEG with a plain-text representation. Manual screen-reader listening, every keyboard layout and a side-by-side macOS run are outside this verification.

## Earlier builds: Store 2.8.1.0 and portable preferences preview

| Workflow | macOS 2.8.0 | Windows |
| --- | --- | --- |
| Keep a newly copied item when history is full | Makes space among existing unpinned items before inserting the new item. | Ranks the new item together with existing ones before trimming. With **Most copied**, frequently reused items can crowd out every new one. [Mac history](https://github.com/p0deje/Maccy/blob/2.8.0/Maccy/Observables/History.swift) · [Windows history](../Maccy/History.cs) |
| Edit an ordinary text clip | The preview toolbar opens an editor for eligible items, including unpinned text. | Editing requires pinning the item first. [Mac toolbar](https://github.com/p0deje/Maccy/blob/2.8.0/Maccy/Views/ToolbarView.swift) · [Windows editor entry point](../Maccy/Controller.cs) |
| Inspect an item | The preview shows the source app when available, first and last copy times, copy count, and image dimensions and size. Users can toggle the attached pane and keep navigating. | The delayed preview shows content. F2 opens a separate modal window. The source name can appear in the row tooltip, but the preview omits the copy statistics and image measurements. The thumbnail height control in the portable preview changes display size only. [Mac preview](https://github.com/p0deje/Maccy/blob/2.8.0/Maccy/Views/PreviewItemView.swift) · [Windows preview](../Maccy/Controller.cs) |
| Copy text from a picture | A toolbar button copies recognized text in one action. Apple Vision uses automatic language detection. | Users can select and copy text from the **Recognized text** tab. Windows OCR chooses an installed recognizer from the user's language profile, with an installed-language fallback. Recognition can differ for the same image. [Mac toolbar](https://github.com/p0deje/Maccy/blob/2.8.0/Maccy/Views/ToolbarView.swift) · [Mac OCR](https://github.com/p0deje/Maccy/blob/2.8.0/Maccy/Models/HistoryItem.swift) · [Windows OCR](../Maccy/ImageOcr.cs) |
| Reorder pins and assign shortcuts | Supports dragging pins with an empty search and assigning punctuation keys such as brackets and slash. A new pin gets a random available key. | Alt+Up/Down reorders pins. New pins use the first available key from a fixed set of 18 letters. Punctuation shortcuts and dragging pins are absent. [Mac pins](https://github.com/p0deje/Maccy/blob/2.8.0/Maccy/Views/PinsView.swift) · [Mac shortcut choices](https://github.com/p0deje/Maccy/blob/2.8.0/Maccy/Models/HistoryItem.swift) · [Windows pins](../Maccy/History.cs) |
| Navigate history and search | Hover can select rows. Ctrl+N/P navigate, Page Up/Down jump to the first/last item, and Ctrl+U clears the query. Keyboard navigation can include footer actions. | Up/Down and clicks are the primary selection controls. The Mac navigation commands and hover-to-select behavior have no equivalent bindings in the Windows picker. [Mac key bindings](https://github.com/p0deje/Maccy/blob/2.8.0/Maccy/KeyChord.swift) · [Mac hover](https://github.com/p0deje/Maccy/blob/2.8.0/Maccy/Views/HoverSelectionModifier.swift) · [Windows picker](../Maccy/Picker.xaml.cs) |
| Find approximate or regex matches | Fuzzy search uses Fuse. Regular expressions use Apple's string APIs. | Uses a separate fuzzy implementation and .NET regular expressions. A fuzzy query longer than 63 UTF-16 code units takes a literal-substring path. Identical rankings and highlights should not be assumed. [Mac search](https://github.com/p0deje/Maccy/blob/2.8.0/Maccy/Search.swift) · [Windows search](../Maccy/Search.cs) |
| Capture rich clipboard contents | Once a copy qualifies, Maccy retains eligible pasteboard representations, with specific exclusions. Handles Apple image types and Universal Clipboard image files. Skips whitespace-only plain-text items. | Retains a fixed set of formats: Unicode text, HTML, RTF, file drops, PNG and Windows DIB bitmaps. Skips an entire copy if its supported payload exceeds 32 MiB. A plain-text copy consisting of spaces can enter history. Application-specific representations can be lost on restore. [Mac capture](https://github.com/p0deje/Maccy/blob/2.8.0/Maccy/Clipboard.swift) · [Windows capture](../Maccy/WindowsClipboard.cs) |
| Paste a rich-only item as plain text | When no plain-string representation exists, the remove-formatting path retains the original formats. | Can derive plain text from RTF or HTML and put that on the clipboard. [Mac format handling](https://github.com/p0deje/Maccy/blob/2.8.0/Maccy/Clipboard.swift) · [Windows format handling](../Maccy/Clip.cs) |
| Use screen readers, notifications or other languages | Includes VoiceOver-specific announcements and actions, notifications and sounds for capture and selection when enabled, and 43 settings localization directories. | Has WPF accessibility labels and automation controls. Equivalent Narrator behavior has not been verified. Tray notices cover events such as errors and available portable updates. The interface offers English and French. [Mac accessibility](https://github.com/p0deje/Maccy/blob/2.8.0/Maccy/VoiceOver.swift) · [Mac notifications](https://github.com/p0deje/Maccy/blob/2.8.0/Maccy/Notifier.swift) · [Windows UI](../Maccy/Picker.xaml) · [Windows languages](../Maccy/Localization.cs) |
| Paste several marked items | The tagged release contains paste-stack code, but its multi-selection flag is disabled and the stack-start routine checks that flag. | Multi-item paste stacks are enabled. This is a Windows extension relative to the official 2.8.0 release. [Mac feature flag](https://github.com/p0deje/Maccy/blob/2.8.0/Maccy/Observables/AppState.swift) · [Mac stack guard](https://github.com/p0deje/Maccy/blob/2.8.0/Maccy/Observables/History.swift) · [Windows picker](../Maccy/Picker.xaml.cs) |

Other platform differences include Apple Shortcuts versus the Windows CLI, configurable polling versus Windows clipboard-change notifications, and the menu-bar label versus a notification-area tooltip. The Windows notification-area popup position uses the monitor work area rather than the precise icon bounds. Store updates run through Microsoft Store, while the portable edition uses GitHub releases. [Mac automation](https://github.com/p0deje/Maccy/tree/2.8.0/Maccy/Intents) · [Mac placement](https://github.com/p0deje/Maccy/blob/2.8.0/Maccy/PopupPosition.swift) · [Windows placement](../Maccy/Picker.xaml.cs) · [Windows CLI](../Cli/Program.cs)

## Earlier Store package and portable preview (2.8.1)

The submitted MSIX predates the new controls for image height, preview width, search highlighting, whitespace marks, source icons, hex swatches, search-field visibility, title, footer and tray appearance. The portable preview adds those controls. Both editions already had image recognition, pin editing and paste stacks. [Windows preference guide](GUIDE.md#where-to-find-the-maccy-280-preferences)

## Verification of the earlier binaries

The macOS findings come from the tagged source and release notes. The Windows checks below loaded the actual executable from each archive and used disposable history folders with synthetic data. They did not read the user's clipboard. A side-by-side macOS runtime test, exhaustive clipboard-format testing, and a Narrator/VoiceOver comparison remain outstanding.

| Probe | Result in both Windows binaries |
| --- | --- |
| Set the history limit to 2, sort by most copied, then copy A, A, A, B, B, C | History contains A and B. C is dropped. The macOS insertion order in source retains A and C for this example. |
| Try to edit an unpinned entry through the history editor, then enumerate pin keys | Edit rejected. Available keys are `bdefghijklmnorstuy`. |
| Restore an RTF-only item with remove-formatting enabled | The resulting format is plain text. |
| Inspect the Windows capture limit in both binaries | 33,554,432 bytes (32 MiB). |
