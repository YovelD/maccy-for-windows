#requires -Version 7.0
<#
    .\package.ps1                           Builds the portable x64 ZIP
    .\package.ps1 -LocalTest                Also builds a test-identity MSIX
    .\package.ps1 -IdentityName ... -Publisher ... -PublisherDisplayName ... -DisplayName ...
                                             Also builds an unsigned Partner Center MSIX
#>
[CmdletBinding(DefaultParameterSetName = 'Portable')]
param(
    [Parameter(Mandatory, ParameterSetName = 'Test')][switch]$LocalTest,
    [Parameter(Mandatory, ParameterSetName = 'Store')][ValidatePattern('^[a-zA-Z0-9.-]{3,50}$')][string]$IdentityName,
    [Parameter(Mandatory, ParameterSetName = 'Store')][ValidateNotNullOrEmpty()][string]$Publisher,
    [Parameter(Mandatory, ParameterSetName = 'Store')][ValidateNotNullOrEmpty()][string]$PublisherDisplayName,
    [Parameter(Mandatory, ParameterSetName = 'Store')][ValidateNotNullOrEmpty()][string]$DisplayName,
    [switch]$SkipBuild,
    [string]$OutputDirectory = (Join-Path $PSScriptRoot 'dist')
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$output = [IO.Directory]::CreateDirectory($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)).FullName
$mode = $PSCmdlet.ParameterSetName
$target = 'x86_64-pc-windows-msvc'

function Assert-NativeBinary([string]$Path, [string]$Subsystem) {
    $stream = [IO.File]::OpenRead($Path)
    try {
        $pe = [Reflection.PortableExecutable.PEReader]::new($stream)
        try {
            $headers = $pe.PEHeaders
            if ($headers.CoffHeader.Machine -ne 'Amd64' -or $headers.CorHeader -or
                $headers.PEHeader.Subsystem -ne $Subsystem) {
                throw "Expected a native x64 $Subsystem executable at $Path."
            }
        } finally { $pe.Dispose() }
    } finally { $stream.Dispose() }
}

function Write-CrateNotices($Metadata, [string]$Path) {
    # Include the exact license and attribution files from the locked Windows
    # dependency graph. This also covers dual-licensed and build-time crates.
    $writer = [IO.StreamWriter]::new($Path)
    try {
        $writer.WriteLine('Maccy for Windows, third-party notices')
        $writer.WriteLine('Artwork and translations from Maccy by Alex Rodionov and contributors. See LICENSE.')
        foreach ($package in $Metadata.packages | Sort-Object name, version) {
            if ($package.id -eq $Metadata.resolve.root) { continue }
            $directory = Split-Path -Parent $package.manifest_path
            $files = Get-ChildItem -LiteralPath $directory -File |
                Where-Object Name -Match '^(license|licence|copying|copyright|notice|unlicense)([-_.]|$)' |
                Sort-Object Name
            if (!$files) { throw "No license found for $($package.name) $($package.version)." }
            $writer.WriteLine()
            $writer.WriteLine(('=' * 76))
            $writer.WriteLine("$($package.name) $($package.version)    $($package.license)")
            $writer.WriteLine($package.repository)
            foreach ($file in $files) {
                $writer.WriteLine()
                $writer.WriteLine($file.Name)
                $writer.WriteLine([IO.File]::ReadAllText($file.FullName))
            }
        }
    } finally { $writer.Dispose() }
}

function Write-StoreArt([string]$Layout) {
    Add-Type -AssemblyName System.Drawing
    $assets = [IO.Directory]::CreateDirectory((Join-Path $Layout 'Assets')).FullName
    $art = [Drawing.Image]::FromFile((Join-Path $repo 'Assets/AppIcon.png'))
    try {
        foreach ($asset in @{ StoreLogo = 50; Square44x44Logo = 44; Square150x150Logo = 150 }.GetEnumerator()) {
            $size = $asset.Value
            $bitmap = [Drawing.Bitmap]::new($size, $size)
            try {
                $graphics = [Drawing.Graphics]::FromImage($bitmap)
                try {
                    $graphics.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                    $graphics.DrawImage($art, 0, 0, $size, $size)
                } finally { $graphics.Dispose() }
                $bitmap.Save((Join-Path $assets ($asset.Key + '.png')), [Drawing.Imaging.ImageFormat]::Png)
            } finally { $bitmap.Dispose() }
        }
    } finally { $art.Dispose() }
}

