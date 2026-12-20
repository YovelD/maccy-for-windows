use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use clipboard::{ClipError, PasteHook};
use serde_json::{Value, json};

fn paste_mode(p: &Preferences, mods: u32, stack: bool) -> (bool, bool) {
    let shift = mods & 4 != 0;
    let alt = mods & 1 != 0;
    let paste = (alt && shift) || (p.paste_by_default ^ alt);
    (paste, (paste || stack) && (p.plain_by_default ^ shift))
}
impl App {
    pub fn selected(&self) -> Option<&Entry> {
        self.rows
            .indices
            .get(self.rows.selected)
            .and_then(|i| self.history.items.get(*i))
    }
    pub fn selected_id(&self) -> Option<Uuid> {
        self.selected().map(|e| e.id)
    }
    fn entry(&self, id: Uuid) -> Result<&Entry> {
        self.history
            .items
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| "Item not found.".into())
    }
    pub fn changed(&mut self) -> Result<()> {
        self.details.clear_cache();
        self.invalidate_opening();
        if self
            .stack
            .as_ref()
            .is_some_and(|s| s.items.iter().any(|&id| self.entry(id).is_err()))
        {
            self.cancel_stack()
        }
        self.sync_tray(false);
        self.cache
            .thumbnails
            .retain(|id, _| self.history.items.iter().any(|e| e.stored_id() == *id));
        self.cache
            .complete
            .retain(|id| self.cache.thumbnails.contains_key(id));
        if visible(self.h) {
            self.refresh(self.current)?;
        }
        Ok(())
    }
    pub fn expire(&mut self) -> Result<()> {
        if self.history.expire()? {
            self.changed()?
        }
        Ok(())
    }
    pub fn pause(&mut self, paused: bool) -> Result<()> {
        if self.history.options.paused != paused {
            let mut p = self.history.options.clone();
            p.paused = paused;
            self.history.configure(p)?;
            self.skip = false;
            self.seen = clipboard::sequence();
            self.changed()?;
        }
        Ok(())
    }
    pub fn capture(&mut self) -> Result<()> {
        if self.testing {
            return Ok(());
        }
        let current = clipboard::sequence();
        if current == self.seen {
            return Ok(());
        }
        if let Some(s) = &self.stack {
            if clipboard::is_current(s.generation) {
                self.seen = current;
                return Ok(());
            }
            self.cancel_stack();
        }
        if self.history.options.paused || self.skip {
            self.seen = current;
            self.skip = false;
            return Ok(());
        }
        match clipboard::capture(self.h, &self.history.options) {
            Ok((generation, item)) => {
                self.seen = generation;
                self.attempts = 0;
                if let Some((clip, source, path)) = item {
                    self.history.add(&clip, &source, &path)?;
                    self.feedback(true, false);
                    self.changed()?;
                    if clip.has_image() {
                        self.index_next()
                    }
                }
            }
            Err(ClipError::Busy) => {
                self.attempts += 1;
                if self.attempts < 20 {
                    timer(self.h, CAPTURE, 35)
                } else {
                    self.notice("Another app kept the clipboard busy. This copy was skipped.");
                    self.attempts = 0
                }
            }
            Err(e) => return Err(e.into()),
        }
        Ok(())
    }
    pub fn index_next(&mut self) {
        if self.indexing || self.testing {
            return;
        }
        self.attempted
            .retain(|v| self.history.items.iter().any(|e| e.stored_id() == *v));
        while let Some(e) = self.history.items.iter().find(|e| {
            !e.thumbnail.is_empty()
                && e.recognized_text.is_none()
                && !self.attempted.contains(&e.stored_id())
        }) {
            self.attempted.insert(e.stored_id());
            let Ok(clip) = self.history.load(e) else {
                continue;
            };
            self.indexing = true;
            let snapshot = Box::new(e.clone());
            let tx = self.sender.clone();
            let h = self.h as usize;
            thread::spawn(move || {
                let text = clipboard::recognize(&clip);
                if tx.send(Job::Ocr(snapshot, text)).is_ok() {
                    post(h as HWND, WORK, 0, 0)
                }
            });
            break;
        }
    }
    pub fn finish_jobs(&mut self) -> Result<()> {
        while let Ok(job) = self.receiver.try_recv() {
            match job {
                Job::Preview(result) => self.finish_detail(result)?,
                Job::Thumbnail(id, dpi, image) => {
                    self.enlarging = false;
                    if let Some(slot) = self.cache.thumbnails.get_mut(&id) {
                        if let Some(image) = image {
                            *slot = image;
                        }
                        if dpi == self.layout.dpi {
                            self.cache.complete.insert(id);
                        }
                        let start = self.rows.at(0).unwrap_or_default();
                        let end = self
                            .rows
                            .offsets
                            .partition_point(|&y| y < self.rows.scroll + self.layout.height())
                            .min(self.rows.indices.len());
                        self.cache.trim_thumbnails(
                            &self.rows.indices[start.min(end)..end],
                            &self.history.items,
                        );
                        if !visible(self.h) {
                            self.invalidate_opening();
                        } else if self.rows.indices[start.min(end)..end]
                            .iter()
                            .any(|&i| self.history.items[i].stored_id() == id)
                        {
                            self.draw_list();
                            continue;
                        }
                    }
                    // The completed row may have left the viewport or the
                    // thumbnail cache while the user was scrolling. Resume
                    // upgrades for the new viewport without repainting it.
                    if visible(self.h) && !self.history.options.presentation_mode {
                        timer(self.h, ENLARGE, 100);
                    }
                }
                Job::Pasted {
                    generation,
                    stack,
                    delivered,
                } => {
                    if stack {
                        let Some(s) = self.stack.as_mut().filter(|s| s.generation == generation)
                        else {
                            continue;
                        };
                        if delivered {
                            timer(self.h, STAGE, 120)
                        } else {
                            s.staging = false;
                            s.hook.advanced();
                            let pending = s.pending.pop_front();
                            if self.history.options.notify_on_selection {
                                self.notice("The paste could not reach the destination. Focus it and press Ctrl+V to retry.")
                            }
                            if let Some((dest, replay)) = pending {
                                self.advance(dest as HWND, replay, null_mut())?
                            }
                        }
                    } else if generation == self.seen {
                        self.feedback(false, !delivered)
                    }
                }
                Job::Ocr(entry, result) => {
                    self.indexing = false;
                    if let Some(text) = result {
                        self.history.set_recognized_text(&entry, &text)?;
                        self.changed()?
                    }
                    self.index_next();
                }
                Job::Update(repo, result) => {
                    self.checking = false;
                    if self.history.options.auto_update
                        && repo == self.history.options.update_repository
                        && let Some((version, _)) = result
                    {
                        self.notice(&t("Version {0} is available.").replace("{0}", &version));
                    }
                }
            }
        }
        Ok(())
    }
    pub fn clear(&mut self, all: bool) -> Result<()> {
        self.cancel_stack();
        self.history.clear(all)?;
        self.cache = PaintCache::default();
        self.changed()?;
        if self.history.options.clear_clipboard && !self.testing {
            for n in 0..=10 {
                match clipboard::clear(self.h) {
                    Ok(()) => {
                        self.seen = clipboard::sequence();
                        break;
                    }
                    Err(ClipError::Busy) if n < 10 => thread::sleep(Duration::from_millis(20)),
                    Err(e) => return Err(e.into()),
                }
            }
        }
        Ok(())
    }
    pub fn action(&mut self, index: usize) -> Result<()> {
        let id = self.selected_id();
        match index {
            0 => {
                if let Some(id) = id {
                    self.history.toggle_pin(id)?;
                    self.changed()?
                }
            }
            1 => {
                if let Some(id) = id {
                    self.history.delete(id)?;
                    self.changed()?
                }
            }
            2 => {
                self.manual = Some(self.preview.is_none());
                self.schedule()?;
                self.draw()
            }
            3 => {
                if let Some(id) = id {
                    self.choose(vec![id], 0, true)?
                }
            }
            4 => {
                if let Some(id) = id
                    && self.selected().is_some_and(Entry::can_edit)
                {
                    self.edit(id)?;
                    self.reset_query(Some(id))?
                }
            }
            5 => {
                if let Some(id) = id {
                    self.rows.mark(id);
                    self.draw()
                }
            }
            6 | 7 => {
                if let Some(entry) = self.selected().filter(|e| e.pin.is_some()) {
                    let pins: Vec<_> = self
                        .rows
                        .indices
                        .iter()
                        .map(|&i| &self.history.items[i])
                        .filter(|e| {
                            e.pin.is_some() && self.rows.priority(e) == self.rows.priority(entry)
                        })
                        .collect();
                    if let Some(next) = pins
                        .iter()
                        .position(|v| v.id == entry.id)
                        .and_then(|i| i.checked_add_signed(if index == 6 { -1 } else { 1 }))
                        .and_then(|i| pins.get(i))
                    {
                        self.history.move_pin_to(entry.id, next.id)?;
                        self.refresh(id)?;
                    }
                }
            }
            8 => self.reset_query(None)?,
            9 | 10 => {
                let prompt = if index == 9 {
                    "Clear all unpinned clipboard history?"
                } else {
                    "Clear all clipboard history, including pinned items?"
                };
                if self.history.options.skip_clear_prompt || confirm(self.h, prompt) {
                    self.clear(index == 10)?
                }
            }
            11 => {
                let mut p = self.history.options.clone();
                accessibility::clear();
                p.presentation_mode = !p.presentation_mode;
                self.apply(p)?;
            }
            12 => {
                if !self.keep {
                    self.dismiss(false)
                }
                self.settings()?;
                self.changed()?;
            }
            _ => {}
        }
        Ok(())
    }
    pub fn cancel_stack(&mut self) {
        stop(self.h, STAGE);
        self.stack = None;
    }
    fn restore(&mut self, clip: &Clip, plain: bool, expected: Option<u32>) -> Result<()> {
        if self.testing {
            return Err("Clipboard disabled during UI benchmark".into());
        }
        for i in 0..=10 {
            match clipboard::restore(self.h, clip, plain, expected) {
                Ok(s) => {
                    self.seen = s;
                    return Ok(());
                }
                Err(ClipError::Busy) if i < 10 => thread::sleep(Duration::from_millis(30)),
                Err(e) => return Err(e.into()),
            }
        }
        unreachable!()
    }
    pub fn copy_ocr(&mut self) -> Result<()> {
        if let Some(e) = self.selected()
            && let Some(s) = e.recognized_text.as_deref().filter(|s| !s.is_empty())
        {
            let mut clip = Clip::from_text(s);
            if e.formats.contains_key(&Format::LocalOnly) {
                clip.parts.insert(Format::LocalOnly, vec![0; 4]);
            }
            self.restore(&clip, false, None)?;
            self.feedback(false, false);
        }
        Ok(())
    }
    pub fn use_selection(&mut self, mods: u32) -> Result<()> {
        let ids = if self.rows.marks.is_empty() {
            self.selected_id().into_iter().collect()
        } else {
            self.rows.marks.clone()
        };
        self.choose(ids, mods, false)
    }
    pub fn choose(&mut self, ids: Vec<Uuid>, mods: u32, smart: bool) -> Result<()> {
        let Some(&first) = ids.first() else {
            return Ok(());
        };
        self.expire()?;
        let (mut paste, mut plain) = paste_mode(&self.history.options, mods, ids.len() > 1);
        let mut templates = HashMap::new();
        let mut fields = Vec::new();
        let mut versions = vec![];
        for &id in &ids {
            let e = self.entry(id)?;
            versions.push(e.stored_id());
            if e.is_template {
                let clip = self.history.load(e)?;
                for key in actions::fields(&clip.preview_text()) {
                    if !fields.contains(&key) {
                        fields.push(key)
                    }
                }
                templates.insert(id, clip);
            }
        }
        if fields.len() > 12 {
            return Err(t("Use at most 12 fields at a time.").into());
        }
        if !templates.is_empty() {
            let Some(values) = self.prompt(&fields)? else {
                return Ok(());
            };
            let now = actions::TemplateTime::now();
            for clip in templates.values_mut() {
                *clip = now.render(clip, &values)?
            }
        }
        let e = self.entry(first)?;
        let mut clip = if let Some(c) = templates.remove(&first) {
            c
        } else {
            self.history.load(e)?
        };
        if smart {
            let ocr = e.recognized_text.clone().unwrap_or_default();
            let Some((result, do_paste)) = self.smart_dialog(&clip, &ocr)? else {
                return Ok(());
            };
            clip = result;
            paste = do_paste;
            plain = false;
        }
        self.expire()?;
        for (&id, version) in ids.iter().zip(versions) {
            if self.entry(id)?.stored_id() != version {
                return Err("Item changed.".into());
            }
        }
        self.cancel_stack();
        self.restore(&clip, plain, None)?;
        if ids.len() > 1 {
            self.stack = Some(Stack {
                hook: PasteHook::install(self.h, STACK)?,
                items: ids.into(),
                templates,
                plain,
                generation: self.seen,
                staging: false,
                pending: VecDeque::new(),
            });
        }
        self.rows.marks.clear();
        self.return_focus();
        if !self.keep {
            self.dismiss(false)
        } else {
            self.draw()
        }
        if let Some(s) = &self.stack {
            if paste {
                s.hook.advancing();
                self.advance(self.target, true, self.target_control)?
            }
            return Ok(());
        }
        if paste {
            self.paste_async(self.target, self.target_control, self.seen, false)?
        } else {
            self.feedback(false, false)
        }
        self.history.used(first)?;
        self.changed()
    }
    // Keep the thread that owns the low-level hook pumping messages while
    // waiting for modifier release or for the destination to regain focus.
    fn paste_async(&self, dest: HWND, focus: HWND, generation: u32, stack: bool) -> Result<()> {
        let tx = self.sender.clone();
        let (h, dest, focus) = (self.h as usize, dest as usize, focus as usize);
        thread::Builder::new()
            .name("Maccy paste".into())
            .spawn(move || {
                let delivered = clipboard::paste(dest as HWND, focus as HWND, generation, stack);
                if tx
                    .send(Job::Pasted {
                        generation,
                        stack,
                        delivered,
                    })
                    .is_ok()
                {
                    post(h as HWND, WORK, 0, 0)
                }
            })?;
        Ok(())
    }
    pub fn advance(&mut self, dest: HWND, replay: bool, focus: HWND) -> Result<()> {
        let Some(s) = &mut self.stack else {
            return Ok(());
        };
        if s.staging {
            s.pending.push_back((dest as usize, replay));
            return Ok(());
        }
        if !clipboard::is_current(s.generation) {
            self.cancel_stack();
            return Ok(());
        }
        let generation = s.generation;
        s.staging = true;
        if replay {
            if let Err(e) = self.paste_async(dest, focus, generation, true) {
                self.cancel_stack();
                return Err(e);
            }
        } else {
            timer(self.h, STAGE, 120)
        }
        Ok(())
    }
    pub fn stage(&mut self) -> Result<()> {
        let Some(mut s) = self.stack.take() else {
            return Ok(());
        };
        if !s.staging {
            self.stack = Some(s);
            return Ok(());
        }
        if let Some(id) = s.items.pop_front() {
            self.history.used(id)?;
            self.feedback(false, false);
            self.changed()?
        }
        let Some(&next) = s.items.front() else {
            return Ok(());
        };
        let entry = self.entry(next)?;
        let clip = if let Some(c) = s.templates.remove(&next) {
            c
        } else {
            self.history.load(entry)?
        };
        self.restore(&clip, s.plain, Some(s.generation))?;
        s.generation = self.seen;
        s.staging = false;
        s.hook.advanced();
        let pending = s.pending.pop_front();
        self.stack = Some(s);
        if let Some((dest, replay)) = pending {
            self.advance(dest as HWND, replay, null_mut())?
        }
        Ok(())
    }
    pub fn drag(&self, id: Uuid) -> Result<()> {
        let clip = self.history.load(self.entry(id)?)?;
        let png = actions::export(&clip, ".png")?;
        let file = self.history.transfers.create(&png, ".png")?;
        clipboard::drag_file(&file.to_string_lossy())?;
        Ok(())
    }
    pub fn command(&mut self, command: &str) -> Result<Value> {
        self.expire()?;
        let (verb, selector) = command
            .split_once(' ')
            .map_or((command, None), |(a, b)| (a, Some(b)));
        match verb {
            "open" if selector.is_none() => {
                self.open()?;
                return Ok(json!(true));
            }
            "capture" => {
                match selector {
                    None => {}
                    Some("pause") => self.pause(true)?,
                    Some("resume") => self.pause(false)?,
                    Some("skip-next") => self.skip = !self.history.options.paused,
                    _ => return Err("Invalid capture command.".into()),
                }
                return Ok(json!({"paused":self.history.options.paused,"skipNext":self.skip}));
            }
            "clear" if matches!(selector, None | Some("--all")) => {
                self.clear(selector.is_some())?;
                return Ok(json!(true));
            }
            "get" | "delete" | "select" => {}
            _ => return Err("Invalid command.".into()),
        }
        let id = match selector {
            None | Some("selected") if verb == "get" && visible(self.h) => self.selected_id(),
            Some(s) if Uuid::parse_str(s).is_ok() => Uuid::parse_str(s).ok(),
            _ => {
                let pos = if selector.is_none() && verb == "get" {
                    1
                } else {
                    selector
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or_default()
                };
                let bottom = self.history.options.pins_at_bottom;
                let items = &self.history.items;
                pos.checked_sub(1)
                    .and_then(|index| {
                        items
                            .iter()
                            .filter(|e| e.pin.is_some() != bottom)
                            .chain(items.iter().filter(|e| e.pin.is_some() == bottom))
                            .nth(index)
                    })
                    .map(|e| e.id)
            }
        }
        .ok_or("Item not found.")?;
        let e = self.entry(id)?;
        if verb == "delete" {
            self.history.delete(id)?;
            self.changed()?;
            return Ok(json!(true));
        }
        let mut clip = self.history.load(e)?;
        if verb == "get" {
            let mut formats = serde_json::Map::new();
            for (key, value) in &clip.parts {
                if *key != Format::LocalOnly {
                    formats.insert(format!("{key:?}"), Value::String(STANDARD.encode(value)));
                }
            }
            for (key, value) in &clip.native {
                formats.insert(key.clone(), Value::String(STANDARD.encode(value)));
            }
            return Ok(
                json!({"id":id.to_string(),"title":e.title,"kind":e.kind,"pin":e.pin,
 "text":clip.plain_text().or_else(||(clip.kind()=="Rich text").then(||clip.preview_text())),
 "files":clip.parts.contains_key(&Format::Files).then(||clip.preview_text().split('\n').map(str::to_owned).collect::<Vec<_>>()),"formats":formats}),
            );
        }
        if e.is_template {
            if !actions::fields(&clip.preview_text()).is_empty() {
                return Err(t("Open Maccy to fill in this template.").into());
            }
            clip = actions::render(&clip, &HashMap::new())?;
        }
        let from_picker = unsafe { GetForegroundWindow() == self.h };
        if !from_picker {
            self.destination(clipboard::foreground());
        }
        self.cancel_stack();
        let paste = self.history.options.paste_by_default;
        self.restore(&clip, paste && self.history.options.plain_by_default, None)?;
        if from_picker {
            self.return_focus();
            if !self.keep {
                self.dismiss(false)
            }
        }
        let pasted = paste && clipboard::paste(self.target, self.target_control, self.seen, false);
        self.history.used(id)?;
        self.feedback(false, false);
        self.changed()?;
        Ok(json!({"id":id.to_string(),"pasted":pasted}))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alternate_formatting() {
        let mut p = Preferences::default();
        assert_eq!(paste_mode(&p, 0, false), (false, false));
        assert_eq!(paste_mode(&p, 5, false), (true, true));
        p.paste_by_default = true;
        p.plain_by_default = true;
        assert_eq!(paste_mode(&p, 5, false), (true, false));
        assert_eq!(paste_mode(&p, 1, false), (false, false));
        assert_eq!(paste_mode(&p, 1, true), (false, true));
    }
}
