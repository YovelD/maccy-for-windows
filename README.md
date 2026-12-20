# Maccy for Windows

[![Latest release](https://img.shields.io/github/v/release/YovelD/maccy-for-windows?label=release)](https://github.com/YovelD/maccy-for-windows/releases/latest)
[![Portable downloads](https://img.shields.io/github/downloads/YovelD/maccy-for-windows/total?label=portable%20downloads)](https://github.com/YovelD/maccy-for-windows/releases)
[![MIT license](https://img.shields.io/github/license/YovelD/maccy-for-windows)](LICENSE)
[![Windows checks](https://github.com/YovelD/maccy-for-windows/actions/workflows/windows.yml/badge.svg?branch=main)](https://github.com/YovelD/maccy-for-windows/actions/workflows/windows.yml)

Press <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>C</kbd> to find a link, a paragraph or a screenshot you copied earlier. Type to filter your clipboard history, then press <kbd>Enter</kbd> to copy the selected item again.

Maccy for Windows is an independently maintained, **unofficial** Windows port of [Maccy for macOS](https://github.com/p0deje/Maccy).

<p align="center">
  <img src="docs/Demo.gif" alt="Searching clipboard history, pinning text, switching themes and resizing a photo with Smart Paste in Maccy for Windows">
</p>

## Install

| Choose an edition | Requirements | Getting started |
| --- | --- | --- |
| [![Get it from Microsoft Store](https://get.microsoft.com/images/en-us%20dark.svg)](https://apps.microsoft.com/detail/9n862vr5mks2) | Windows 11 22H2 or later | Install from the Store and let it handle updates. |
| **[Download the portable ZIP](https://github.com/YovelD/maccy-for-windows/releases/latest/download/Maccy-Windows.zip)** | Windows x64, no .NET runtime required | Extract the whole ZIP and run `Maccy.exe`. Check for updates in Preferences. |

**Upgrading from 2.x?** Stay with the same edition. For the portable ZIP, quit Maccy before extracting the new version into a fresh folder. On first launch, version 3 imports your encrypted history and preferences into a separate profile. The original stays on disk, even when you clear the new history. See the [upgrade guide](docs/GUIDE.md#upgrading-from-version-2).

## Work from the keyboard

| Default shortcut | What you can do |
| --- | --- |
| <kbd>Alt</kbd> + <kbd>Enter</kbd> | Paste directly into the app you were using. |
| <kbd>Alt</kbd> + <kbd>P</kbd> | Pin a frequently used clip. Drag pins to reorder them. |
| <kbd>F2</kbd> | Preview a clip or copy text recognized in an image by Windows OCR. |
| <kbd>Ctrl</kbd> + <kbd>F2</kbd> | Edit a text clip before reusing it. |
| <kbd>Ctrl</kbd> + <kbd>K</kbd> | Open Smart Paste to clean a link, reformat text, create or read a QR code, or convert an image. |
| <kbd>Ctrl</kbd> + <kbd>Space</kbd> | Mark items in order. Click **Start stack** or press Enter, then Ctrl+V once per remaining item. |

Drag an image from the history list to a folder or an attachment area to drop a PNG. Go to **Preferences → Pins** or press **Ctrl+F2** on a pin to prioritize it in specific applications or turn it into a [template](docs/GUIDE.md#templates-and-contextual-pins). In **Pins**, choose **Unpin** to return an item to regular history or **Delete item** to remove it from history after confirmation.

Drag the top bar to move Maccy. Click the pushpin beside the palette to keep the window on top while copying or pasting several items. Click it again to return to automatic dismissal.

Use the palette button to choose **System**, **Light**, **Dark**, **Sage** or **Plum**. In **Preferences → Appearance**, adjust thumbnail height or hide item type icons. The Windows interface and preferences are available in 43 locales.

The [user guide](docs/GUIDE.md) covers all shortcuts, search modes, preferences and PowerShell commands.

## Privacy

Maccy stores your history on this PC and encrypts it for your Windows account. Windows recognizes text in images locally. The portable edition can check GitHub for updates without sending clipboard contents.

Use **Pause capture** or **Ignore next copy** in the tray menu before copying sensitive information. You can also exclude apps and text patterns in **Preferences → Privacy**. See [history and privacy settings](docs/GUIDE.md#history-and-privacy) and the [Store edition privacy policy](Store/Listing/Privacy.txt).

For screen sharing, enable **Presentation mode** in the history menu. A notice above the list tells you when text and images are blurred. You can also choose an expiration period in hours, days, weeks or months in **Preferences → Privacy**. Both settings are off by default.

## Help and contributions

[Report a bug](https://github.com/YovelD/maccy-for-windows/issues/new?template=bug_report.yml) or [suggest a feature](https://github.com/YovelD/maccy-for-windows/issues/new?template=feature_request.yml). Issues are public, so use sample data in screenshots. [Report vulnerabilities privately](SECURITY.md).

To propose a code or documentation change, read the [contribution guide](CONTRIBUTING.md).

## Build from source

Version 3 is a native Rust app using Win32, Direct2D and DirectWrite. With [Rust stable and the Windows build tools](docs/BUILDING.md), run this command in PowerShell 7 from the repository root.

```powershell
./rust/package.ps1
```

The portable ZIP is in `rust/dist/`. See the [tests](docs/BUILDING.md#verification), [Store packaging guide](docs/PUBLISHING.md), [native implementation](rust/) and [F2 performance measurements](rust/docs/preview.md). The C# 2.9.1 implementation remains available in this repository for comparison.

## Credits and license

Maccy and this port are distributed under the [MIT license](LICENSE). The Windows port uses [artwork](Assets) and [translations](Translations) from [Maccy 2.8.0](https://github.com/p0deje/Maccy/tree/2.8.0) by Alex Rodionov and the Maccy contributors. The original Swift sources are available in the [macOS repository](https://github.com/p0deje/Maccy).

The demo uses Gorgo’s [public domain photograph of Moraine Lake](https://commons.wikimedia.org/wiki/File:Moraine_Lake_17092005.jpg).
