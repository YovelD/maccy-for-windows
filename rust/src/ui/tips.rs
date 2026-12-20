use super::*;

/// The tooltip is created on demand, so a process launched only to collect
/// clips never allocates a tooltip control. Do not retain text after hiding.
pub struct Tip {
    window: HWND,
    tool: TTTOOLINFOW,
    _label: Vec<u16>,
}
impl Tip {
    fn new(owner: HWND, label: &str) -> Option<Self> {
        unsafe {
            let window = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                TOOLTIPS_CLASSW,
                null(),
                WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX | TTS_NOFADE | TTS_NOANIMATE,
                0,
                0,
                0,
                0,
                owner,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if window.is_null() {
                return None;
            }
            let mut label = wide(label);
            let tool = TTTOOLINFOW {
                cbSize: size_of::<TTTOOLINFOW>() as u32,
                hwnd: owner,
                uFlags: TTF_TRACK | TTF_ABSOLUTE,
                uId: 1,
                lpszText: label.as_mut_ptr(),
                ..Default::default()
            };
            let tip = Self {
                window,
                tool,
                _label: label,
            };
            let ptr = &tip.tool as *const _ as isize;
            if SendMessageW(window, TTM_ADDTOOLW, 0, ptr) == 0 {
                return None;
            }
            SendMessageW(
                window,
                TTM_SETMAXTIPWIDTH,
                0,
                px(420, GetDpiForWindow(owner) as i32) as isize,
            );
            let p = cursor();
            SendMessageW(
                window,
                TTM_TRACKPOSITION,
                0,
                (p.x as u16 as isize) | (((p.y + 20) as u16 as isize) << 16),
            );
            SendMessageW(window, TTM_TRACKACTIVATE, 1, ptr);
            Some(tip)
        }
    }
}
impl Drop for Tip {
    fn drop(&mut self) {
        unsafe {
            SendMessageW(
                self.window,
                TTM_TRACKACTIVATE,
                0,
                &self.tool as *const _ as isize,
            );
            DestroyWindow(self.window);
        }
    }
}
impl App {
    pub fn reset_tip(&mut self) {
        stop(self.h, HOVER);
        self.tip = None;
    }
    pub fn hover(&mut self) {
        stop(self.h, HOVER);
        if self.tip.take().is_some() || !visible(self.h) || self.pressed.is_some() {
            return;
        }
        let mut point = cursor();
        unsafe {
            ScreenToClient(self.h, &mut point);
        }
        let l = self.layout;
        let (x, y) = (dip(point.x, l.dpi), dip(point.y, l.dpi));
        if x < 0 || y < 0 || x >= l.w || y >= l.h {
            return;
        }
        let p = &self.history.options;
        let label = match self.hit(x, y) {
            Hit::Row(i) if !p.presentation_mode => {
                let e = &self.history.items[self.rows.indices[i]];
                let mut label = format!("{}\n{}", e.title, t(&e.kind));
                if e.pin.is_some() {
                    label.push_str(t(" · Pinned"))
                }
                for part in [&e.pin_apps, &e.source] {
                    if !part.is_empty() {
                        label.push_str(" · ");
                        label.push_str(part)
                    }
                }
                label
            }
            Hit::Menu => t("History menu").into(),
            Hit::Use if self.rows.marks.len() > 1 => format!(
                "{}\n{}  Ctrl+V",
                t("Start stack  ↵"),
                t("Paste next stack item")
            ),
            Hit::Theme => t("History theme").into(),
            Hit::Keep => t(if self.keep {
                "Stop keeping Maccy on top"
            } else {
                "Keep Maccy on top after pasting"
            })
            .into(),
            Hit::Command(i) => format!("{}  {}", t(ACTIONS[i].1), shortcut::gesture(i, p)),
            Hit::Ocr if self.preview.as_ref().is_some_and(|v| !v.ocr.is_empty()) => {
                t("Copy recognized text").into()
            }
            Hit::OcrTab if self.preview.as_ref().is_some_and(|v| !v.ocr.is_empty()) => {
                t("Recognized text").into()
            }
            Hit::None if p.presentation_mode && (42..l.search_y).contains(&y) => {
                t("Hover over an item to remove the blur.").into()
            }
            _ => return,
        };
        self.tip = Tip::new(self.h, &label);
        if self.tip.is_some() {
            timer(self.h, HOVER, 4500)
        }
    }
}
