# Contributing to Maccy for Windows

## Report a problem or suggest a feature

Search [existing issues](https://github.com/YovelD/maccy-for-windows/issues) first. If you open a [new issue](https://github.com/YovelD/maccy-for-windows/issues/new/choose), include your Windows version, Maccy version and edition. For bugs, describe the steps, what you expected and what happened.

Use made-up text and images in examples, screenshots and tests. Keep real clipboard contents and history files private. For suspected vulnerabilities, follow the [private reporting instructions](SECURITY.md).

## Submit a change

1. Fork the repository and create a branch from `main`.
2. Keep the change focused. For a bug fix, add a check that reproduces the problem when practical.
3. For the native app, install the [build prerequisites](docs/BUILDING.md#build-and-run) and run the default checks from the repository root in PowerShell.

   ```powershell
   Set-Location rust
   . ./dev.ps1
   cargo fmt --check
   cargo clippy --locked --all-targets -- -D warnings
   cargo test --locked --all-targets
   ```

   The [extended checks](docs/BUILDING.md#verification) cover compatibility with the C# reference, the picker, preferences, OCR and paste behavior.

4. Open a pull request from your branch to `YovelD/maccy-for-windows` on `main`. Explain what changed, link any related issue and describe what you tested.
