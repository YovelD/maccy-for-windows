# Allow only the runtime dependencies shipped by the current Windows projects.
'Maccy.exe', 'Maccy.exe.config', 'Maccy.Cli.exe', 'Maccy.Cli.exe.config', 'LICENSE', 'THIRD-PARTY-NOTICES.txt'
'IndexRange.dll', 'Microsoft.Bcl.AsyncInterfaces.dll', 'PhotoSauce.MagicScaler.dll', 'PhotoSauce.NativeCodecs.Libwebp.dll'
'System.Buffers.dll', 'System.Memory.dll', 'System.Numerics.Vectors.dll', 'System.Runtime.CompilerServices.Unsafe.dll'
'System.Text.Encodings.Web.dll', 'System.Text.Json.dll', 'System.Threading.Tasks.Extensions.dll', 'System.ValueTuple.dll'
'zxing.dll', 'zxing.presentation.dll'
foreach ($arch in 'x86', 'x64', 'arm64') {
    foreach ($codec in 'webp', 'webpdemux', 'webpmux') { "$arch/$codec.dll" }
}
