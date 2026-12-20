# Windows PowerShell 5.1, test-only. Load the reference assembly without
# starting its UI, registering shortcuts, or touching the system clipboard.
param(
    [Parameter(Mandatory)][ValidateSet("create","verify")][string]$Mode,
    [Parameter(Mandatory)][string]$Directory
)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot '../../../Maccy/bin/Release/net481/Maccy.exe'
$assembly = [Reflection.Assembly]::LoadFrom((Resolve-Path -LiteralPath $exe).Path)
$historyType = $assembly.GetType("Maccy.Windows.History", $true)
$clipType = $assembly.GetType("Maccy.Windows.Clip", $true)
$text = $clipType.GetMethod("FromText", [Reflection.BindingFlags]"Static,NonPublic")
$sample = -join ([char]0x6771, [char]0x4eac, [char]0x65e5, [char]0x672c)

if ($Mode -eq "create") {
    if (Test-Path -LiteralPath $Directory) { throw 'Fixture directory already exists' }
    $history = [Activator]::CreateInstance($historyType, @($Directory))
    $prefs = $history.Options
    $prefs.Language = 'fr'
    $prefs.PreviewGesture = ''
    $prefs.PickerGestures = [Collections.Generic.Dictionary[string,string]]::new()
    $prefs.PickerGestures.Add('SmartPaste','Ctrl+B')
    $prefs.Theme = 'Plum'
    $prefs.PresentationMode = $true
    $prefs.LastX = -1096
    $prefs.GetType().GetField("RetentionHours","Instance,NonPublic").SetValue($prefs,168)
    $history.Configure($prefs)
    $rich = $text.Invoke($null, @($sample))
    $rich.Parts.Add("LocalOnly", [byte[]]::new(4))
    $rich.Parts.Add("Rtf", [Text.Encoding]::ASCII.GetBytes('{\rtf1 a}'))
    $rich.NativeParts = [Collections.Generic.Dictionary[string,byte[]]]::new()
    $rich.NativeParts.Add('text/plain', [byte[]](42,0,255,1))
    $history.Add($rich, 'writer', 'C:\Fixture\writer.exe')
    $history.TogglePin($history.Items[0])
    # Reflection keeps replacementText null. PowerShell's normal binder
    # would coerce it to "", replacing the rich content with empty text.
    $historyType.GetMethod("EditItem").Invoke($history, @($history.Items[0].Id, $sample, "k", $null, "outlook", $true))
    $gif = [Activator]::CreateInstance($clipType)
    $gif.Parts.Add('Gif', [Convert]::FromBase64String('R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw=='))
    $history.Add($gif, "paint", $null)
    $history.SetRecognizedText($history.Items[1], 'sample OCR')
    $history.Add($text.Invoke($null, @(('z' * 100000))), "editor", $null)
    return
}

# Read the index and referenced files using the actual C# application.
$state = $historyType.GetMethod("ReadIndex",[Reflection.BindingFlags]"Static,NonPublic").Invoke($null, @($Directory))
if ($state.Items.Count -ne 4 -or $state.Options.Theme -ne 'Sage' -or
    $state.Options.PickerGestures['SmartPaste'] -ne 'Ctrl+B' -or
    $state.Options.RetentionUnit -ne "Weeks" -or $state.Options.RetentionAmount -ne 1 -or
    $null -ne $state.Options.DeleteGesture -or $state.Options.PreviewGesture -cne '') {
    throw 'C# could not read Rust preferences'
}
$history = [Activator]::CreateInstance($historyType, @($Directory))
$pin = $history.Items[0]
if ($pin.Title -cne $sample -or $pin.Pin -ne 'k' -or !$pin.IsTemplate -or $pin.PinApps -ne "outlook" -or
    $history.Load($pin).NativeParts['text/plain'][2] -ne 255) {
    throw 'Pin or native data mismatch'
}
$edited = $history.Items | Where-Object { $_.Title -eq "Edited" }
if ($edited.PayloadId -eq [Guid]::Empty -or $history.Load($edited).PlainText -cne 'updated') {
    throw 'Rust payload replacement unreadable by C#'
}
$new = $history.Items | Where-Object { $_.Source -eq "Rust" }
$value = $history.Load($new)
if ($value.PlainText.Length -ne 70001 -or $value.Parts['Gif'].Length -ne 34 -or
    $value.NativeParts['text/plain'].Length -ne 7 -or !$new.Formats.ContainsKey('Gif') -or
    $new.NativeFormats['text/plain'].Length -ne 44) {
    throw 'Rust payload format mismatch'
}
$image = $history.Items | Where-Object { $_.Source -eq 'paint' }
if (!$image.Thumbnail -or $image.RecognizedText -ne "sample OCR") { throw 'Image metadata mismatch' }
