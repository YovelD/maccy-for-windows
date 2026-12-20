use super::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Accessibility::*;
pub fn light(key: &str) -> bool {
    unsafe {
        let mut value = 1u32;
        let mut len = 4;
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            wide(key).as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            &mut value as *mut _ as _,
            &mut len,
        );
        value != 0
    }
}
#[derive(Default, Copy, Clone, PartialEq, Eq)]
pub struct Palette {
    pub surface: u32,
    pub field: u32,
    pub ink: u32,
    pub muted: u32,
    pub line: u32,
    pub badge: u32,
    pub accent: u32,
    pub on: u32,
    pub selection: u32,
    pub selected: u32,
}
fn bgr(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}
impl Palette {
    pub fn load(theme: &str) -> Self {
        unsafe {
            let mut hc = HIGHCONTRASTW {
                cbSize: size_of::<HIGHCONTRASTW>() as u32,
                ..Default::default()
            };
            let high =
                SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, &mut hc as *mut _ as _, 0)
                    != 0
                    && hc.dwFlags & HCF_HIGHCONTRASTON != 0;
            let [
                surface,
                field,
                ink,
                muted,
                line,
                badge,
                accent,
                on,
                selection,
                selected,
            ] = if high {
                let fg = GetSysColor(COLOR_WINDOWTEXT);
                let bg = GetSysColor(COLOR_WINDOW);
                let sel = GetSysColor(COLOR_HIGHLIGHT);
                let sfg = GetSysColor(COLOR_HIGHLIGHTTEXT);
                [bg, bg, fg, fg, fg, bg, sel, sfg, sel, sfg]
            } else {
                match if theme == "System" && !light("AppsUseLightTheme") {
                    "Dark"
                } else {
                    theme
                } {
                    "Dark" => [
                        0x1D222C, 0x282F3C, 0xF2F5FC, 0xB1BDCF, 0x3A4455, 0x2E3746, 0x91BCFF,
                        0x102446, 0x2C4569, 0xE1EEFF,
                    ],
                    "Sage" => [
                        0xF7FAF5, 0xFFFFFF, 0x193B32, 0x4A6A5D, 0xD1DFD5, 0xE7EFE8, 0x106950,
                        0xFFFFFF, 0xD5EFE0, 0x094A37,
                    ],
                    "Plum" => [
                        0x271F32, 0x352A43, 0xFCF5FF, 0xCCBBD9, 0x504060, 0x3D304B, 0xDEB2FF,
                        0x321443, 0x53366A, 0xFBEBFF,
                    ],
                    _ => [
                        0xFFFFFF, 0xF6F8FC, 0x182339, 0x576781, 0xDCE3EF, 0xEFF3F9, 0x245BD6,
                        0xFFFFFF, 0xE4EEFF, 0x144496,
                    ],
                }
                .map(bgr)
            };
            Self {
                surface,
                field,
                ink,
                muted,
                line,
                badge,
                accent,
                on,
                selection,
                selected,
            }
        }
    }
}
pub fn swatch(s: &str) -> Option<u32> {
    let s = s.trim();
    let s = s.strip_prefix('#').unwrap_or(s);
    if !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(bgr(match s.len() {
        6 => v,
        3 => ((v & 0xf00) << 8 | (v & 0xf0) << 4 | v & 15) * 17,
        _ => return None,
    }))
}
pub struct Pixels {
    pub bytes: Vec<u8>,
    pub w: i32,
    pub h: i32,
}
impl Pixels {
    fn needs_upgrade(&self, height: i32, dpi: i32) -> bool {
        self.h < px(height, dpi) && self.w < px(340, dpi)
    }
    pub fn new(image: image::DynamicImage) -> Self {
        let mut pixels = image.into_rgba8();
        let (w, h) = pixels.dimensions();
        for p in pixels.pixels_mut() {
            p.0.swap(0, 2);
            if p.0[3] != 255 {
                let a = p.0[3] as u32;
                for c in &mut p.0[..3] {
                    *c = ((*c as u32 * a + 255 * (255 - a)) / 255) as u8;
                }
            }
        }
        Self {
            bytes: pixels.into_raw(),
            w: w as i32,
            h: h as i32,
        }
    }
    pub fn draw(&self, dc: HDC, x: i32, y: i32, w: i32, h: i32, center: bool) {
        unsafe {
            if w <= 0 || h <= 0 || self.w <= 0 || self.h <= 0 {
                return;
            }
            let scale = (w as f64 / self.w as f64).min(h as f64 / self.h as f64);
            let (dw, dh) = (
                (self.w as f64 * scale).round() as i32,
                (self.h as f64 * scale).round() as i32,
            );
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: self.w,
                    biHeight: -self.h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            SetStretchBltMode(dc, HALFTONE);
            SetBrushOrgEx(dc, 0, 0, null_mut());
            StretchDIBits(
                dc,
                x + if center { (w - dw) / 2 } else { 0 },
                y + (h - dh) / 2,
                dw,
                dh,
                0,
                0,
                self.w,
                self.h,
                self.bytes.as_ptr() as _,
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
}
pub struct Icon(pub HICON);
impl Drop for Icon {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DestroyIcon(self.0);
            }
        }
    }
}
#[derive(Default)]
pub struct PaintCache {
    pub(super) vector: Option<vector::Renderer>,
    glyphs: Option<glyphs::Glyphs>,
    pub thumbnails: HashMap<Uuid, Pixels>,
    pub complete: HashSet<Uuid>,
    pub icons: source_icons::SourceIcons,
    fonts: Option<Fonts>,
}
impl PaintCache {
    // Scale up only visible content. Retire high-resolution entries once
    // the total cache reaches the budget of 64 former 400x400 thumbnails.
    pub fn trim_thumbnails(&mut self, visible: &[usize], items: &[Entry]) {
        let mut bytes: usize = self.thumbnails.values().map(|pic| pic.bytes.len()).sum();
        const LIMIT: usize = 64 * 400 * 400 * 4;
        if bytes <= LIMIT {
            return;
        }
        self.thumbnails.retain(|id, pic| {
            if bytes <= LIMIT
                || visible
                    .iter()
                    .any(|&i| items.get(i).is_some_and(|e| e.stored_id() == *id))
            {
                return true;
            }
            bytes -= pic.bytes.len();
            self.complete.remove(id);
            false
        });
    }
    fn thumbnail(&mut self, e: &Entry) -> Option<&Pixels> {
        if self.thumbnails.len() >= 64 && !self.thumbnails.contains_key(&e.stored_id()) {
            self.thumbnails.clear();
            self.complete.clear();
        }
        if let std::collections::hash_map::Entry::Vacant(slot) =
            self.thumbnails.entry(e.stored_id())
        {
            let img =
                image::load_from_memory_with_format(&e.thumbnail, image::ImageFormat::Png).ok()?;
            slot.insert(Pixels::new(img));
        }
        self.thumbnails.get(&e.stored_id())
    }
}
// The picker draws in 96-DPI logical units. Windows scales these handles
// through the DC transform, including when moving between displays.
struct Fonts {
    style: String,
    handles: [HFONT; 8],
}
pub(super) fn font_specs(style: &str) -> [(i32, i32); 8] {
    [
        (13, 400),
        (16, 600),
        (16, 400),
        (11, 600),
        (12, 400),
        (13, 600),
        (13, if style == "Bold" { 700 } else { 400 }),
        (12, 600),
    ]
}
impl Fonts {
    fn new(style: &str) -> Self {
        Self {
            style: style.to_owned(),
            handles: {
                let specs = font_specs(style);
                std::array::from_fn(|i| {
                    make_font(
                        specs[i].0,
                        specs[i].1,
                        i == 2,
                        if i == 6 { style } else { "" },
                    )
                })
            },
        }
    }
}
impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            for f in self.handles {
                DeleteObject(f);
            }
        }
    }
}
struct Canvas<'a> {
    dc: HDC,
    vector: Option<&'a vector::Renderer>,
    fonts: &'a [HFONT; 8],
    saved: i32,
}
impl Drop for Canvas<'_> {
    fn drop(&mut self) {
        unsafe {
            RestoreDC(self.dc, self.saved);
        }
    }
}
impl<'a> Canvas<'a> {
    fn new(dc: HDC, dpi: i32, fonts: &'a Fonts, vector: Option<&'a vector::Renderer>) -> Self {
        unsafe {
            let saved = SaveDC(dc);
            SetMapMode(dc, MM_ANISOTROPIC);
            SetWindowExtEx(dc, 96, 96, null_mut());
            SetViewportExtEx(dc, dpi, dpi, null_mut());
            SetBkMode(dc, TRANSPARENT as i32);
            SelectObject(dc, GetStockObject(NULL_PEN));
            SelectObject(dc, GetStockObject(DC_BRUSH));
            Self {
                dc,
                vector,
                saved,
                fonts: &fonts.handles,
            }
        }
    }
    fn rect(&self, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32) {
        unsafe {
            if w <= 0 || h <= 0 {
                return;
            }
            if let Some(renderer) = self.vector {
                return renderer.rect(x, y, w, h, r, color);
            }
            SetDCBrushColor(self.dc, color);
            if r > 0 {
                RoundRect(self.dc, x, y, x + w + 1, y + h + 1, r * 2, r * 2);
            } else {
                let rect = RECT {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                };
                FillRect(self.dc, &rect, GetStockObject(DC_BRUSH));
            }
        }
    }
    fn measure(&self, s: &str, f: usize) -> i32 {
        if let Some(renderer) = self.vector
            && let Ok(width) = renderer.measure(s, f)
        {
            return width;
        }
        unsafe {
            SelectObject(self.dc, self.fonts[f]);
            let mut size = SIZE::default();
            let v = wide(s);
            GetTextExtentPoint32W(self.dc, v.as_ptr(), v.len() as i32 - 1, &mut size);
            size.cx
        }
    }
    fn text(&self, x: i32, y: i32, w: i32, h: i32, s: &str, f: usize, color: u32, flags: u32) {
        unsafe {
            if w <= 0 || h <= 0 || s.is_empty() {
                return;
            }
            if let Some(renderer) = self.vector {
                return renderer.text(x, y, w, h, s, f, color, flags);
            }
            SelectObject(self.dc, self.fonts[f]);
            SetTextColor(self.dc, color);
            let mut v = wide(s);
            let mut rect = RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            };
            // Reserve room for the ellipsis when measuring long titles. Avoid
            // DrawText repeatedly shaping the same string to find a breakpoint.
            let mut ellipsis = DT_END_ELLIPSIS;
            if flags & DT_SINGLELINE != 0 && v.len() > 64 {
                let mut fit = 0;
                let mut size = SIZE::default();
                let mut dots = SIZE::default();
                GetTextExtentPoint32W(self.dc, w!("…"), 1, &mut dots);
                if GetTextExtentExPointW(
                    self.dc,
                    v.as_ptr(),
                    v.len() as i32 - 1,
                    (w - dots.cx).max(0),
                    &mut fit,
                    null_mut(),
                    &mut size,
                ) != 0
                {
                    ellipsis = 0;
                    if size.cx > w {
                        let mut end = (fit as usize).min(v.len() - 1);
                        if end > 0 && (0xd800..=0xdbff).contains(&v[end - 1]) {
                            end -= 1
                        }
                        v.truncate(end);
                        v.push(0x2026);
                        v.push(0);
                    }
                }
            }
            DrawTextW(
                self.dc,
                v.as_mut_ptr(),
                v.len() as i32 - 1,
                &mut rect,
                flags
                    | DT_NOPREFIX
                    | ellipsis
                    | if f != 2 && localization::rtl() {
                        DT_RTLREADING
                    } else {
                        0
                    },
            );
        }
    }
    fn icon(&self, x: i32, y: i32, s: &str, c: u32) {
        self.text(x, y, 30, 28, s, 2, c, CENTER)
    }
    // Render only into an off-screen surface. The actual picker never contains
    // sharp pixels beneath a mask. Failed allocations leave the row blank.
    fn blurred(
        &self,
        h: HWND,
        left: i32,
        y: i32,
        width: i32,
        height: i32,
        entry: &Entry,
        picture: Option<&Pixels>,
        ink: u32,
        surface: u32,
    ) {
        let w = width.min(1800);
        if w <= 0 || height <= 0 {
            return;
        }
        let Some(tmp) = Buffer::create(h, w, height) else {
            return;
        };
        unsafe {
            let dc = tmp.dc;
            let saved = SaveDC(dc);
            SetDCBrushColor(dc, surface);
            let mut r = RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: height,
            };
            FillRect(dc, &r, GetStockObject(DC_BRUSH));
            if let Some(pic) = picture {
                pic.draw(dc, 0, 4, w.min(340), height - 8, false);
            } else {
                SelectObject(dc, self.fonts[0]);
                SetTextColor(dc, ink);
                SetBkMode(dc, TRANSPARENT as i32);
                let mut s = wide(&entry.title);
                DrawTextW(dc, s.as_mut_ptr(), -1, &mut r, LINE | DT_NOPREFIX);
            }
            RestoreDC(dc, saved);
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut raw = image::RgbaImage::new(w as u32, height as u32);
            let bitmap = SelectObject(dc, tmp.old);
            let lines = GetDIBits(
                dc,
                bitmap,
                0,
                height as u32,
                raw.as_mut_ptr().cast(),
                &mut info,
                DIB_RGB_COLORS,
            );
            SelectObject(dc, bitmap);
            if lines != height {
                return;
            }
            // Equivalent radius in logical pixels across per-monitor DPI changes.
            let blurred = image::imageops::fast_blur(&raw, 7.5);
            raw.fill(0);
            StretchDIBits(
                self.dc,
                left,
                y,
                w,
                height,
                0,
                0,
                w,
                height,
                blurred.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
    fn row_title(
        &self,
        mut x: i32,
        y: i32,
        right: i32,
        height: i32,
        title: &str,
        q: &str,
        mode: &str,
        p: &Preferences,
        c: Palette,
        ink: u32,
    ) {
        let mut prev = 0;
        let ranges = if q.is_empty() {
            vec![]
        } else {
            search::highlight(title, q, mode)
        };
        for range in ranges
            .into_iter()
            .chain(std::iter::once(title.len()..title.len()))
        {
            if range.start < prev || range.end > title.len() {
                continue;
            }
            for (s, font) in [(&title[prev..range.start], 0), (&title[range.clone()], 6)] {
                if x >= right {
                    return;
                }
                if !s.is_empty() {
                    self.text(
                        x,
                        y,
                        right - x,
                        height,
                        s,
                        font,
                        if font == 6 && p.highlight == "Color" {
                            c.accent
                        } else {
                            ink
                        },
                        LINE,
                    );
                    if range.start == title.len() {
                        return;
                    }
                    x += self.measure(s, font);
                }
            }
            prev = range.end;
        }
    }
}
const LINE: u32 = DT_SINGLELINE | DT_VCENTER;
const CENTER: u32 = LINE | DT_CENTER;

// Bitmaps are composited only after EndDraw. A DC render target owns the
// entire destination until then. Keep indices instead of borrowed HICONs,
// which can be invalidated by cache eviction during a long paint.
enum Raster {
    Icon(usize, i32, i32),
    Image(usize, i32, i32, i32, i32),
    Blurred(usize, i32, i32, i32, i32, u32, u32),
    Preview(i32, i32, i32, i32),
}

impl App {
    fn composite(&mut self, g: &Canvas, images: Vec<Raster>) {
        let l = self.layout;
        unsafe {
            let saved = SaveDC(g.dc);
            IntersectClipRect(g.dc, 7, l.top, l.list - 7, l.end);
            for image in images {
                match image {
                    Raster::Icon(i, x, y) => {
                        let icon = self.cache.icons.get(&self.history.items[i], l.dpi);
                        if !icon.is_null() {
                            DrawIconEx(g.dc, x, y, icon, 16, 16, 0, null_mut(), DI_NORMAL);
                        }
                    }
                    Raster::Image(i, x, y, w, h) => {
                        if let Some(pic) = self.cache.thumbnail(&self.history.items[i]) {
                            pic.draw(g.dc, x, y, w, h, false);
                        }
                    }
                    Raster::Blurred(i, x, y, w, h, ink, bg) => {
                        let entry = &self.history.items[i];
                        let pic = if entry.thumbnail.is_empty() {
                            None
                        } else {
                            self.cache.thumbnail(entry)
                        };
                        g.blurred(self.h, x, y, w, h, entry, pic, ink, bg);
                    }
                    Raster::Preview(x, y, w, h) => {
                        SelectClipRgn(g.dc, null_mut());
                        if let Some(pic) = self.preview.as_ref().and_then(|p| p.image.as_ref()) {
                            pic.pixels.draw(g.dc, x, y, w, h, true);
                        } else if let Some(&i) = self.rows.indices.get(self.rows.selected)
                            && let Some(pic) = self.cache.thumbnail(&self.history.items[i])
                        {
                            pic.draw(g.dc, x, y, w, h, true);
                        }
                    }
                }
            }
            RestoreDC(g.dc, saved);
        }
    }

    pub fn enlarge_next(&mut self) {
        if self.enlarging || !visible(self.h) || self.history.options.presentation_mode {
            return;
        }
        let l = self.layout;
        let height = self
            .history
            .options
            .image_height
            .unwrap_or(40)
            .clamp(1, 200);
        for r in self.rows.at(0).unwrap_or_default()..self.rows.indices.len() {
            if self.rows.offsets[r] >= self.rows.scroll + l.height() {
                break;
            }
            let id = self.history.items[self.rows.indices[r]].stored_id();
            if self.cache.complete.contains(&id)
                || !self
                    .cache
                    .thumbnails
                    .get(&id)
                    .is_some_and(|pic| pic.needs_upgrade(height, l.dpi))
            {
                continue;
            }
            let load = self.history.loader(id);
            let send = self.sender.clone();
            let h = self.h as usize;
            self.enlarging = thread::Builder::new()
                .name("Maccy thumbnail".into())
                .spawn(move || {
                    let result = load()
                        .ok()
                        .and_then(|clip| actions::decode(&clip).ok())
                        .map(|img| {
                            let width = px(340, l.dpi).clamp(400, 1360) as u32;
                            let height = px(200, l.dpi).clamp(400, 800) as u32;
                            Pixels::new(if img.width() > width || img.height() > height {
                                img.thumbnail(width, height)
                            } else {
                                img
                            })
                        });
                    if send.send(Job::Thumbnail(id, l.dpi, result)).is_ok() {
                        post(h as HWND, WORK, 0, 0);
                    }
                })
                .is_ok();
            break;
        }
    }
    pub fn draw(&mut self) {
        self.repaint(false)
    }

    pub fn draw_list(&mut self) {
        self.repaint(self.preview.is_some())
    }

    fn repaint(&mut self, mut list_only: bool) {
        // Only a pristine first frame may be reused. A scroll, mark, hover,
        // filter, preview, or theme change invalidates that frame.
        self.opening = None;
        let h = self.h;
        let r = client(h);
        if r.right < 1 || r.bottom < 1 {
            return;
        }
        let l = self.layout;
        let c = self.colors;
        let mut buffer = FRAME.with_borrow_mut(|f| {
            f.list = l.list;
            f.dpi = l.dpi;
            f.keep = self.keep;
            f.preview = self.preview.is_some();
            f.min_height = if self.history.options.presentation_mode {
                255
            } else {
                176
            };
            f.colors = c;
            f.buffer.take()
        });
        if buffer
            .as_ref()
            .is_none_or(|b| b.w != r.right || b.h != r.bottom)
        {
            list_only = false;
            buffer = Buffer::create(h, r.right, r.bottom)
        }
        // The right side already contains the composited preview. Clip both
        // renderers at the divider, including when falling back to GDI.
        let dirty = if list_only {
            RECT {
                right: px(l.list - 1, l.dpi).clamp(1, r.right),
                ..r
            }
        } else {
            r
        };
        if let Some(b) = &buffer {
            let style = &self.history.options.highlight;
            let fonts = self
                .cache
                .fonts
                .take()
                .filter(|f| f.style == *style)
                .unwrap_or_else(|| Fonts::new(style));
            let renderer = self
                .cache
                .vector
                .take()
                .filter(|v| v.matches(style))
                .or_else(|| vector::Renderer::new(style).ok());
            let mut images = Vec::new();
            let rendered = renderer.as_ref().is_some_and(|v| {
                if v.begin(b, l.dpi, dirty.right).is_err() {
                    return false;
                }
                self.paint(
                    &Canvas::new(b.dc, l.dpi, &fonts, Some(v)),
                    &mut images,
                    list_only,
                );
                v.end()
            });
            if rendered {
                self.cache.vector = renderer;
            } else {
                // Preserve functionality on unavailable or lost render targets.
                images.clear();
                let saved = unsafe { SaveDC(b.dc) };
                if list_only {
                    unsafe {
                        IntersectClipRect(b.dc, 0, 0, dirty.right, dirty.bottom);
                    }
                }
                self.paint(
                    &Canvas::new(b.dc, l.dpi, &fonts, None),
                    &mut images,
                    list_only,
                );
                unsafe {
                    RestoreDC(b.dc, saved);
                }
            }
            if !images.is_empty() {
                self.composite(&Canvas::new(b.dc, l.dpi, &fonts, None), images);
            }
            self.cache.fonts = Some(fonts);
        }
        FRAME.with_borrow_mut(|f| {
            f.content = (l.top, l.end, self.layout.action);
            f.buffer = buffer;
        });
        accessibility::sync(self);
        unsafe {
            InvalidateRect(h, &dirty, 0);
            UpdateWindow(h);
        }
    }
    fn paint(&mut self, g: &Canvas, images: &mut Vec<Raster>, list_only: bool) {
        let l = self.layout;
        let w = l.list;
        let p = &self.history.options;
        let c = self.colors;
        let rows = &self.rows;
        g.rect(0, 0, l.w + 1, l.h + 1, 0, c.line);
        g.rect(1, 1, l.w - 2, l.h - 2, 8, c.surface);
        if !p.hide_title {
            g.rect(17, 11, 23, 23, 6, c.accent);
            g.text(48, 7, w - 159, 29, "Maccy", 1, c.ink, LINE);
        }
        if self.keep {
            g.rect(w - 102, 8, 30, 28, 6, c.accent)
        }
        if let Some(v) = g.vector {
            if !p.hide_title {
                v.paths(20.5, 14.5, glyphs::BOARD, 0., 1.4, c.on);
            }
            v.paths(
                (w - 95) as f32,
                14.,
                glyphs::PIN,
                if self.keep { 0. } else { 35. },
                1.3,
                if self.keep { c.on } else { c.muted },
            );
        } else {
            let glyphs = glyphs::Glyphs::get(&mut self.cache.glyphs, c);
            if !p.hide_title {
                glyphs.logo.draw(g.dc, 21, 15, 16, 16, true);
            }
            (if self.keep {
                &glyphs.pinned
            } else {
                &glyphs.loose
            })
            .draw(g.dc, w - 95, 14, 16, 16, true);
        }
        g.icon(w - 70, 8, "\u{e790}", c.muted);
        g.icon(w - 40, 8, "\u{e712}", c.muted);
        if p.presentation_mode {
            let height = l.search_y - 51;
            g.rect(13, 43, w - 26, height, 7, c.selection);
            g.icon(16, 43 + (height - 28) / 2, "\u{ed1a}", c.selected);
            g.text(
                48,
                50,
                w - 70,
                height - 12,
                t(NOTICE),
                7,
                c.selected,
                DT_WORDBREAK,
            );
        }
        if l.search {
            let y = l.search_y;
            g.rect(13, y, w - 26, 35, 8, c.accent);
            g.rect(14, y + 1, w - 28, 33, 7, c.field);
            g.icon(18, y + 3, "\u{e721}", c.muted);
            // The native EDIT covers this region. Its empty state copies
            // from the backing frame so the hint uses the same text renderer.
            g.text(
                50,
                y + 7,
                w - 100,
                21,
                t("Search clipboard history"),
                0,
                c.muted,
                LINE,
            );
            if !rows.query.is_empty() {
                g.icon(w - 44, y + 3, "\u{e711}", c.muted);
            }
        }
        if rows.indices.is_empty() {
            let msg = if !rows.query.is_empty() {
                "No matching items"
            } else if p.paused {
                "Clipboard capture is paused"
            } else {
                "Copy something to start your history"
            };
            g.text(16, l.top, w - 32, l.height(), t(msg), 0, c.muted, CENTER);
        } else {
            unsafe {
                let saved = SaveDC(g.dc);
                IntersectClipRect(g.dc, 7, l.top, w - 7, l.end);
                if let Some(v) = g.vector {
                    v.clip(7, l.top, w - 14, l.height());
                }
                let first = rows.at(0).unwrap_or_default();
                let gutter = if rows.total() > l.height() { 5 } else { 0 };
                for r in first..rows.indices.len() {
                    let y = l.top + rows.offsets[r] - rows.scroll;
                    if y >= l.end {
                        break;
                    }
                    let height = rows.offsets[r + 1] - rows.offsets[r];
                    let index = rows.indices[r];
                    let e = &self.history.items[index];
                    let current = r == rows.selected && self.focus == 0;
                    let ink = if current { c.selected } else { c.ink };
                    if current {
                        g.rect(10, y, w - 20 - gutter, height, 7, c.selection);
                        g.rect(12, y + (height - 18) / 2, 3, 18, 2, c.accent);
                    }
                    let label = rows.label(r, e, p);
                    let mut right = w - 19 - gutter;
                    if !label.is_empty() {
                        let badge = g.measure(&label, 3) + 10;
                        right -= badge;
                        g.rect(right, y + (height - 18) / 2, badge, 18, 4, c.badge);
                        g.text(right, y, badge, height, &label, 3, c.muted, CENTER);
                        right -= 8;
                    }
                    let mut x = 21;
                    if p.show_app_icons && !p.presentation_mode {
                        let icon = self.cache.icons.get(e, l.dpi);
                        if !icon.is_null() {
                            images.push(Raster::Icon(index, x, y + (height - 16) / 2));
                            x += 22;
                        }
                    }
                    if e.pin.is_some() || !p.hide_type_icons {
                        let symbol = if e.pin.is_some() {
                            "\u{e718}"
                        } else {
                            match e.kind.as_str() {
                                "Files" => "\u{e8b7}",
                                "Image" => "\u{eb9f}",
                                "Rich text" => "\u{e8e9}",
                                _ if e.title.starts_with("https://")
                                    || e.title.starts_with("http://") =>
                                {
                                    "\u{e71b}"
                                }
                                _ => "\u{e8e4}",
                            }
                        };
                        g.icon(
                            x - 7,
                            y + (height - 28) / 2,
                            symbol,
                            if rows.priority(e) { c.accent } else { c.muted },
                        );
                        x += 26;
                    }
                    if p.presentation_mode && rows.hovered != Some(r) {
                        images.push(Raster::Blurred(
                            index,
                            x,
                            y,
                            right - x,
                            height,
                            ink,
                            if current { c.selection } else { c.surface },
                        ));
                    } else if !e.thumbnail.is_empty()
                        && let Some(pic) = self.cache.thumbnail(e)
                    {
                        let mh = p.image_height.unwrap_or(40).clamp(1, 200);
                        let needs_upgrade = pic.needs_upgrade(mh, l.dpi);
                        images.push(Raster::Image(
                            index,
                            x,
                            y + (height - mh) / 2,
                            (right - x).min(340),
                            mh,
                        ));
                        if needs_upgrade
                            && !p.presentation_mode
                            && !self.enlarging
                            && !self.cache.complete.contains(&e.stored_id())
                        {
                            timer(self.h, ENLARGE, 100);
                        }
                    } else {
                        if !p.hide_swatches
                            && !p.presentation_mode
                            && let Some(color) = swatch(&e.title)
                        {
                            g.rect(x, y + (height - 14) / 2, 14, 14, 4, color);
                            x += 21;
                        }
                        g.row_title(
                            x,
                            y,
                            right,
                            height,
                            &e.title,
                            &rows.query,
                            if e.pin.is_some() {
                                &rows.pin_mode
                            } else {
                                &rows.mode
                            },
                            p,
                            c,
                            ink,
                        );
                    }
                }
                if let Some(v) = g.vector {
                    v.unclip();
                }
                RestoreDC(g.dc, saved);
                if rows.total() > l.height() {
                    let thumb = (l.height() * l.height() / rows.total()).max(14);
                    let y =
                        l.top + rows.scroll * (l.height() - thumb) / (rows.total() - l.height());
                    g.rect(w - 11, y, 5, thumb, 3, c.muted);
                }
            }
        }
        self.layout.action = RECT::default();
        if !p.hide_footer {
            let y = l.h - 45;
            g.rect(1, y, w - 1, 1, 0, c.line);
            g.icon(12, y + 8, "\u{e81c}", c.muted);
            let count = if rows.marks.is_empty() {
                format!(
                    "{}{}{}",
                    if p.paused { t("Paused · ") } else { "" },
                    rows.indices.len(),
                    t(if rows.indices.len() == 1 {
                        " item"
                    } else {
                        " items"
                    })
                )
            } else {
                let mut count = t("{0} marked").replace("{0}", &rows.marks.len().to_string());
                if rows.marks.len() > 1 {
                    count.push_str(" · ↵ → Ctrl+V");
                } else if let key = shortcut::gesture(5, p)
                    && key.0 != 0
                {
                    count.push_str(" · ");
                    count.push_str(&key.to_string());
                }
                count
            };
            let action = t(if rows.marks.len() > 1 {
                "Start stack  ↵"
            } else if p.paste_by_default {
                "Paste  ↵"
            } else {
                "Copy  ↵"
            });
            let width = (g.measure(action, 5) + 20).max(86).min(w / 2);
            let count_width = w - width - 65;
            let count = if rows.marks.len() > 1 && g.measure(&count, 4) > count_width {
                format!("{} · ↵ → Ctrl+V", rows.marks.len())
            } else {
                count
            };
            g.text(41, y, count_width, 44, &count, 4, c.muted, LINE);
            // Share the measured, localized button with both click paths
            // (including WM_MOUSEACTIVATE when Keep on top is enabled).
            self.layout.action = RECT {
                left: w - width - 14,
                top: y + 9,
                right: w - 14,
                bottom: y + 37,
            };
            if self.focus == 1 {
                g.rect(w - width - 15, y + 5, width + 5, 33, 8, c.ink);
            }
            g.rect(
                w - width - 14,
                y + 9,
                width,
                28,
                6,
                if rows.indices.is_empty() && rows.marks.is_empty() {
                    c.muted
                } else {
                    c.accent
                },
            );
            g.text(w - width - 14, y + 9, width, 28, action, 5, c.on, CENTER);
        }
        if self.focus == 2 {
            g.rect(w - 40, 8, 30, 28, 5, c.accent);
            g.icon(w - 40, 8, "\u{e712}", c.on);
        }
        if !list_only && let Some(preview) = &self.preview {
            g.rect(w - 1, 1, 1, l.h - 2, 0, c.line);
            let pw = l.w - w - 27;
            let x = w + 8;
            let pane = &preview.pane;
            for b in &pane.buttons {
                let active = matches!(
                    (b.hit, preview.show_ocr),
                    (Hit::ImageTab, false) | (Hit::OcrTab, true)
                );
                g.rect(
                    b.x,
                    b.y + 1,
                    b.width,
                    21,
                    5,
                    if active { c.accent } else { c.badge },
                );
                g.text(
                    b.x + 3,
                    b.y,
                    b.width - 6,
                    23,
                    b.label,
                    0,
                    if active { c.on } else { c.ink },
                    CENTER,
                );
            }
            if !preview.show_ocr && preview.is_image() {
                images.push(Raster::Preview(
                    x,
                    pane.body_y,
                    pw,
                    pane.info_y - pane.body_y - 4,
                ));
            } else {
                g.rect(
                    x,
                    pane.body_y,
                    pw,
                    pane.info_y - pane.body_y - 5,
                    0,
                    c.field,
                )
            }
            g.text(
                x,
                pane.info_y,
                pw,
                l.h - pane.info_y,
                &preview.info,
                0,
                c.ink,
                DT_WORDBREAK,
            );
            g.rect(l.w - 7, l.h / 2 - 18, 3, 36, 2, c.muted);
        }
    }
}
