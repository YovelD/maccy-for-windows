#requires -Version 7.0
# Run the two Release implementations serially. Only temporary synthetic
# profiles are used. This does not run either interactive clipboard test.
[CmdletBinding()]
param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    . ./dev.ps1
    $checks = '../Checks/bin/Release/net481/Maccy.Checks.exe'
    foreach ($path in $checks, '../Maccy/bin/Release/net481/Maccy.exe', '../Maccy/bin/Release/net481/Maccy.Cli.exe') {
        if (!(Test-Path -LiteralPath $path -PathType Leaf)) {
            throw "Build the C# reference first. Missing $path."
        }
    }
    if (!$SkipBuild) {
        cargo build --locked --release --bins --example bench_cli
        if ($LASTEXITCODE) { throw 'Application build failed.' }
        cargo test --locked --release --lib --no-run
        if ($LASTEXITCODE) { throw 'Library test build failed.' }
    }
    $target = (cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json).target_directory
    if ($LASTEXITCODE -or !$target) { throw 'Could not locate the Cargo build directory.' }
    $bench = Join-Path $target 'release/examples/bench_cli.exe'
    $out = [IO.Directory]::CreateDirectory((Join-Path $target 'comparison')).FullName
    Write-Output "Results directory $out"
    & $checks --performance | Tee-Object -FilePath (Join-Path $out 'csharp.txt')
    if ($LASTEXITCODE) { throw 'WPF performance checks failed.' }
    cargo test --locked --release --lib -- --include-ignored --nocapture --test-threads=1 |
        Tee-Object -FilePath (Join-Path $out 'rust.txt')
    if ($LASTEXITCODE) { throw 'Rust tests or interoperability checks failed.' }
    & $bench --both | Tee-Object -FilePath (Join-Path $out 'processes.json')
    if ($LASTEXITCODE) { throw 'Process and CLI comparisons failed.' }
} finally {
    Pop-Location
}
