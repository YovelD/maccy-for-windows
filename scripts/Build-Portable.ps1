#requires -Version 7.0
[CmdletBinding()]
param(
    [switch]$SkipBuild,
    [string]$OutputDirectory = (Join-Path $PSScriptRoot '../bin/Portable')
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
$commit = & git -C $repoRoot rev-parse --verify HEAD
if ($LASTEXITCODE) { throw 'Run this script from a Git checkout to generate permanent documentation links.' }

if (!$SkipBuild) {
    & dotnet build (Join-Path $repoRoot 'Maccy/Maccy.csproj') -c Release
    if ($LASTEXITCODE) { throw 'Release build failed.' }
}
$build = Join-Path $repoRoot 'Maccy/bin/Release/net481'
$files = 'Maccy.exe', 'Maccy.exe.config', 'Maccy.Cli.exe', 'Maccy.Cli.exe.config', 'LICENSE'

# The portable archive only includes the guide. Resolve links to other files at this revision.
$docs = [uri]"https://github.com/YovelD/maccy-for-windows/blob/$commit/docs/"
$guide = Get-Content -Raw -LiteralPath (Join-Path $repoRoot 'docs/GUIDE.md')
$guide = $guide -replace '\]\((?![a-z][\w+.-]*:|[#/])([^\s)]+)\)', {
    '](' + [uri]::new($docs, $_.Groups[1].Value).AbsoluteUri + ')'
}

$output = [IO.Directory]::CreateDirectory($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)).FullName
$destination = Join-Path $output 'Maccy-Windows.zip'
$candidate = Join-Path $output ([IO.Path]::GetRandomFileName())
try {
    $zip = [IO.Compression.ZipFile]::Open($candidate, 'Create')
    try {
        foreach ($name in $files) {
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, (Join-Path $build $name), $name)
        }
        $writer = [IO.StreamWriter]::new($zip.CreateEntry('README.md').Open())
        try { $writer.Write($guide) } finally { $writer.Dispose() }
    } finally { $zip.Dispose() }

    $zip = [IO.Compression.ZipFile]::OpenRead($candidate)
    try {
        foreach ($name in ($files + 'README.md')) {
            if (!$zip.GetEntry($name).Length) { throw "Missing or empty archive entry: $name" }
        }
    } finally { $zip.Dispose() }

    $hash = (Get-FileHash -LiteralPath $candidate -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText("$candidate.sha256", "$hash  Maccy-Windows.zip`n")
    [IO.File]::Move($candidate, $destination, $true)
    [IO.File]::Move("$candidate.sha256", "$destination.sha256", $true)
    Write-Output $destination "$destination.sha256"
} finally {
    [IO.File]::Delete($candidate)
    [IO.File]::Delete("$candidate.sha256")
}
