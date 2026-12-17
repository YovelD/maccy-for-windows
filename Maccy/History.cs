using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.Serialization;
using System.Security.Cryptography;
using System.Windows.Media.Imaging;
using System.Xml;

namespace Maccy.Windows;

internal enum SortOrder { LastCopied, FirstCopied, MostCopied }
internal enum SearchMode { Exact, Fuzzy, Regex, Mixed }
internal enum MatchStyle { Bold, Italic, Underline, Color }
internal enum SearchFieldMode { Always, DuringSearch, Hidden }
internal enum TrayIconStyle { Maccy, Clipboard, Scissors, Paperclip }
internal enum PickerTheme { System, Light, Dark, Sage, Plum }
internal enum RetentionUnit { Hours, Days, Weeks, Months }

[DataContract]
internal sealed class Preferences
{
    internal static readonly string DefaultIgnoredFormats = string.Join(Environment.NewLine, new[] {
        "Pasteboard generator type", "com.agilebits.onepassword", "com.typeit4me.clipping",
        "de.petermaurer.TransientPasteboardType", "net.antelle.keeweb"
    });
    [DataMember] public int Limit { get; set; } = 200;
    [DataMember(EmitDefaultValue = false)] private int RetentionHours;
    [DataMember(EmitDefaultValue = false)] public int RetentionAmount { get; set; }
    [DataMember(EmitDefaultValue = false)] public RetentionUnit RetentionUnit { get; set; }
    [OnDeserialized]
    private void ReadLegacyRetention(StreamingContext context)
    {
        if (RetentionAmount == 0 && RetentionHours is 1 or 24 or 168)
        {
            RetentionAmount = 1;
            RetentionUnit = RetentionHours switch { 24 => RetentionUnit.Days, 168 => RetentionUnit.Weeks, _ => RetentionUnit.Hours };
        }
        RetentionHours = 0;
    }

    internal bool IsExpired(Entry item, DateTime utcNow)
    {
        if (item.Pin != null || RetentionAmount <= 0 || item.Last >= utcNow.Ticks) return false;
        long elapsed = utcNow.Ticks - item.Last;
        switch (RetentionUnit)
        {
            case RetentionUnit.Hours: return elapsed / TimeSpan.TicksPerHour >= RetentionAmount;
            case RetentionUnit.Days: return elapsed / TimeSpan.TicksPerDay >= RetentionAmount;
            case RetentionUnit.Weeks: return elapsed / (7 * TimeSpan.TicksPerDay) >= RetentionAmount;
            case RetentionUnit.Months:
                // Add months to the copy date so January 31 expires on the last day of February.
                var last = new DateTime(item.Last, DateTimeKind.Utc);
                int months = (utcNow.Year - last.Year) * 12 + utcNow.Month - last.Month;
                return months >= RetentionAmount && last.AddMonths(RetentionAmount) <= utcNow;
            default: return false;
        }
    }
    [DataMember(EmitDefaultValue = false)] public bool PresentationMode { get; set; }
    [DataMember] public SortOrder Sort { get; set; }
    [DataMember] public SearchMode Search { get; set; }
    [DataMember] public bool PasteByDefault { get; set; }
    [DataMember] public bool Paused { get; set; }
    [DataMember] public string IgnoredApps { get; set; } = "";
    [DataMember] public int Hotkey { get; set; } = 'C';
    [DataMember] public bool PinsAtBottom { get; set; }
    [DataMember] public bool SkipText, SkipImages, SkipFiles, Allowlist, ClearOnQuit, ClearClipboard, PlainByDefault, AutoUpdate;
    [DataMember] public bool AutoPreview = true;
    [DataMember] public bool NotifyOnCapture, NotifyOnSelection, PlayFeedbackSound;
    [DataMember] public bool HideTitle, HideFooter, HideSymbols, HideTypeIcons, HideSwatches, ShowAppIcons, HideTray, RecentInTray, SkipClearPrompt;
    [DataMember] public MatchStyle Highlight;
    [DataMember] public SearchFieldMode SearchField;
    [DataMember] public TrayIconStyle TrayIcon;
    [DataMember] public PickerTheme Theme;
    [DataMember] public int? ImageHeight, PreviewWidth;
    [DataMember] public int? PickerWidth, PickerHeight;
    public int ThumbnailHeight => Math.Max(1, Math.Min(ImageHeight ?? 40, 200));
    public int PaneWidth => Math.Max(200, PreviewWidth ?? 400);
    [DataMember] public string Patterns, IgnoredFormats = DefaultIgnoredFormats, Screen, Language, UpdateRepository;
    [DataMember] public int Position;
    [DataMember] public int? OpeningModifiers, Delay = 1500, LastX, LastY;
    [DataMember] public string PinGesture, DeleteGesture, PreviewGesture;
    [DataMember(EmitDefaultValue = false)] public Dictionary<string, string> PickerGestures;
    public Shortcut Opening => new(System.Windows.Input.KeyInterop.KeyFromVirtualKey(Hotkey), (System.Windows.Input.ModifierKeys)(OpeningModifiers ?? 6));
    public Shortcut Pinning => Gesture(PickerCommand.Pin);
    public Shortcut Deleting => Gesture(PickerCommand.Delete);
    public Shortcut Previewing => Gesture(PickerCommand.Preview);
    public Shortcut Gesture(PickerCommand command)
    {
        string text = command switch {
            PickerCommand.Pin => PinGesture,
            PickerCommand.Delete => DeleteGesture,
            PickerCommand.Preview => PreviewGesture,
            _ => PickerGestures != null && PickerGestures.TryGetValue(command.ToString(), out var saved) ? saved : null
        };
        if (!Shortcut.TryParse(text, out var gesture)) Shortcut.TryParse(PickerShortcuts.Defaults[command].gesture, out gesture);
        return gesture;
    }
    public Preferences Copy()
    {
        var copy = (Preferences)MemberwiseClone();
        if (PickerGestures != null) copy.PickerGestures = new Dictionary<string, string>(PickerGestures);
        return copy;
    }
}

