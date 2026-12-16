# Build and test Maccy for Windows

This is an unofficial native Windows port of [Maccy 2.8.0](https://github.com/p0deje/Maccy/releases/tag/2.8.0). The Windows target translates the Swift history, sorting, search, and pinning behavior into C#. It uses WPF for the picker, Win32 for clipboard updates and shortcuts, and the original Maccy app icon. The upstream MIT license is included.

## Build and run

To build from source, install the .NET Framework 4.8.1 Developer Pack, a .NET 8 or newer SDK, and a Windows 10 or 11 SDK with versioned WinRT metadata. Run these commands from the repository root.

```powershell
dotnet build Maccy/Maccy.csproj -c Release
.\Maccy\bin\Release\net481\Maccy.exe
```

To build the Microsoft Store edition, see [Package and publish the MSIX](PUBLISHING.md). It targets Windows 11 22H2 or later, keeps its history in the package’s local app data, and uses Microsoft Store for updates and Windows Settings for startup.

## Verification

The checks exercise the upstream history and search cases, encrypted persistence, native clipboard-format conversion, and the WPF picker on a hidden test desktop.

```powershell
dotnet build Checks/Maccy.Checks.csproj -c Release
.\Checks\bin\Release\net481\Maccy.Checks.exe
```

Run `Maccy.Checks.exe --performance` to exercise the picker with 1,000 synthetic entries on a hidden desktop. It compares text, unavailable source icons and a mix of text and wide images. For each history it measures warm reopening with and without a repeated copy. It scrolls 100 steps immediately after opening, 200 while filtering and 200 after clearing the search. Search keeps keyboard focus, so the maximum includes any pause when the caret starts blinking. The timings include WPF layout and the wait for the dispatcher to become idle. They exclude saving the copies. The check also verifies virtualization, search, pin order, shortcuts and stack selection.

For native clipboard notification and round-trip checks, run the checks executable with `--clipboard` in an elevated terminal. This creates a separate window station and clipboard for test data. Windows requires elevation to create a named window station. The application itself runs as a standard user. The same native checks can run on an unlocked desktop with `--desktop-clipboard`. This option backs up the clipboard in memory and restores it if the test still owns it.

For an interactive end-to-end check, run the checks executable with `--office` on an unlocked desktop with Word and Excel installed. It launches the built Maccy executable with a temporary history, opens scratch documents, drives the picker and paste shortcuts, and checks the contents received by each application. It saves the existing clipboard in memory for restoration at the end. The interactive checks cover allowlists, text and format exclusions, formatting defaults, custom shortcuts, script commands and clearing on exit. The isolated settings checks exercise the French UI, position and preview delay, a disposable startup registry key, and a loopback release server.
