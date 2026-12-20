# Dot-source after dev.ps1 for distribution builds and their matching tests.
# rustc embeds source paths in panic locations, even with stripped symbols.
$cargoRoot = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
$env:CARGO_ENCODED_RUSTFLAGS = @(
    '-C', 'target-feature=+crt-static'
    "--remap-path-prefix=$HOME=/home/build"
    "--remap-path-prefix=$PSScriptRoot=/maccy"
    "--remap-path-prefix=$cargoRoot=/cargo"
) -join [char]31
