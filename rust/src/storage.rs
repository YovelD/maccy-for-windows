//! Encrypted history. Each transaction publishes its index only after the
//! referenced payloads are durable. Failure leaves the previous view intact.

mod contract;
mod files;
mod nbfx;
#[cfg(test)]
mod tests;
mod transfers;

use crate::model::{Clip, Entry, Format, Preferences};
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{DateTime, Months, Utc};
use sha2::{Digest, Sha256};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    io::{self, Result},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
pub use transfers::TransferFiles;
use uuid::Uuid;

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Invalid or unsupported Maccy history",
    )
}

const TICKS_PER_SEC: i64 = 10_000_000;
const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;

pub fn now_ticks() -> i64 {
    let t = Utc::now();
    UNIX_EPOCH_TICKS + t.timestamp() * TICKS_PER_SEC + i64::from(t.timestamp_subsec_nanos() / 100)
}

fn expired(e: &Entry, p: &Preferences, now: i64) -> bool {
    if e.pin.is_some() || p.retention_amount <= 0 || e.last >= now || e.last < 0 {
        return false;
    }
    let amount = i64::from(p.retention_amount);
    let hours = (now - e.last) / (3600 * TICKS_PER_SEC);
    match p.retention_unit.as_str() {
        "Hours" => hours >= amount,
        "Days" => hours >= 24 * amount,
        "Weeks" => hours >= 168 * amount,
        "Months" => {
            // Match DateTime.AddMonths, including Jan 31 -> Feb 28/29,
            // without rounding away the fractional part of a tick boundary.
            let seconds = (e.last - UNIX_EPOCH_TICKS).div_euclid(TICKS_PER_SEC);
            let Some(start) = DateTime::from_timestamp(seconds, 0) else {
                return false;
            };
            let Some(end) = start.checked_add_months(Months::new(amount as u32)) else {
                return false;
            };
            (now - e.last) / TICKS_PER_SEC >= end.timestamp() - seconds
        }
        _ => false,
    }
}

/// Pending index order. Keep an index into the old history for unchanged
/// rows so a single copy never duplicates all titles, thumbnails and hashes.
enum Row {
    Keep(usize),
    Write(Box<Entry>),
}

impl Row {
    fn get<'a>(&'a self, old: &'a [Entry]) -> &'a Entry {
        match self {
            Self::Keep(at) => &old[*at],
            Self::Write(e) => e,
        }
    }

    fn edit(&mut self, old: &[Entry]) -> &mut Entry {
        if let Self::Keep(at) = self {
            *self = Self::Write(Box::new(old[*at].clone()));
        }
        match self {
            Self::Write(e) => e,
            Self::Keep(_) => unreachable!(),
        }
    }
}

fn signatures<K: Ord + Clone>(map: &BTreeMap<K, Vec<u8>>) -> BTreeMap<K, String> {
    map.iter()
        .map(|(k, v)| (k.clone(), STANDARD.encode(Sha256::digest(v))))
        .collect()
}

fn contains<K: Ord>(all: &BTreeMap<K, String>, subset: &BTreeMap<K, String>) -> bool {
    subset.iter().all(|(k, v)| all.get(k) == Some(v))
}

fn payload(dir: &Path, id: Uuid) -> PathBuf {
    dir.join(format!("{}.clip", id.simple()))
}

pub struct History {
    pub items: Vec<Entry>,
    pub options: Preferences,
    pub transfers: TransferFiles,
    directory: PathBuf,
    pending_reclaims: Vec<Uuid>,
    // Payloads are immutable. Remember successful checks for large files
    // only as long as their size, creation time and last write time agree.
    checked_payloads: BTreeMap<Uuid, (u64, u64, u64)>,
    // Changes only after successfully publishing a new encrypted index.
    pub(crate) revision: u64,
    _lock: File,
}

impl History {
    /// One-time migration to a distinct profile. A lock on the original
    /// excludes concurrent C# commits. Copy only referenced encrypted files,
    /// then atomically publish the new directory. No plaintext on disk.
    pub fn open_or_import(dest: &Path, source: &Path) -> Result<Self> {
        if !dest.try_exists()? && source.join(files::INDEX).try_exists()? {
            let _guard = files::lock(source)?;
            let (items, _) = Self::read_index(source)?;
            let parent = dest.parent().ok_or_else(invalid)?;
            fs::create_dir_all(parent)?;
            let staging = parent.join(format!("Maccy-import-{}", Uuid::new_v4().simple()));
            fs::create_dir(&staging)?;
            let result = (|| {
                for id in items.iter().map(Entry::stored_id).collect::<HashSet<_>>() {
                    let from = payload(source, id);
                    let to = payload(&staging, id);
                    fs::copy(from, &to)?;
                    File::options().write(true).open(to)?.sync_all()?;
                }
                let index = staging.join(files::INDEX);
                fs::copy(source.join(files::INDEX), &index)?;
                File::options().write(true).open(index)?.sync_all()?;
                fs::rename(&staging, dest)
            })();
            if let Err(error) = result {
                let _ = fs::remove_dir_all(&staging);
                return Err(error);
            }
        }
        Self::open(dest)
    }

