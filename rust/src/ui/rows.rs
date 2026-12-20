use super::*;

#[derive(Default)]
pub struct Rows {
    pub indices: Vec<usize>,
    pub recents: usize,
    pub mode: String,
    pub pin_mode: String,
    pub query: String,
    pub app: String,
    pub selected: usize,
    pub hovered: Option<usize>,
    pub scroll: i32,
    pub marks: Vec<Uuid>,
    pub offsets: Vec<i32>,
}
impl Rows {
    pub fn refresh(&mut self, items: &[Entry], p: &Preferences, keep: Option<Uuid>) {
        self.marks.retain(|id| items.iter().any(|e| e.id == *id));
        let (pins, recent): (Vec<_>, Vec<_>) =
            (0..items.len()).partition(|i| items[*i].pin.is_some());
        let (mut pins, pm) = search::filter(items, &pins, &self.query, &p.search);
        let (recent, rm) = search::filter(items, &recent, &self.query, &p.search);
        self.mode = rm;
        self.pin_mode = pm;
        if !self.app.is_empty() {
            pins.sort_by_key(|i| !self.priority(&items[*i]));
        }
        self.recents = if p.pins_at_bottom { 0 } else { pins.len() };
        self.indices = if p.pins_at_bottom {
            recent.into_iter().chain(pins).collect()
        } else {
            pins.into_iter().chain(recent).collect()
        };
        self.selected = keep
            .and_then(|id| self.indices.iter().position(|&i| items[i].id == id))
            .or_else(|| {
                self.query
                    .is_empty()
                    .then_some(self.recents)
                    .filter(|&i| i < self.indices.len())
            })
            .unwrap_or(0);
        self.hovered = None;
        if keep.is_none() {
            self.scroll = 0
        }
        self.offsets.clear();
        self.offsets.push(0);
        let th = (p.image_height.unwrap_or(40).clamp(1, 200) + 10).max(36);
        let mut next = 0;
        for &i in &self.indices {
            next += if items[i].thumbnail.is_empty() {
                36
            } else {
                th
            };
            self.offsets.push(next);
        }
    }
    pub fn priority(&self, e: &Entry) -> bool {
        e.pin.is_some() && !e.pin_apps.is_empty() && clipboard::matches_app(&self.app, &e.pin_apps)
    }
    pub fn total(&self) -> i32 {
        self.offsets.last().copied().unwrap_or_default()
    }
    pub fn at(&self, y: i32) -> Option<usize> {
        let v = y + self.scroll;
        (0..self.total())
            .contains(&v)
            .then(|| self.offsets.partition_point(|&o| o <= v) - 1)
    }
    pub fn ensure(&mut self, height: i32) {
        if self.selected < self.indices.len() {
            let top = self.offsets[self.selected];
            let end = self.offsets[self.selected + 1];
            self.scroll = self
                .scroll
                .max(end - height)
                .min(top)
                .clamp(0, (self.total() - height).max(0));
        }
    }
    pub fn key(&self, r: usize, e: &Entry) -> String {
        e.pin.clone().unwrap_or_else(|| {
            if (self.recents..self.recents + 9).contains(&r) {
                (1 + r - self.recents).to_string()
            } else {
                String::new()
            }
        })
    }
    pub fn label(&self, r: usize, e: &Entry, p: &Preferences) -> String {
        if let Some(i) = self.marks.iter().position(|id| *id == e.id) {
            return t("Stack {0}").replace("{0}", &(i + 1).to_string());
        }
        if let Some(pin) = &e.pin {
            return shortcut::pin_label(pin, p);
        }
        let k = self.key(r, e);
        if k.is_empty() { k } else { format!("Ctrl+{k}") }
    }
    pub fn mark(&mut self, id: Uuid) {
        if let Some(i) = self.marks.iter().position(|v| *v == id) {
            self.marks.remove(i);
        } else {
            self.marks.push(id)
        }
    }
}