[DataContract]
internal sealed class Entry
{
    [DataMember] public Guid Id { get; set; } = Guid.NewGuid();
    [DataMember] public string Title { get; set; }
    [DataMember] public string Kind { get; set; }
    [DataMember] public string Source { get; set; }
    [DataMember(EmitDefaultValue = false)] public string SourcePath { get; set; }
    [DataMember] public string Pin { get; set; }
    [DataMember(EmitDefaultValue = false)] public string PinApps { get; set; }
    [DataMember(EmitDefaultValue = false)] public bool IsTemplate { get; set; }
    public bool MatchesApp(string process) => Pin != null && !string.IsNullOrEmpty(PinApps) &&
        WindowsClipboard.MatchesApp(process, PinApps);
    [DataMember] public long First { get; set; }
    [DataMember] public long Last { get; set; }
    [DataMember] public int Copies { get; set; }
    public Dictionary<ClipFormat, string> Formats { get; set; }
    [DataMember(Name = "Formats")] private Dictionary<ClipFormat, string> LegacyFormats
    {
        get => StoredFormats.Split(Formats, false);
        set => Formats = StoredFormats.Merge(Formats, value);
    }
    [DataMember(EmitDefaultValue = false)] private Dictionary<ClipFormat, string> ExtendedFormats
    {
        get => StoredFormats.Split(Formats, true);
        set => Formats = StoredFormats.Merge(Formats, value);
    }
    [DataMember(EmitDefaultValue = false)] public Dictionary<string, string> NativeFormats { get; set; }
    [DataMember] public byte[] Thumbnail { get; set; }
    [DataMember(EmitDefaultValue = false)] public string RecognizedText { get; set; }
    [DataMember(EmitDefaultValue = false)] public Guid PayloadId { get; set; }
    public Guid StoredId => PayloadId == Guid.Empty ? Id : PayloadId;
    public string SearchText => string.IsNullOrEmpty(RecognizedText) ? Title : Title + "\n" + RecognizedText;
    public bool CanEdit => Pin != null || Kind == "Text" || Kind == "Rich text";
    public Entry Copy() => (Entry)MemberwiseClone();
}

[DataContract]
internal sealed class HistoryState
{
    [DataMember] public List<Entry> Items { get; set; } = new();
    [DataMember] public Preferences Options { get; set; } = new();
}

internal sealed class History
{
    private readonly string directory;
    private readonly string index;
    private HistoryState state;
    private readonly Dictionary<Guid, (BitmapSource image, bool full)> thumbnails = new();
    private readonly LinkedList<Guid> thumbnailOrder = new();
    public Preferences Options => state.Options;
    internal TransferFiles Transfers { get; }
    public IReadOnlyList<Entry> Items => state.Items;

