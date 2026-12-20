# Optional, when using a private toolchain inside this checkout.
if (Test-Path -LiteralPath "$PSScriptRoot\.tools\cargo\bin\rustup.exe") {
    $env:CARGO_HOME = "$PSScriptRoot\.tools\cargo"
    $env:RUSTUP_HOME = "$PSScriptRoot\.tools\rustup"
    $env:Path = "$env:CARGO_HOME\bin;$env:Path"
}
# Skip incomplete VC installations (link.exe present, CRT libraries missing).
if (!$env:LIB) {
    $runtime = Get-ChildItem 'C:\Program Files\Microsoft Visual Studio\*\*\VC\Tools\MSVC\*\lib\x64\msvcrt.lib' -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
    $sdk = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\Lib\*\ucrt\x64\ucrt.lib' -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
    if ($runtime -and $sdk) {
        $env:LIB = "$($runtime.DirectoryName);$($sdk.DirectoryName);$($sdk.Directory.Parent.Parent.FullName)\um\x64"
        $env:Path = "$($runtime.Directory.Parent.Parent.FullName)\bin\Hostx64\x64;$env:Path"
    }
}
