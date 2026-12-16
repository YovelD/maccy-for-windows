# Maccy for Windows

An unofficial Windows port of [Maccy](https://github.com/p0deje/Maccy), the keyboard-driven clipboard manager by Alex Rodionov. This port is based on Maccy 2.8.0 and uses a native Windows interface. Windows releases are maintained in this repository.

![Maccy for Windows searching clipboard history, pinning a link and switching themes](docs/Demo.gif)

## Get started

- **[Install from the Microsoft Store](https://apps.microsoft.com/detail/9n862vr5mks2)** on Windows 11 22H2 or later. The Store handles updates.
- **[Download the portable ZIP](https://github.com/YovelD/maccy-for-windows/releases/latest/download/Maccy-Windows.zip)**, extract it, and run `Maccy.exe`. Requires .NET Framework 4.8.1.

The two editions keep separate histories and preferences. To keep your existing history when updating, use the same edition.

Copy an item, then press **Ctrl+Shift+C** to search your history.

Use the palette button to switch between **Light**, **Dark**, **Sage** and **Plum**. **System** follows your Windows app colors by default.

Press **F2** to preview a copy or extract text from an image, and **Ctrl+F2** to edit a text clip. You can drag pins to reorder them and paste multiple items in sequence. Under **Preferences → Appearance**, adjust thumbnail height or turn off **Show item type icons** for a more compact list.

Clipboard history is encrypted for your Windows account. Shared controls use Maccy’s translations across 43 locales. Some Windows-specific labels fall back to English.

See the [Windows guide](Windows/README.md) for keyboard shortcuts, clipboard filters, PowerShell commands, build instructions and tests.

## Credits and license

Maccy and this port are distributed under the [MIT license](LICENSE). The Windows port uses [artwork](Windows/Assets) and [translations](Windows/Translations) from [Maccy 2.8.0](https://github.com/p0deje/Maccy/tree/2.8.0) by Alex Rodionov and the Maccy contributors. The original Swift sources are available in the [macOS repository](https://github.com/p0deje/Maccy).