    pub fn open(path: &Path) -> Result<Self> {
        let directory = std::path::absolute(path)?;
        fs::create_dir_all(&directory)?;
        let lock = files::lock(&directory)?;
        let (items, options) = Self::read_index(&directory)?;
        let transfers = TransferFiles::for_profile(&directory);
        transfers.clean(false);
        let mut h = Self {
            items,
            options,
            transfers,
            directory,
            pending_reclaims: Vec::new(),
            checked_payloads: BTreeMap::new(),
            revision: 0,
            _lock: lock,
        };
        h.expire()?;
        Ok(h)
    }

    pub fn read_index(path: &Path) -> Result<(Vec<Entry>, Preferences)> {
        let index = path.join(files::INDEX);
        if index.try_exists()? {
            return files::read(&index, contract::index);
        }
        // A missing index with payloads may be recoverable. Never start a
        // new history over it or discard the files as "orphans".
        if path.try_exists()? {
            for entry in fs::read_dir(path)? {
                if entry?
                    .path()
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("clip"))
                {
                    return Err(invalid());
                }
            }
        }
        Ok((Vec::new(), Preferences::default()))
    }

    pub fn load(&self, entry: &Entry) -> Result<Clip> {
        files::read(&payload(&self.directory, entry.stored_id()), contract::clip)
    }
    /// Capture the immutable payload path without copying an entry or sharing
    /// the mutable history with the thumbnail worker. A deleted file is a miss.
    pub(crate) fn loader(&self, id: Uuid) -> impl FnOnce() -> Result<Clip> + Send + 'static {
        let path = payload(&self.directory, id);
        move || files::read(&path, contract::clip)
    }

    fn rows(&self) -> Vec<Row> {
        (0..self.items.len()).map(Row::Keep).collect()
    }

    fn reclaim(&mut self) {
        // A scanner may briefly deny deletion after a successful index
        // replacement. Retry only files retired by this instance, never
        // arbitrary unreferenced files found in a custom profile.
        self.pending_reclaims.retain(|&id| {
            fs::remove_file(payload(&self.directory, id))
                .is_err_and(|e| e.kind() != io::ErrorKind::NotFound)
        });
    }

    fn commit(&mut self, mut rows: Vec<Row>, options: Preferences) -> Result<()> {
        contract::validate(&options)?;
        // Stable sort preserves manual pin order and ties.
        rows.sort_by_key(|row| {
            let e = row.get(&self.items);
            Reverse(if e.pin.is_some() {
                (true, 0, 0)
            } else {
                match options.sort.as_str() {
                    "FirstCopied" => (false, 0, e.first),
                    "MostCopied" => (false, e.copies, e.last),
                    _ => (false, 0, e.last),
                }
            })
        });
        let pins = rows.partition_point(|r| r.get(&self.items).pin.is_some());
        rows.truncate(pins + options.limit as usize);
        let entries = rows.iter().map(|r| r.get(&self.items));
        let bytes = contract::encode_index(entries.clone(), &options);
        let live: HashSet<_> = entries.map(Entry::stored_id).collect();
        files::publish(&self.directory, bytes)?;
        self.revision = self.revision.wrapping_add(1);
        self.options = options;
        self.checked_payloads.retain(|id, _| live.contains(id));
        for id in self
            .items
            .iter()
            .map(Entry::stored_id)
            .filter(|id| !live.contains(id))
        {
            self.pending_reclaims.push(id);
        }
        self.reclaim();
        self.items = rows
            .into_iter()
            .map(|row| match row {
                Row::Keep(index) => std::mem::take(&mut self.items[index]),
                Row::Write(e) => *e,
            })
            .collect();
        Ok(())
    }

    fn save(&mut self, items: Vec<Row>) -> Result<()> {
        self.commit(items, self.options.clone())
    }

    fn save_with_clip(&mut self, items: Vec<Row>, id: Uuid, clip: &Clip) -> Result<()> {
        // On the very first capture, establish a valid rollback point before
        // writing the payload. A power cut must not strand an indexless profile.
        if self.items.is_empty() && !self.directory.join(files::INDEX).try_exists()? {
            files::publish(
                &self.directory,
                contract::encode_index(std::iter::empty(), &self.options),
            )?;
        }
        let path = payload(&self.directory, id);
        files::write(&path, contract::encode_clip(clip))?;
        let result = self.save(items);
        if result.is_err() {
            self.pending_reclaims.push(id);
            self.reclaim();
        }
        result
    }

    pub fn configure(&mut self, options: Preferences) -> Result<()> {
        let mut items = self.rows();
        if options.retention_amount != self.options.retention_amount
            || options.retention_unit != self.options.retention_unit
        {
            let now = now_ticks();
            items.retain(|r| !expired(r.get(&self.items), &options, now));
        }
        if options.hide_symbols != self.options.hide_symbols {
            for row in &mut items {
                let e = row.get(&self.items);
                if e.kind == "Image" {
                    continue;
                }
                let clip = self.load(e)?;
                if e.title == clip.title(!self.options.hide_symbols) {
                    row.edit(&self.items).title = clip.title(!options.hide_symbols);
                }
            }
        }
        self.commit(items, options)
    }

    pub fn expire(&mut self) -> Result<bool> {
        self.reclaim();
        if self.options.retention_amount <= 0 {
            return Ok(false);
        }
        let now = now_ticks();
        if !self.items.iter().any(|e| expired(e, &self.options, now)) {
            return Ok(false);
        }
        let mut keep = self.rows();
        keep.retain(|r| !expired(r.get(&self.items), &self.options, now));
        self.save(keep)?;
        Ok(true)
    }

    fn usable_duplicate(&mut self, index: usize) -> bool {
        let entry = &self.items[index];
        let id = entry.stored_id();
        let Ok(file) = File::open(payload(&self.directory, id)) else {
            return false;
        };
        let Ok(meta) = file.metadata() else {
            return false;
        };
        let stamp = (
            meta.file_size(),
            meta.creation_time(),
            meta.last_write_time(),
        );
        if self.checked_payloads.get(&id) == Some(&stamp) {
            return true;
        }
        // An index fingerprint alone cannot establish that the referenced
        // data is still available, decryptable and belongs to this entry.
        let Ok(clip) = files::decode(file, meta.len(), contract::clip) else {
            return false;
        };
        if signatures(&clip.parts) != entry.formats
            || signatures(&clip.native) != entry.native_formats
        {
            return false;
        }
        if meta.file_size() >= 1024 * 1024 {
            self.checked_payloads.insert(id, stamp);
        }
        true
    }

    pub fn add(&mut self, clip: &Clip, source: &str, source_path: &str) -> Result<Uuid> {
        if clip.parts.is_empty() {
            return Err(invalid());
        }
        self.expire()?;
        let formats = signatures(&clip.parts);
        let native_formats = signatures(&clip.native);
        // A plain copy of a stored rich clip preserves the richer payload.
        // Keep damaged pins and rich items intact. Continue looking for
        // another usable match before creating a separate, restorable copy.
        for index in 0..self.items.len() {
            let e = &self.items[index];
            if contains(&e.formats, &formats)
                && contains(&e.native_formats, &native_formats)
                && self.usable_duplicate(index)
            {
                let id = self.items[index].id;
                self.used(id)?;
                return Ok(id);
            }
        }
        let id = Uuid::new_v4();
        let now = now_ticks();
        let entry = Entry {
            id,
            title: clip.title(!self.options.hide_symbols),
            kind: clip.kind().into(),
            source: source.into(),
            source_path: source_path.into(),
            first: now,
            last: now,
            copies: 1,
            formats,
            native_formats,
            thumbnail: crate::actions::thumbnail(clip),
            ..Entry::default()
        };
        // Make room before ranking, even when the new item has fewer copies.
        let mut items = self.rows();
        let pins = self.items.partition_point(|e| e.pin.is_some());
        items.truncate(pins + self.options.limit.saturating_sub(1) as usize);
        items.push(Row::Write(Box::new(entry)));
        self.save_with_clip(items, id, clip)?;
        Ok(id)
    }

    pub fn used(&mut self, id: Uuid) -> Result<()> {
        let Some(at) = self.items.iter().position(|e| e.id == id) else {
            return Ok(());
        };
        let mut items = self.rows();
        let e = items[at].edit(&self.items);
        e.copies = e.copies.saturating_add(1);
        e.last = now_ticks();
        self.save(items)
    }

    pub fn set_recognized_text(&mut self, snapshot: &Entry, text: &str) -> Result<()> {
        let Some(at) = self.items.iter().position(|e| {
            e.id == snapshot.id
                && e.stored_id() == snapshot.stored_id()
                && e.recognized_text.is_none()
        }) else {
            return Ok(());
        };
        let mut items = self.rows();
        let e = items[at].edit(&self.items);
        if e.title == "Image"
            && !text.trim().is_empty()
            && let Some(line) = text.split(['\r', '\n']).find(|s| !s.is_empty())
        {
            e.title = line.to_owned();
        }
        e.recognized_text = Some(text.into());
        self.save(items)
    }

    pub fn available_keys(&self, id: Uuid) -> Vec<String> {
        "bdefghijklmnorstuy[];'./-=\\"
            .chars()
            .map(|k| k.to_string())
            .filter(|key| {
                !crate::shortcut::pin_label(key, &self.options).is_empty()
                    && self
                        .items
                        .iter()
                        .all(|e| e.id == id || e.pin.as_ref() != Some(key))
            })
            .collect()
    }

    pub fn toggle_pin(&mut self, id: Uuid) -> Result<()> {
        let Some(at) = self.items.iter().position(|e| e.id == id) else {
            return Ok(());
        };
        let mut items = self.rows();
        let mut row = items.remove(at);
        let e = row.edit(&self.items);
        if e.pin.take().is_some() {
            e.pin_apps.clear();
            e.is_template = false;
        } else {
            let keys = self.available_keys(id);
            let key = if keys.is_empty() {
                String::new()
            } else {
                keys[(Uuid::new_v4().as_u128() % keys.len() as u128) as usize].clone()
            };
            e.pin = Some(key);
        }
        items.push(row);
        self.save(items)
    }

    fn pin_index(&self, id: Uuid) -> Option<usize> {
        self.items
            .iter()
            .position(|e| e.id == id && e.pin.is_some())
    }

    pub fn move_pin_to(&mut self, id: Uuid, target: Uuid) -> Result<()> {
        if let (Some(a), Some(b)) = (self.pin_index(id), self.pin_index(target)) {
            self.move_pin(id, b as i32 - a as i32)?;
        }
        Ok(())
    }

    pub fn move_pin(&mut self, id: Uuid, delta: i32) -> Result<()> {
        let Some(at) = self.pin_index(id) else {
            return Ok(());
        };
        let Some(next) = at.checked_add_signed(delta as isize) else {
            return Ok(());
        };
        if next == at || !self.items.get(next).is_some_and(|e| e.pin.is_some()) {
            return Ok(());
        }
        let mut items = self.rows();
        let moved = items.remove(at);
        items.insert(next, moved);
        self.save(items)
    }

    pub fn edit_item(
        &mut self,
        id: Uuid,
        title: &str,
        key: Option<&str>,
        replacement_text: Option<&str>,
        pin_apps: Option<&str>,
        is_template: Option<bool>,
    ) -> Result<()> {
        let at = self
            .items
            .iter()
            .position(|e| e.id == id && e.can_edit())
            .ok_or_else(invalid)?;
        let mut items = self.rows();
        let e = items[at].edit(&self.items);
        if key.is_some() != e.pin.is_some()
            || key.is_some_and(|k| !k.is_empty() && !self.available_keys(id).iter().any(|v| v == k))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "That shortcut is already in use.",
            ));
        }
        let editable = matches!(e.kind.as_str(), "Text" | "Rich text");
        e.pin = key.map(str::to_owned);
        if key.is_some()
            && let Some(apps) = pin_apps
        {
            e.pin_apps = apps.trim().into();
        }
        if let Some(value) = is_template {
            e.is_template = key.is_some() && editable && value;
        }
        let Some(text) = replacement_text else {
            e.title = title.into();
            return self.save(items);
        };
        if !editable || text.contains('\0') {
            return Err(invalid());
        }
        let mut clip = Clip::from_text(text);
        if e.formats.contains_key(&Format::LocalOnly) {
            clip.parts.insert(Format::LocalOnly, vec![0; 4]);
        }
        e.title = if e.title == title && e.title == self.load(e)?.title(!self.options.hide_symbols)
        {
            clip.title(!self.options.hide_symbols)
        } else {
            title.into()
        };
        e.kind = clip.kind().into();
        e.formats = signatures(&clip.parts);
        e.native_formats.clear();
        e.recognized_text = None;
        e.thumbnail.clear();
        let payload_id = Uuid::new_v4();
        e.payload_id = Some(payload_id);
        self.save_with_clip(items, payload_id, &clip)
    }

    pub fn delete(&mut self, id: Uuid) -> Result<()> {
        let mut rows = self.rows();
        rows.retain(|r| r.get(&self.items).id != id);
        self.save(rows)
    }

    pub fn clear(&mut self, include_pins: bool) -> Result<()> {
        let mut rows = self.rows();
        rows.retain(|r| !include_pins && r.get(&self.items).pin.is_some());
        self.save(rows)
    }

    pub fn storage_bytes(&self) -> u64 {
        fs::read_dir(&self.directory)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|f| f.metadata().ok())
            .map(|m| m.len())
            .sum()
    }
}
