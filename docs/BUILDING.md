# Build and test Maccy for Windows

The [native Rust app and command-line client](../rust/) are the release targets for version 3. Both use the Windows x64 MSVC target and a statically linked C runtime. The C# reference remains available for compatibility tests.

## Build and run

Install Rust stable for x64 MSVC, the Visual Studio C++ build tools, a Windows SDK with x64 packaging tools and PowerShell 7. Start at the repository root.

```powershell
Set-Location rust
. ./dev.ps1
cargo build --locked --release --bins
./target/release/Maccy.exe
```

## Portable ZIP

From the repository root, run `./rust/package.ps1`. The script rebuilds with local paths remapped, verifies both executables and writes `rust/dist/Maccy-Windows.zip` and its SHA-256 file. Add `-LocalTest` to validate a test MSIX. For production, follow the [Store instructions](PUBLISHING.md).

For a GitHub release, set the version in [Cargo.toml](../rust/Cargo.toml), refresh the lockfile, run the checks and build from the commit to tag. Check the ZIP in an empty directory. Attach the ZIP and checksum to a stable numeric tag such as `v3.0.3`. Preserve the exact ZIP filename for the updater and verify the [public download](https://github.com/YovelD/maccy-for-windows/releases/latest/download/Maccy-Windows.zip).

## Verification

From the repository root in PowerShell 7, run the unit tests and static checks.

```powershell
Set-Location rust
. ./dev.ps1
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
```

For the extended synthetic suite, build the C# reference below first. From `rust/`, run `cargo test --locked --release --lib -- --include-ignored --test-threads=1` on an interactive Windows desktop with OCR installed. For separate live clipboard checks, read the [test precautions](../rust/tests/office/README.md).

## C# 2.9.1 reference

The remaining instructions cover the previous WPF app and its test tools. Use the Rust commands above for all version 3 releases.

To build from source, install the .NET Framework 4.8.1 Developer Pack, a .NET 8 or newer SDK, and a Windows 10 or 11 SDK with versioned WinRT metadata. Run these commands from the repository root.

```powershell
dotnet build Maccy/Maccy.csproj -c Release
.\Maccy\bin\Release\net481\Maccy.exe
```

To build the Microsoft Store edition, see [Package and publish the MSIX](PUBLISHING.md). It targets Windows 11 22H2 or later, keeps its history in the package’s local app data, and uses Microsoft Store for updates and Windows Settings for startup.

### Reference ZIP

From a Git checkout, run the following command in PowerShell 7. It builds the Release configuration, packages the two programs, their configuration files, the MIT license and a copy of the user guide, and writes a SHA-256 checksum. Links in the packaged guide point to the current commit.

```powershell
./scripts/Build-Portable.ps1
```

The files are `bin/Portable/Maccy-Windows.zip` and `bin/Portable/Maccy-Windows.zip.sha256`. Use `-OutputDirectory` to choose another folder. Use `-SkipBuild` only if you have already built this revision in Release mode.

## Translating the Windows interface

The Windows app embeds one UTF-8 `Windows.strings` file per language. Use [the English catalog](../Translations/en.lproj/Windows.strings) as the key list. Add each new label to all 43 catalogs in [Translations](../Translations), using the exact English source as the key. Preserve template tokens such as `{date}`, format fields such as `{0:N1}` and file filter patterns. The other tables in these folders are reference translations from the upstream macOS project.

The core checks compare the keys and placeholders in every language. The desktop checks also load the preferences, pin editor and Smart Paste controls in each language.

### Reference checks

The checks exercise the upstream history and search cases, encrypted persistence, native clipboard-format conversion, and the WPF picker on a hidden test desktop.

```powershell
dotnet build Checks/Maccy.Checks.csproj -c Release
.\Checks\bin\Release\net481\Maccy.Checks.exe
```

For a machine without an interactive desktop, run `.\Checks\bin\Release\net481\Maccy.Checks.exe --core` after building the checks. It exercises history, search, translation resources and clipboard format conversions using synthetic data. Use the full suite above to cover the UI, language detection, OCR and the command-line client on a Windows desktop.

[Windows checks](../.github/workflows/windows.yml) runs on branch pushes, pull requests and manual starts. It builds the app and runs the core tests, validates a local MSIX with the test identity and saves the portable ZIP and checksum as test artifacts for 14 days. The workflow has read-only repository access. It never creates tags, publishes releases or submits packages to the Store.

Run `Maccy.Checks.exe --performance` to exercise the picker with 1,000 synthetic entries on a hidden desktop. It compares text, unavailable source icons and a mix of text and wide images. For each history it measures warm reopening with and without a repeated copy. It scrolls 100 steps immediately after opening, 200 while filtering and 200 after clearing the search. Search keeps keyboard focus, so the maximum includes any pause when the caret starts blinking. The timings include WPF layout and the wait for the dispatcher to become idle. They exclude saving the copies. The check also verifies virtualization, search, pin order, shortcuts and stack selection.

For native clipboard notification and round-trip checks, run the checks executable with `--clipboard` in an elevated terminal. This creates a separate window station and clipboard for test data. Windows requires elevation to create a named window station. The application itself runs as a standard user. The same native checks can run on an unlocked desktop with `--desktop-clipboard`. This option backs up the clipboard in memory and restores it if the test still owns it.

For an interactive end-to-end check, run the checks executable with `--office` on an unlocked desktop with Word and Excel installed. It launches the built Maccy executable with a temporary history, opens scratch documents, drives the picker and paste shortcuts, and checks the contents received by each application. It saves the existing clipboard in memory for restoration at the end. The interactive checks cover allowlists, text and format exclusions, formatting defaults, custom shortcuts, script commands and clearing on exit. The isolated settings checks exercise the French UI, position and preview delay, a disposable startup registry key, and a loopback release server.
