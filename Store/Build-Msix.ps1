#requires -Version 7.0
[CmdletBinding(DefaultParameterSetName = 'Store')]
param(
    [Parameter(Mandatory, ParameterSetName = 'Test')][switch]$LocalTest,
    [Parameter(Mandatory, ParameterSetName = 'Store')][ValidatePattern('^[a-zA-Z0-9.-]{3,50}$')][string]$IdentityName,
    [Parameter(Mandatory, ParameterSetName = 'Store')][ValidateNotNullOrEmpty()][string]$Publisher,
    [Parameter(Mandatory, ParameterSetName = 'Store')][ValidateNotNullOrEmpty()][string]$PublisherDisplayName,
    [Parameter(Mandatory, ParameterSetName = 'Store')][ValidateNotNullOrEmpty()][string]$DisplayName,
    [string]$OutputDirectory = (Join-Path $PSScriptRoot '../bin/Store')
)

$ErrorActionPreference = 'Stop'
$repoRoot = (Get-Item -LiteralPath $PSScriptRoot).Parent.FullName
$sdkRoot = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots').KitsRoot10
$makeAppx = Get-ChildItem (Join-Path $sdkRoot 'bin') -Directory |
    Where-Object { $_.Name -match '^10\.0\.\d+\.\d+$' } |
    Sort-Object { [version]$_.Name } -Descending |
    ForEach-Object { Join-Path $_.FullName 'x64/makeappx.exe' } |
    Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } |
    Select-Object -First 1
if (!$makeAppx) { throw 'Install the Windows 10 or 11 SDK with the x64 packaging tools.' }

[xml]$manifest = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'AppxManifest.xml')
if (!$LocalTest) {
    foreach ($field in 'IdentityName', 'Publisher', 'PublisherDisplayName', 'DisplayName') {
        $value = $PSBoundParameters[$field]
        if ([string]::IsNullOrWhiteSpace($value) -or $value -match '^\s*<.*>\s*$') {
            throw "Replace the $field placeholder with the exact value from Partner Center."
        }
    }
    if ($IdentityName -eq $manifest.Package.Identity.GetAttribute('Name') -or $Publisher -eq $manifest.Package.Identity.GetAttribute('Publisher')) {
        throw 'Use the identity and publisher from Product identity in Partner Center.'
    }
    $manifest.Package.Identity.SetAttribute('Name', $IdentityName)
    $manifest.Package.Identity.SetAttribute('Publisher', $Publisher)
    $manifest.Package.Properties.DisplayName = $DisplayName
    $manifest.Package.Properties.PublisherDisplayName = $PublisherDisplayName
    $manifest.Package.Applications.Application.VisualElements.SetAttribute('DisplayName', $DisplayName)
    $manifest.SelectSingleNode('//*[local-name()="StartupTask"]').SetAttribute('DisplayName', $DisplayName)
}

$project = Join-Path $repoRoot 'Maccy/Maccy.csproj'
& dotnet build $project -c Release
if ($LASTEXITCODE) { throw 'Release build failed.' }
$build = Join-Path $repoRoot 'Maccy/bin/Release/net481'
$exe = Join-Path $build 'Maccy.exe'
$version = [Reflection.AssemblyName]::GetAssemblyName($exe).Version
if ($version.Revision -ne 0) { throw 'The fourth component of a Store package version must be zero.' }
$manifest.Package.Identity.SetAttribute('Version', $version.ToString(4))

$output = [IO.Directory]::CreateDirectory($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)).FullName
$work = [IO.Directory]::CreateDirectory((Join-Path $output ([guid]::NewGuid().ToString('N')))).FullName
try {
    $layout = [IO.Directory]::CreateDirectory((Join-Path $work 'layout')).FullName
    $assets = [IO.Directory]::CreateDirectory((Join-Path $layout 'Assets')).FullName
    $files = & (Join-Path $repoRoot 'scripts/PackageFiles.ps1')
    foreach ($name in $files) {
        $target = Join-Path $layout $name
        [void][IO.Directory]::CreateDirectory((Split-Path -Parent $target))
        Copy-Item -LiteralPath (Join-Path $build $name) -Destination $target
    }
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Listing/Privacy.txt') -Destination $layout
    $manifest.Save((Join-Path $layout 'AppxManifest.xml'))

    Add-Type -AssemblyName System.Drawing
    $art = Join-Path $repoRoot 'Assets/AppIcon.png'
    $image = [Drawing.Image]::FromFile($art)
    try {
        foreach ($asset in @{ StoreLogo = 50; Square44x44Logo = 44; Square150x150Logo = 150 }.GetEnumerator()) {
            $size = $asset.Value
            $bitmap = [Drawing.Bitmap]::new($size, $size)
            try {
                $graphics = [Drawing.Graphics]::FromImage($bitmap)
                try {
                    $graphics.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                    $graphics.DrawImage($image, 0, 0, $size, $size)
                } finally { $graphics.Dispose() }
                $bitmap.Save((Join-Path $assets ($asset.Key + '.png')), [Drawing.Imaging.ImageFormat]::Png)
            } finally { $bitmap.Dispose() }
        }
    } finally { $image.Dispose() }

    $flavor = if ($LocalTest) { 'LocalTest' } else { 'Store' }
    $filename = "Maccy-${flavor}_${version}_neutral.msix"
    $candidate = Join-Path $work $filename
    & $makeAppx pack /d $layout /p $candidate /h SHA256
    if ($LASTEXITCODE) { throw 'MakeAppx package validation failed.' }
    $destination = Join-Path $output $filename
    [IO.File]::Move($candidate, $destination, $true)
    Write-Output $destination
} finally {
    if ((Split-Path -Parent $work) -eq $output -and (Split-Path -Leaf $work) -match '^[0-9a-f]{32}$') {
        Remove-Item -LiteralPath $work -Recurse -Force
    }
}
