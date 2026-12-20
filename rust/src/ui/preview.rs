//! F2 preview loading, cache lifetime and shared geometry for drawing,
//! tooltips and input. Only the UI thread touches the Win32 controls.
use super::*;
use std::{
    rc::Rc,
    sync::{Arc, Weak},
};

// Keep only display-sized images for the current F2 session. Never cache a
// decrypted Clip, full-size source, or text in the history renderer.
pub(super) struct Picture {
    pub pixels: Pixels,
    dimensions: (u32, u32),
    bytes: usize,
}

enum Content {
    Image(Picture),
    Text(String),
}

pub(super) struct Completion {
    ticket: Weak<()>,
    content: io::Result<Option<Content>>,
}

struct Request {
    ticket: Weak<()>,
    load: Box<dyn FnOnce() -> io::Result<Clip> + Send>,
}

#[derive(Default)]
pub(super) struct Pipeline {
    busy: bool,
    worker: Option<mpsc::SyncSender<Request>>,
    cache: VecDeque<(Uuid, Rc<Picture>)>,
}

const CACHE_LIMIT: usize = 8 * 1024 * 1024;

impl Pipeline {
    // Reuse a single sleeping worker across hover events while F2 is open.
    // There is no backlog. A request still waiting for the worker lives
    // only in the selected row's Load::Queued state.
    fn submit(&mut self, request: Request, h: usize, tx: &mpsc::Sender<Job>) -> io::Result<()> {
        debug_assert!(!self.busy);
        if self.worker.is_none() {
            let (send, receive) = mpsc::sync_channel::<Request>(1);
            let tx = tx.clone();
            thread::Builder::new()
                .name("Maccy preview".into())
                .spawn(move || {
                    for Request { ticket, load } in receive {
                        let content = load_content(&ticket, load);
                        if tx
                            .send(Job::Preview(Completion { ticket, content }))
                            .is_err()
                        {
                            break;
                        }
                        post(h as HWND, WORK, 0, 0);
                    }
                })?;
            self.worker = Some(send);
        }
        self.worker
            .as_ref()
            .unwrap()
            .try_send(request)
            .map_err(|_| io::Error::other("Preview worker unavailable"))?;
        self.busy = true;
        Ok(())
    }

    pub fn clear_cache(&mut self) {
        self.cache.clear();
    }
    fn cached(&self, id: Uuid) -> Option<Rc<Picture>> {
        self.cache
            .iter()
            .find(|(key, _)| *key == id)
            .map(|(_, pic)| pic.clone())
    }
    fn remember(&mut self, id: Uuid, image: Rc<Picture>) {
        self.cache.push_front((id, image));
        while self.cache.len() > 4
            || self
                .cache
                .iter()
                .map(|(_, p)| p.pixels.bytes.len())
                .sum::<usize>()
                > CACHE_LIMIT
        {
            self.cache.pop_back();
        }
    }
}

enum Load {
    Delay,
    Queued,
    Reading(Arc<()>),
    Ready,
}

pub(super) struct Preview {
    id: Uuid,
    payload: Uuid,
    load: Load,
    has_thumbnail: bool,
    pub pane: Pane,
    editable: bool,
    pinned: bool,
    pub image: Option<Rc<Picture>>,
    pub info: String,
    pub ocr: String,
    pub show_ocr: bool,
}

impl Preview {
    pub fn ready(&self) -> bool {
        matches!(self.load, Load::Ready)
    }

    pub fn is_image(&self) -> bool {
        self.image.is_some() || (self.has_thumbnail && !self.ready())
    }

    fn update_metadata(&mut self, e: &Entry) {
        self.editable = e.can_edit();
        self.pinned = e.pin.is_some();
        self.ocr.clear();
        self.ocr
            .push_str(e.recognized_text.as_deref().unwrap_or_default());
        self.show_ocr &= !self.ocr.is_empty() && self.is_image();
        let mut lines = vec![];
        if !e.source.is_empty() {
            lines.push(format!("{}  {}", t("Application"), e.source));
        }
        if let Some(pic) = &self.image {
            let (width, height) = pic.dimensions;
            lines.push(format!(
                "{}  {width} × {height}\r\n{}  {}",
                t("Dimensions"),
                t("Image size"),
                t("{0:N0} bytes").replace("{0:N0}", &pic.bytes.to_string())
            ));
        } else if self.is_image() {
            // Reserve both lines so the thumbnail and toolbar don't jump.
            lines.push("\r\n".into());
        }
        lines.push(format!("{}  {}", t("First copied"), picker::when(e.first)));
        lines.push(format!("{}  {}", t("Last copied"), picker::when(e.last)));
        lines.push(format!("{}  {}", t("Number of copies"), e.copies));
        self.info = lines.join("\r\n");
    }
}