function Assert-Archive([string]$Path, [string[]]$Names, [string]$ReleaseDirectory) {
    $zip = [IO.Compression.ZipFile]::OpenRead($Path)
    try {
        foreach ($name in $Names) {
            if (!$zip.GetEntry($name).Length) { throw "Missing or empty entry $name in $Path." }
        }
        foreach ($name in 'Maccy.exe', 'Maccy.Cli.exe') {
            $binary = if ($name -eq 'Maccy.Cli.exe') { 'maccy-cli.exe' } else { $name }
            $expectedHash = (Get-FileHash -LiteralPath (Join-Path $ReleaseDirectory $binary) -Algorithm SHA256).Hash
            $stream = $zip.GetEntry($name).Open()
            try {
                if ((Get-FileHash -InputStream $stream -Algorithm SHA256).Hash -ne $expectedHash) {
                    throw "Release binary mismatch for $name in $Path."
                }
            } finally { $stream.Dispose() }
        }
    } finally { $zip.Dispose() }
}

function Write-Package([string]$Path) {
    $name = Split-Path -Leaf $Path
    $to = Join-Path $output $name
    $hash = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText("$Path.sha256", "$hash  $name" + [Environment]::NewLine)
    [IO.File]::Move($Path, $to, $true)
    [IO.File]::Move("$Path.sha256", "$to.sha256", $true)
    Write-Output $to "$to.sha256"
}

if ($mode -ne 'Portable') {
    [xml]$manifest = Get-Content -Raw -LiteralPath (Join-Path $repo 'Store/AppxManifest.xml')
    if ($mode -eq 'Store') {
        foreach ($field in 'IdentityName', 'Publisher', 'PublisherDisplayName', 'DisplayName') {
            $value = $PSBoundParameters[$field]
            if ([string]::IsNullOrWhiteSpace($value) -or $value -match '^\s*<.*>\s*$') {
                throw "Use the exact value of $field from Partner Center."
            }
        }
        if ($IdentityName -eq $manifest.Package.Identity.Name -or $Publisher -eq $manifest.Package.Identity.Publisher) {
            throw 'The test identity is reserved for -LocalTest.'
        }
        $manifest.Package.Identity.SetAttribute('Name', $IdentityName)
        $manifest.Package.Identity.SetAttribute('Publisher', $Publisher)
        $manifest.Package.Properties.DisplayName = $DisplayName
        $manifest.Package.Properties.PublisherDisplayName = $PublisherDisplayName
        $manifest.Package.Applications.Application.VisualElements.SetAttribute('DisplayName', $DisplayName)
        $manifest.SelectSingleNode('//*[local-name()="StartupTask"]').SetAttribute('DisplayName', $DisplayName)
    }
    $sdk = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots').KitsRoot10
    $makeAppx = Get-ChildItem -LiteralPath (Join-Path $sdk 'bin') -Directory |
        Where-Object Name -Match '^10\.0\.\d+\.\d+$' |
        Sort-Object { [version]$_.Name } -Descending |
        ForEach-Object { Join-Path $_.FullName 'x64/makeappx.exe' } |
        Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } |
        Select-Object -First 1
    if (!$makeAppx) { throw 'Install Windows SDK x64 packaging tools.' }
}