#[derive(Default, Clone, Copy)]
pub struct Layout {
    pub w: i32,
    pub h: i32,
    pub list: i32,
    pub search: bool,
    pub search_y: i32,
    pub top: i32,
    pub end: i32,
    pub dpi: i32,
    pub action: RECT,
}
// Match the wrapped, localized privacy notice, including narrow windows.
pub(super) const NOTICE: &str = "Presentation mode is on. Text and images are blurred.";
fn banner_height(width: i32) -> i32 {
    unsafe {
        let dc = GetDC(null_mut());
        if dc.is_null() {
            return 46;
        }
        let font = make_font(12, 600, false, "");
        let old = SelectObject(dc, font);
        let mut r = RECT {
            right: (width - 70).max(1),
            ..Default::default()
        };
        let mut message = wide(t(NOTICE));
        DrawTextW(
            dc,
            message.as_mut_ptr(),
            -1,
            &mut r,
            DT_WORDBREAK | DT_CALCRECT | DT_NOPREFIX,
        );
        SelectObject(dc, old);
        DeleteObject(font);
        ReleaseDC(null_mut(), dc);
        r.bottom.max(16) + 14
    }
}
impl Layout {
    pub fn new(w: i32, h: i32, dpi: i32, query: &str, p: &Preferences, preview: bool) -> Self {
        let search =
            p.search_field == "Always" || (p.search_field == "DuringSearch" && !query.is_empty());
        let search_y = if p.presentation_mode {
            51 + banner_height(w)
        } else {
            43
        };
        let top = search_y + if search { 44 } else { 0 };
        let end = (h - if p.hide_footer { 8 } else { 51 }).max(top + 1);
        Self {
            w,
            h,
            dpi,
            action: RECT::default(),
            search,
            search_y,
            top,
            end,
            list: if preview {
                (w - p.preview_width.unwrap_or(400).max(200))
                    .max(240)
                    .min(w - 100)
            } else {
                w
            },
        }
    }
    pub fn height(self) -> i32 {
        self.end - self.top
    }
    pub fn hit(self, x: i32, y: i32, rows: &Rows) -> Hit {
        if x >= self.list {
            return Hit::None;
        }
        if y < 41 {
            return match self.list - x {
                10..=39 => Hit::Menu,
                40..=69 => Hit::Theme,
                70..=102 => Hit::Keep,
                _ => Hit::None,
            };
        }
        if y < self.top {
            return if self.search && y >= self.search_y {
                if x > self.list - 45 {
                    Hit::Command(8)
                } else {
                    Hit::Search
                }
            } else {
                Hit::None
            };
        }
        if y >= self.end {
            return if contains(self.action, x, y) {
                Hit::Use
            } else {
                Hit::None
            };
        }
        if x > self.list - 14 && rows.total() > self.height() {
            return Hit::Scroll;
        }
        rows.at(y - self.top).map(Hit::Row).unwrap_or(Hit::None)
    }
}
pub(super) fn contains(r: RECT, x: i32, y: i32) -> bool {
    (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    None,
    Menu,
    Theme,
    Keep,
    Search,
    Row(usize),
    Use,
    Scroll,
    Command(usize),
    Ocr,
    OcrTab,
    ImageTab,
    Image,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn groups_and_virtual_scroll() {
        let mut p = Preferences::default();
        let mut items: Vec<_> = (0..1000)
            .map(|i| Entry {
                id: Uuid::new_v4(),
                title: format!("Entry {i:04}"),
                ..Default::default()
            })
            .collect();
        items[0].pin = Some("d".into());
        items[1].pin = Some("k".into());
        items[1].pin_apps = "word.exe".into();
        let mut r = Rows {
            app: "word".into(),
            ..Default::default()
        };
        r.refresh(&items, &p, None);
        assert_eq!(&r.indices[..3], &[1, 0, 2]);
        assert_eq!(r.selected, 2);
        assert_eq!(r.key(2, &items[2]), "1");
        r.mark(items[2].id);
        r.query = "Entry 0999".into();
        r.refresh(&items, &p, None);
        assert_eq!(r.indices, [999]);
        r.mark(items[999].id);
        r.query.clear();
        p.pins_at_bottom = true;
        r.refresh(&items, &p, None);
        assert_eq!(r.marks, [items[2].id, items[999].id]);
        r.selected = 999;
        r.ensure(360);
        assert_eq!(r.at(359), Some(999));
        assert_eq!(r.at(360), None);
    }
}
