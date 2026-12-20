#requires -Version 7.0
# Explicit opt-in only. These tests use the interactive Windows clipboard.
[CmdletBinding()]
param(
    [switch]$DesktopClipboard,
    [switch]$Stacks,
    [switch]$Office,
    [switch]$SkipBuild
)
$ErrorActionPreference = 'Stop'
if (!$DesktopClipboard) {
    throw 'Pass -DesktopClipboard to run against the Windows clipboard. Read tests/office/README.md first.'
}
function Assert-TestSessionIdle {
    $busy = Get-Process -Name Maccy,WINWORD,EXCEL -ErrorAction SilentlyContinue |
        Where-Object { $_.ProcessName -ne 'EXCEL' -or $_.MainWindowHandle -ne 0 }
    if ($busy) { throw 'Close Word, Excel and Maccy before running the paste tests.' }
}
Push-Location -LiteralPath $PSScriptRoot
try {
    Assert-TestSessionIdle
    if (!$SkipBuild) {
        . ./dev.ps1
        cargo build --locked --release --bins --example native
        if ($LASTEXITCODE) { throw 'Rust build failed.' }
        if ($Office -or $Stacks) {
            dotnet build ./tests/office/Office.csproj -c Release --nologo -v:q
            if ($LASTEXITCODE) { throw 'Office test build failed.' }
        }
    }
    $native = './target/release/examples/native.exe'
    $picker = './target/release/Maccy.exe'
    $adapter = './tests/office/bin/Release/net481/Maccy.Checks.exe'
    $files = @($native, $picker, './target/release/maccy-cli.exe')
    if ($Office -or $Stacks) { $files += $adapter }
    foreach ($file in $files) {
        if (!(Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing $file" }
    }
    Assert-TestSessionIdle
    Write-Output 'Starting Win32 and RichEdit paste checks'
    & $native --desktop-clipboard
    if ($LASTEXITCODE) { throw 'Win32 paste test failed.' }
    if ($Stacks) {
        Assert-TestSessionIdle
        & $adapter --stacks $picker | Tee-Object -Variable stackTranscript
        if ($LASTEXITCODE) { throw 'Stack paste test failed.' }
        if (@($stackTranscript -match 'OK  Original desktop clipboard restored').Count -ne 2) {
            throw 'Both stack modes must confirm clipboard restoration.'
        }
    }
    if ($Office) {
        Assert-TestSessionIdle
        & $adapter --office $picker | Tee-Object -Variable transcript
        if ($LASTEXITCODE) { throw 'Office paste test failed.' }
        if (!($transcript -match 'OK  Original desktop clipboard restored')) {
            throw 'Clipboard ownership changed. Restoration was not confirmed.'
        }
    }
} finally {
    Pop-Location
}