    public History(string directory)
    {
        this.directory = directory;
        using var sha = SHA256.Create();
        var profile = sha.ComputeHash(System.Text.Encoding.UTF8.GetBytes(Path.GetFullPath(directory).ToUpperInvariant()));
        Transfers = new TransferFiles(Path.Combine(Path.GetTempPath(), "Maccy-Transfers-" + BitConverter.ToString(profile, 0, 12)));
        Directory.CreateDirectory(directory);
        index = Path.Combine(directory, "history-v1.dat");
        state = ReadIndex(directory);
        if (state.Items == null || state.Options == null) throw new InvalidDataException("Invalid history index.");
        var known = new HashSet<Guid>(Items.Select(item => item.StoredId));
        foreach (var file in Directory.EnumerateFiles(directory, "*.clip"))
            if (Guid.TryParseExact(Path.GetFileNameWithoutExtension(file), "N", out var id) && !known.Contains(id)) Reclaim(file);
        Reclaim(index + ".tmp");
        Expire();
    }

    internal static HistoryState ReadIndex(string directory)
    {
        string path = Path.Combine(directory, "history-v1.dat");
        return File.Exists(path) ? Read<HistoryState>(path) : new HistoryState();
    }

    private static T Read<T>(string path)
    {
        byte[] encrypted;
        using (var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
        using (var data = new BinaryReader(file)) encrypted = data.ReadBytes(checked((int)file.Length));
        var bytes = ProtectedData.Unprotect(encrypted, null, DataProtectionScope.CurrentUser);
        using var reader = XmlDictionaryReader.CreateBinaryReader(bytes, XmlDictionaryReaderQuotas.Max);
        return (T)new DataContractSerializer(typeof(T)).ReadObject(reader);
    }

    private static void Write<T>(string path, T value)
    {
        using var stream = new MemoryStream();
        using (var writer = XmlDictionaryWriter.CreateBinaryWriter(stream, null, null, false))
            new DataContractSerializer(typeof(T)).WriteObject(writer, value);
        var bytes = ProtectedData.Protect(stream.ToArray(), null, DataProtectionScope.CurrentUser);
        using var file = new FileStream(path, FileMode.Create, FileAccess.Write, FileShare.None);
        file.Write(bytes, 0, bytes.Length);
        file.Flush(true);
    }

    private static void Reclaim(string file)
    {
        try { File.Delete(file); }
        catch (IOException) { } // A locked orphan will be collected on the next launch.
        catch (UnauthorizedAccessException) { }
    }

    private string PayloadPath(Guid id) => Path.Combine(directory, id.ToString("N") + ".clip");
    public Clip Load(Entry entry) => Read<Clip>(PayloadPath(entry.StoredId));

    // The picker can always size a row from the small PNG in the index. Reading and
    // decrypting the original is deferred until the row stays on screen.
    internal (BitmapSource image, bool enlarge) Thumbnail(Entry entry)
    {
        var id = entry.StoredId;
        if (!thumbnails.TryGetValue(id, out var cached))
        {
            using var stream = new MemoryStream(entry.Thumbnail, false);
            var bitmap = BitmapFrame.Create(stream, BitmapCreateOptions.None, BitmapCacheOption.OnLoad);
            bitmap.Freeze();
            cached = thumbnails[id] = (bitmap, Math.Max(bitmap.PixelWidth, bitmap.PixelHeight) < 72);
        }
        else thumbnailOrder.Remove(id);
        thumbnailOrder.AddFirst(id);
        if (thumbnailOrder.Count > 32)
        {
            thumbnails.Remove(thumbnailOrder.Last.Value);
            thumbnailOrder.RemoveLast();
        }
        return (cached.image, !cached.full && cached.image.PixelHeight < Options.ThumbnailHeight && cached.image.PixelWidth < 340);
    }

    internal void RememberThumbnail(Entry entry, BitmapSource image)
    {
        if (thumbnails.ContainsKey(entry.StoredId)) thumbnails[entry.StoredId] = (image, true);
    }

    public static IEnumerable<Entry> Sort(IEnumerable<Entry> items, SortOrder order) =>
        order switch {
            SortOrder.FirstCopied => items.OrderByDescending(item => item.First),
            SortOrder.MostCopied => items.OrderByDescending(item => item.Copies).ThenByDescending(item => item.Last),
            _ => items.OrderByDescending(item => item.Last)
        };

    internal bool Expire()
    {
        if (Options.RetentionAmount == 0) return false;
        var now = DateTime.UtcNow;
        if (!Items.Any(item => Options.IsExpired(item, now))) return false;
        Commit(Items.Where(item => !Options.IsExpired(item, now)), Options);
        return true;
    }

    private void Commit(IEnumerable<Entry> items, Preferences options)
    {
        var entries = items.ToList();
        // An unrelated preference change (e.g. resizing the picker) does not refresh its rows.
        // Only prune here if the retention setting itself changed. Idle expiry also refreshes the UI.
        if (options.RetentionAmount != Options.RetentionAmount || options.RetentionUnit != Options.RetentionUnit)
        {
            var now = DateTime.UtcNow;
            entries.RemoveAll(item => options.IsExpired(item, now));
        }
        var retained = entries.Where(item => item.Pin != null)
            .Concat(Sort(entries.Where(item => item.Pin == null), options.Sort).Take(options.Limit)).ToList();
        var next = new HistoryState { Items = retained, Options = options };
        var temporary = index + ".tmp";
        Write(temporary, next);
        if (File.Exists(index)) File.Replace(temporary, index, null);
        else File.Move(temporary, index);
        var previous = state;
        state = next;
        var live = new HashSet<Guid>(retained.Select(item => item.StoredId));
        foreach (var id in thumbnails.Keys.Where(id => !live.Contains(id)).ToArray())
        {
            thumbnails.Remove(id);
            thumbnailOrder.Remove(id);
        }
        foreach (var entry in previous.Items.Where(item => !live.Contains(item.StoredId))) Reclaim(PayloadPath(entry.StoredId));
    }

    public void Add(Clip clip, string source, string sourcePath = null)
    {
        Expire();
        var signatures = clip.Fingerprints();
        if (signatures.Count == 0) return;
        using var sha = SHA256.Create();
        var native = clip.NativeParts?.ToDictionary(pair => pair.Key, pair => Convert.ToBase64String(sha.ComputeHash(pair.Value)));
        // HistoryItem.supersedes: a plain copy can match a previous rich copy.
        var duplicate = Items.FirstOrDefault(entry => signatures.All(pair =>
            entry.Formats.TryGetValue(pair.Key, out var hash) && hash == pair.Value) &&
            (native == null || native.All(pair => entry.NativeFormats != null && entry.NativeFormats.TryGetValue(pair.Key, out var hash) && hash == pair.Value)));
        if (duplicate != null) { Used(duplicate); return; }
        long now = DateTime.UtcNow.Ticks;
        var entry = new Entry { Title = clip.Title(!Options.HideSymbols), Kind = clip.Kind, Source = source, SourcePath = sourcePath, Formats = signatures, NativeFormats = native,
            Copies = 1, First = now, Last = now };
        var preview = clip.ImagePreview(72);
        if (preview != null)
        {
            using var memory = new MemoryStream();
            var encoder = new PngBitmapEncoder();
            encoder.Frames.Add(BitmapFrame.Create(preview));
            encoder.Save(memory);
            entry.Thumbnail = memory.ToArray();
        }
        var path = PayloadPath(entry.Id);
        try
        {
            Write(path, clip);
            var pins = Items.Where(item => item.Pin != null);
            var existing = Sort(Items.Where(item => item.Pin == null), Options.Sort).Take(Options.Limit - 1);
            Commit(pins.Concat(existing).Append(entry), Options);
        }
        finally
        {
            if (!Items.Any(item => item.Id == entry.Id)) Reclaim(path);
        }
    }

    private void Replace(Entry updated) =>
        Commit(Items.Select(item => item.Id == updated.Id ? updated : item), Options);

    public void SetRecognizedText(Entry snapshot, string text)
    {
        var current = Items.FirstOrDefault(item => item.Id == snapshot.Id && item.StoredId == snapshot.StoredId);
        if (current == null || current.RecognizedText != null || text == null) return;
        var updated = current.Copy();
        updated.RecognizedText = text;
        if (updated.Title == "Image" && !string.IsNullOrWhiteSpace(text))
            updated.Title = text.Split(new[] { '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries)[0];
        Replace(updated);
    }

    private const string PinKeys = "bdefghijklmnorstuy[];'./-=\\";
    private readonly Random random = new();
    public IEnumerable<string> AvailableKeys(Guid id)
    {
        var assigned = PickerShortcuts.Assigned(Options);
        return PinKeys.Select(key => key.ToString()).Where(key => PickerShortcuts.PinLabel(key, assigned).Length != 0 &&
            Items.All(item => item.Id == id || item.Pin != key));
    }

    public void EditItem(Guid id, string title, string key, string replacementText, string pinApps = null, bool? isTemplate = null)
    {
        var current = Items.FirstOrDefault(item => item.Id == id);
        if (current == null || !current.CanEdit) throw new InvalidOperationException("This item is no longer editable.");
        if ((key == null) != (current.Pin == null) || (key != null && key != "" && !AvailableKeys(id).Contains(key)))
            throw new InvalidOperationException("That shortcut is already in use.");
        var updated = current.Copy();
        updated.Title = title;
        updated.Pin = key;
        if (key != null && pinApps != null) updated.PinApps = string.IsNullOrWhiteSpace(pinApps) ? null : pinApps.Trim();
        if (isTemplate.HasValue) updated.IsTemplate = key != null && isTemplate.Value && current.Kind is "Text" or "Rich text";
        if (replacementText == null) { Replace(updated); return; }
        if (current.Kind != "Text" && current.Kind != "Rich text") throw new InvalidOperationException("Only text content can be edited.");
        if (replacementText.Contains('\0')) throw new InvalidOperationException("Clipboard text cannot contain a null character.");
        var clip = Clip.FromText(replacementText);
        if (title == current.Title && current.Title == Load(current).Title(!Options.HideSymbols))
            updated.Title = clip.Title(!Options.HideSymbols);
        if (current.Formats.ContainsKey(ClipFormat.LocalOnly)) clip.Parts.Add(ClipFormat.LocalOnly, new byte[4]);
        updated.NativeFormats = null;
        updated.Kind = clip.Kind;
        updated.Formats = clip.Fingerprints();
        // Publish the new encrypted payload via the atomic index swap. The old payload stays valid until then.
        updated.PayloadId = Guid.NewGuid();
        string path = PayloadPath(updated.PayloadId);
        try { Write(path, clip); Replace(updated); }
        finally { if (!Items.Any(item => item.StoredId == updated.PayloadId)) Reclaim(path); }
    }

    internal void MovePinTo(Guid id, Guid target)
    {
        var pins = Items.Where(item => item.Pin != null).Select(item => item.Id).ToList();
        int index = pins.IndexOf(target);
        if (index >= 0) MovePin(id, index - pins.IndexOf(id));
    }

    public void MovePin(Guid id, int direction)
    {
        var items = Items.ToList();
        int index = items.FindIndex(item => item.Id == id && item.Pin != null);
        int next = index + direction;
        if (index < 0 || next < 0 || next >= items.Count || items[next].Pin == null) return;
        var moving = items[index];
        items.RemoveAt(index);
        items.Insert(next, moving);
        Commit(items, Options);
    }

    public void Used(Entry entry)
    {
        var current = Items.FirstOrDefault(item => item.Id == entry.Id);
        if (current == null) return;
        var updated = current.Copy();
        updated.Last = DateTime.UtcNow.Ticks;
        updated.Copies++;
        Replace(updated);
    }

    public void TogglePin(Entry entry)
    {
        var updated = entry.Copy();
        if (entry.Pin != null)
        {
            updated.Pin = updated.PinApps = null;
            updated.IsTemplate = false;
            Replace(updated);
            return;
        }
        // Reserved editing keys stay available in the search box.
        var keys = AvailableKeys(entry.Id).ToArray();
        updated.Pin = keys.Length == 0 ? "" : keys[random.Next(keys.Length)];
        Commit(Items.Where(item => item.Id != entry.Id).Concat(new[] { updated }), Options);
    }

    public void Delete(Entry entry) => Commit(Items.Where(item => item.Id != entry.Id), Options);
    public void Clear(bool includePins) => Commit(Items.Where(item => !includePins && item.Pin != null), Options);
    public void Configure(Preferences options)
    {
        if (options.HideSymbols == Options.HideSymbols) { Commit(Items, options); return; }
        var updated = Items.Select(item => {
            if (item.Kind == "Image") return item;
            var clip = Load(item);
            if (item.Title != clip.Title(!Options.HideSymbols)) return item; // Preserve edited aliases.
            var copy = item.Copy();
            copy.Title = clip.Title(!options.HideSymbols);
            return copy;
        }).ToList();
        Commit(updated, options);
    }

    internal long StorageBytes => Directory.EnumerateFiles(directory).Sum(path => new FileInfo(path).Length);
}
