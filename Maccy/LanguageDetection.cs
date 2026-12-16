using System;
using System.Runtime.InteropServices;

namespace Maccy.Windows;

// The built-in, offline Extended Linguistic Services language detector.
internal static class LanguageDetection
{
    [StructLayout(LayoutKind.Sequential)]
    private struct EnumOptions
    {
        internal UIntPtr Size;
        internal IntPtr Category, InputLanguage, OutputLanguage, InputScript, OutputScript, InputType, OutputType, ServiceId;
        internal uint Flags;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct PropertyBag
    {
        internal UIntPtr Size;
        internal IntPtr Ranges;
        internal uint Count;
        internal IntPtr ServiceData;
        internal uint ServiceSize;
        internal IntPtr CallerData;
        internal uint CallerSize;
        internal IntPtr Context;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct DataRange
    {
        internal uint Start, End;
        internal IntPtr Description;
        internal uint DescriptionLength;
        internal IntPtr Languages;
        internal uint ByteCount;
        internal IntPtr ContentType, ActionIds;
        internal uint ActionCount;
        internal IntPtr ActionNames;
    }

    [DllImport("elscore")] private static extern int MappingGetServices(ref EnumOptions options, out IntPtr services, out uint count);
    [DllImport("elscore", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern int MappingRecognizeText(IntPtr service, string text, uint length, uint start, IntPtr options, ref PropertyBag bag);
    [DllImport("elscore")] private static extern int MappingFreePropertyBag(ref PropertyBag bag);
    [DllImport("elscore")] private static extern int MappingFreeServices(IntPtr services);

    internal static string Detect(string text)
    {
        if (string.IsNullOrWhiteSpace(text)) return null;
        var id = GCHandle.Alloc(new Guid("CF7E00B1-909B-4D95-A8F4-611F7C377702").ToByteArray(), GCHandleType.Pinned);
        try
        {
            var options = new EnumOptions { Size = (UIntPtr)Marshal.SizeOf<EnumOptions>(), ServiceId = id.AddrOfPinnedObject(), Flags = 2 };
            if (MappingGetServices(ref options, out var services, out uint count) < 0) return null;
            try
            {
                if (count == 0) return null;
                var bag = new PropertyBag { Size = (UIntPtr)Marshal.SizeOf<PropertyBag>() };
                text = text.Normalize();
                if (MappingRecognizeText(services, text, (uint)text.Length, 0, IntPtr.Zero, ref bag) < 0) return null;
                try
                {
                    if (bag.Count == 0) return null;
                    var range = Marshal.PtrToStructure<DataRange>(bag.Ranges);
                    return range.ByteCount >= 2 ? Marshal.PtrToStringUni(range.Languages) : null;
                }
                finally { MappingFreePropertyBag(ref bag); }
            }
            finally { MappingFreeServices(services); }
        }
        finally { id.Free(); }
    }
}