// One worker at a time. Dropping the active selection revokes its ticket.
// Check between expensive stages and never hold the UI or history across I/O.
fn load_content(
    ticket: &Weak<()>,
    load: impl FnOnce() -> io::Result<Clip>,
) -> io::Result<Option<Content>> {
    if ticket.strong_count() == 0 {
        return Ok(None);
    }
    let clip = load()?;
    if ticket.strong_count() == 0 {
        return Ok(None);
    }
    let content = if let Ok((image, bytes)) = actions::decode_with_size(&clip) {
        drop(clip);
        if ticket.strong_count() == 0 {
            return Ok(None);
        }
        let dimensions = (image.width(), image.height());
        let scaled = if dimensions.0.max(dimensions.1) > 1000 {
            image.thumbnail(1000, 1000)
        } else {
            image
        };
        if ticket.strong_count() == 0 {
            return Ok(None);
        }
        Content::Image(Picture {
            pixels: Pixels::new(scaled),
            dimensions,
            bytes,
        })
    } else {
        let body = clip.preview_text();
        let body = if body.contains(['\r', '\n']) {
            body.replace("\r\n", "\n").replace(['\n', '\r'], "\r\n")
        } else {
            body
        };
        Content::Text(body)
    };
    Ok((ticket.strong_count() != 0).then_some(content))
}

impl App {
    pub fn release_preview(&mut self) -> bool {
        if self.preview.take().is_none() {
            return false;
        }
        stop(self.h, DETAIL);
        self.details.worker = None;
        self.details.clear_cache();
        true
    }