$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location -LiteralPath $PSScriptRoot
try {
    . ./dev.ps1
    if (!(rustc -vV | Select-String -SimpleMatch "host: $target")) {
        throw "Use the stable $target toolchain."
    }
    if (!$SkipBuild) {
        . ./release-env.ps1
        cargo build --release --bins --locked
        if ($LASTEXITCODE) { throw 'Rust release build failed.' }
    }
    $metadata = cargo metadata --format-version 1 --locked --offline --filter-platform $target | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Could not inspect Cargo.lock. Run a locked release build first.' }
    $project = $metadata.packages | Where-Object id -EQ $metadata.resolve.root
    if ($project.version -notmatch '^\d+\.\d+\.\d+$') { throw 'A three-part numeric version is required.' }
    $version = "$($project.version).0"
    $release = Join-Path $metadata.target_directory 'release'
    Assert-NativeBinary (Join-Path $release 'Maccy.exe') 'WindowsGui'
    Assert-NativeBinary (Join-Path $release 'maccy-cli.exe') 'WindowsCui'

    $work = [IO.Directory]::CreateDirectory((Join-Path $output ([guid]::NewGuid().ToString('N')))).FullName
    try {
        $layout = [IO.Directory]::CreateDirectory((Join-Path $work 'layout')).FullName
        Copy-Item -LiteralPath (Join-Path $release 'Maccy.exe') -Destination $layout
        Copy-Item -LiteralPath (Join-Path $release 'maccy-cli.exe') -Destination (Join-Path $layout 'Maccy.Cli.exe')
        Copy-Item -LiteralPath (Join-Path $repo 'LICENSE') -Destination $layout
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'README.md') -Destination $layout
        $guide = [IO.File]::ReadAllText((Join-Path $repo 'docs/GUIDE.md'))
        $guide = $guide.Replace('](PARITY.md)', "](https://github.com/YovelD/maccy-for-windows/blob/v$($project.version)/docs/PARITY.md)")
        [IO.File]::WriteAllText((Join-Path $layout 'GUIDE.md'), $guide)
        Write-CrateNotices $metadata (Join-Path $layout 'THIRD-PARTY-NOTICES.txt')

        $expected = @('Maccy.exe','Maccy.Cli.exe','README.md','GUIDE.md','LICENSE','THIRD-PARTY-NOTICES.txt')
        $libraryNotices = Join-Path (rustc --print sysroot) 'share/doc/rust/COPYRIGHT-library.html'
        if (Test-Path -LiteralPath $libraryNotices -PathType Leaf) {
            Copy-Item -LiteralPath $libraryNotices -Destination $layout
            $expected += 'COPYRIGHT-library.html'
        }
        $portable = Join-Path $work 'Maccy-Windows.zip'
        [IO.Compression.ZipFile]::CreateFromDirectory($layout, $portable)
        Assert-Archive $portable $expected $release
        if ($mode -ne 'Portable') {
            Write-StoreArt $layout
            Copy-Item -LiteralPath (Join-Path $repo 'Store/Listing/Privacy.txt') -Destination $layout
            $manifest.Package.Identity.SetAttribute('Version', $version)
            $manifest.Package.Identity.SetAttribute('ProcessorArchitecture', 'x64')
            $manifest.Save((Join-Path $layout 'AppxManifest.xml'))
            $flavor = if ($LocalTest) { 'LocalTest' } else { 'Store' }
            $msix = Join-Path $work "Maccy-$($flavor)_$($version)_x64.msix"
            & $makeAppx pack /d $layout /p $msix /h SHA256
            if ($LASTEXITCODE) { throw 'MakeAppx package validation failed.' }
            Assert-Archive $msix ($expected + @('AppxManifest.xml','Privacy.txt','AppxBlockMap.xml')) $release
            Write-Package $msix
        }
        Write-Package $portable
    } finally {
        if ((Split-Path -Parent $work) -eq $output -and (Split-Path -Leaf $work) -match '^[0-9a-f]{32}$') {
            Remove-Item -LiteralPath $work -Recurse -Force
        }
    }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
    Pop-Location
}