    pub fn show_preview(&mut self) -> Result<()> {
        let Some(&index) = self.rows.indices.get(self.rows.selected) else {
            return Ok(());
        };
        let e = &self.history.items[index];
        let payload = e.stored_id();
        if let Some(p) = &mut self.preview
            && (p.id, p.payload) == (e.id, payload)
        {
            p.update_metadata(e);
            if p.show_ocr {
                set(self.body, &p.ocr);
            }
            self.relayout();
            return Ok(());
        }
        stop(self.h, DETAIL);
        let image = self.details.cached(payload);
        let load = if image.is_some() {
            Load::Ready
        } else if self.preview.is_some() && !e.thumbnail.is_empty() {
            // Initial F2 is immediate. While traversing the list, use the
            // existing thumbnail until the pointer rests on this image.
            timer(self.h, DETAIL, 42);
            Load::Delay
        } else {
            Load::Queued
        };
        let mut preview = Preview {
            id: e.id,
            payload,
            load,
            image,
            has_thumbnail: !e.thumbnail.is_empty(),
            pane: Pane::default(),
            editable: false,
            pinned: false,
            info: String::new(),
            ocr: String::new(),
            show_ocr: false,
        };
        preview.update_metadata(e);
        unsafe {
            if GetWindowTextLengthW(self.body) != 0 {
                set(self.body, "");
            }
            if self.preview.is_none() {
                self.original_width = self.layout.list;
                let a = area(self.h);
                let r = screen_rect(self.h);
                let width = px(
                    self.original_width
                        + self
                            .history
                            .options
                            .preview_width
                            .unwrap_or(400)
                            .clamp(200, 16000),
                    self.layout.dpi,
                )
                .min(a.right - a.left);
                SetWindowPos(
                    self.h,
                    null_mut(),
                    r.left.min(a.right - width),
                    r.top,
                    width,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
        self.preview = Some(preview);
        self.relayout();
        self.launch_detail()
    }

    pub fn request_detail(&mut self) -> Result<()> {
        if let Some(p) = &mut self.preview
            && matches!(p.load, Load::Delay)
        {
            p.load = Load::Queued;
        }
        self.launch_detail()
    }

    fn launch_detail(&mut self) -> Result<()> {
        let Some(p) = &mut self.preview else {
            return Ok(());
        };
        if self.details.busy || !matches!(p.load, Load::Queued) {
            return Ok(());
        }
        let owner = Arc::new(());
        let request = Request {
            ticket: Arc::downgrade(&owner),
            load: Box::new(self.history.loader(p.payload)),
        };
        if let Err(error) = self.details.submit(request, self.h as usize, &self.sender) {
            self.hide_preview();
            self.draw();
            return Err(error.into());
        }
        p.load = Load::Reading(owner);
        Ok(())
    }

    pub fn finish_detail(&mut self, result: Completion) -> Result<()> {
        self.details.busy = false;
        let Some(p) = &mut self.preview else {
            return Ok(());
        };
        if !matches!(&p.load,Load::Reading(active) if result.ticket.ptr_eq(&Arc::downgrade(active)))
        {
            // A newer selection replaces the pending request, including
            // when the same entry was reopened after closing the pane.
            return self.launch_detail();
        }
        let Some(e) = self
            .rows
            .indices
            .get(self.rows.selected)
            .and_then(|i| self.history.items.get(*i))
            .filter(|e| (e.id, e.stored_id()) == (p.id, p.payload) && visible(self.h))
        else {
            return Ok(());
        };
        let was_image = p.is_image();
        p.load = Load::Ready;
        match result.content {
            Ok(Some(Content::Image(pic))) => {
                let pic = Rc::new(pic);
                if !self.history.options.presentation_mode {
                    self.details.remember(p.payload, pic.clone());
                }
                p.image = Some(pic);
                p.update_metadata(e);
            }
            Ok(Some(Content::Text(body))) => {
                set(self.body, &body);
                // EDIT paints itself. Text-only completions don't invalidate
                // the list, move any controls or regenerate image thumbnails.
                if !was_image {
                    return Ok(());
                }
                p.update_metadata(e);
            }
            Ok(None) => return Ok(()),
            Err(error) => {
                self.hide_preview();
                self.draw();
                return Err(error.into());
            }
        }
        if was_image != p.is_image() {
            self.relayout();
        }
        self.draw();
        Ok(())
    }
}

pub(super) struct Button {
    pub hit: Hit,
    pub label: &'static str,
    pub x: i32,
    pub y: i32,
    pub width: i32,
}
#[derive(Default)]
pub(super) struct Pane {
    pub buttons: Vec<Button>,
    pub body_y: i32,
    pub info_y: i32,
    pub scroll: i32,
    pub overflow: i32,
}

impl Preview {
    pub fn arrange(&mut self, h: HWND, font: HFONT, l: Layout) {
        let mut labels = Vec::new();
        if !self.ocr.trim().is_empty() {
            labels.push((Hit::Ocr, "Copy recognized text"));
        }
        labels.push((Hit::Command(3), "Smart Paste…"));
        if self.editable {
            labels.push((
                Hit::Command(4),
                if self.pinned {
                    "Edit pin…"
                } else {
                    "Edit item"
                },
            ));
        }
        labels.push((Hit::Command(0), if self.pinned { "Unpin" } else { "Pin" }));
        labels.push((Hit::Command(1), "Delete item"));
        if self.is_image() && !self.ocr.is_empty() {
            labels.push((Hit::ImageTab, "Image"));
            labels.push((Hit::OcrTab, "Recognized text"));
        }
        let pane = &mut self.pane;
        pane.buttons.clear();
        let start = l.list + 9;
        let end = l.w - 18;
        let (mut x, mut y) = (start, 9);
        unsafe {
            let dc = GetDC(h);
            let old = SelectObject(dc, font);
            for (hit, key) in labels {
                let label = t(key);
                let mut size = SIZE::default();
                let units = wide(label);
                GetTextExtentPoint32W(dc, units.as_ptr(), units.len() as i32 - 1, &mut size);
                let width = (dip(size.cx, l.dpi) + 10).min((end - start).max(1));
                if x > start && (x + width > end || hit == Hit::ImageTab) {
                    x = start;
                    y += 26;
                }
                pane.buttons.push(Button {
                    hit,
                    label,
                    x,
                    y,
                    width,
                });
                x += width + 4;
            }
            SelectObject(dc, old);
            ReleaseDC(h, dc);
        }
        let top = y + 26;
        let info_height = self.info.lines().count() as i32 * 18 + 6;
        pane.overflow = (top + 64 + info_height - l.h).max(0);
        pane.scroll = pane.scroll.clamp(0, pane.overflow);
        for button in &mut pane.buttons {
            button.y -= pane.scroll;
        }
        pane.body_y = top - pane.scroll;
        pane.info_y = l.h + pane.overflow - info_height - pane.scroll;
    }
}

impl App {
    pub fn hit(&self, x: i32, y: i32) -> Hit {
        if let Some(p) = &self.preview
            && x >= self.layout.list
        {
            for b in &p.pane.buttons {
                if (b.x..b.x + b.width).contains(&x) && (b.y..b.y + 23).contains(&y) {
                    return b.hit;
                }
            }
            return if y >= p.pane.body_y && y < p.pane.info_y && p.is_image() && !p.show_ocr {
                Hit::Image
            } else {
                Hit::None
            };
        }
        self.layout.hit(x, y, &self.rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_previews_skip_reads_and_cache_evicts_old_images() {
        let owner = Arc::new(());
        let cancelled = Arc::downgrade(&owner);
        drop(owner);
        assert!(
            load_content(&cancelled, || panic!("obsolete file read"))
                .unwrap()
                .is_none()
        );
        let owner = Arc::new(());
        let ticket = Arc::downgrade(&owner);
        assert!(
            load_content(&ticket, || {
                drop(owner);
                Ok(Clip::from_text("superseded"))
            })
            .unwrap()
            .is_none()
        );
        let mut pipeline = Pipeline::default();
        let picture = |w: i32| {
            Rc::new(Picture {
                pixels: Pixels {
                    w,
                    h: w,
                    bytes: vec![0; (w * w * 4) as usize],
                },
                dimensions: (w as u32, w as u32),
                bytes: 42,
            })
        };
        for i in 1..=6 {
            pipeline.remember(Uuid::from_u128(i), picture(8));
        }
        assert_eq!(pipeline.cache.len(), 4);
        assert!(pipeline.cached(Uuid::from_u128(2)).is_none());
        for i in 7..=9 {
            pipeline.remember(Uuid::from_u128(i), picture(1000));
        }
        assert_eq!(pipeline.cache.len(), 2);
        assert!(pipeline.cached(Uuid::from_u128(7)).is_none());
        pipeline.clear_cache();
        assert!(pipeline.cache.is_empty());
    }
}
