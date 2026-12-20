//! Native Smart Paste. A single scoped worker borrows the source for the
//! life of the dialog, coalescing keyboard navigation before image work.
use super::*;
use actions::Action;
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
use windows_sys::Win32::{
    System::SystemServices::{SS_NOPREFIX, SS_OWNERDRAW},
    UI::Controls::Dialogs::*,
};

const LIST: usize = 400;
const REVEAL: usize = 403;
const EXPORT: usize = 405;
const COPY: usize = 406;
const PASTE: usize = 407;
const READY: usize = 0x20000 + 90;

struct Rendered {
    clip: Clip,
    picture: Option<Pixels>,
    text: String,
    status: String,
}

fn render(
    source: &Clip,
    ocr: &str,
    action: Action,
    size: (u32, u32),
) -> std::result::Result<Rendered, &'static str> {
    let clip = actions::apply(action, source, ocr)?;
    let mut status = String::new();
    let mut text = String::new();
    let mut picture = None;
    if clip.has_image() {
        let mut image = actions::decode(&clip)?;
        status = format!("{} × {}", image.width(), image.height());
        if let Some(data) = clip.parts.get(&Format::Jpeg) {
            status.push_str(" · ");
            status.push_str(&t("{0:N0} bytes").replace("{0:N0}", &data.len().to_string()));
        }
        if image.width() > size.0 || image.height() > size.1 {
            image = image.thumbnail(size.0, size.1);
        }
        picture = Some(Pixels::new(image));
    } else if let Some(data) = clip.parts.get(&Format::Text) {
        // Only decode the visible prefix. Base64 images can be very large.
        let mut chars = char::decode_utf16(
            data.as_chunks::<2>()
                .0
                .iter()
                .copied()
                .map(u16::from_le_bytes),
        )
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .take_while(|&ch| ch != '\0');
        text = chars.by_ref().take(4000).collect();
        if chars.next().is_some() {
            text.push('…');
            status = t("Preview shortened. The full result will be copied.").into();
        }
        if action == Action::TextFile {
            status = t("Temporary file · Paste within 2 minutes.").into();
        }
        text = text.replace("\r\n", "\n").replace(['\r', '\n'], "\r\n");
    }
    Ok(Rendered {
        clip,
        picture,
        text,
        status,
    })
}

fn save_path(h: HWND, jpeg: bool) -> Result<Option<PathBuf>> {
    let mut buffer = vec![0u16; 32768];
    let suggested = wide(
        &chrono::Local::now()
            .format("Maccy-%Y%m%d-%H%M%S")
            .to_string(),
    );
    buffer[..suggested.len()].copy_from_slice(&suggested);
    let mut request = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: h,
        lpstrFilter: w!(
            "PNG (*.png)\0*.png\0JPEG (*.jpg, *.jpeg)\0*.jpg;*.jpeg\0WebP (*.webp)\0*.webp\0"
        ),
        nFilterIndex: if jpeg { 2 } else { 1 },
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
        lpstrDefExt: if jpeg { w!("jpg") } else { w!("png") },
        Flags: OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | OFN_OVERWRITEPROMPT
            | OFN_DONTADDTORECENT,
        ..Default::default()
    };
    unsafe {
        if GetSaveFileNameW(&mut request) == 0 {
            return if CommDlgExtendedError() == 0 {
                Ok(None)
            } else {
                Err("Could not complete this action.".into())
            };
        }
    }
    let path = OsString::from_wide(buffer.split(|&v| v == 0).next().unwrap_or_default());
    Ok(Some(PathBuf::from(path)))
}

impl App {
    pub(super) fn smart_dialog(
        &mut self,
        source: &Clip,
        ocr: &str,
    ) -> Result<Option<(Clip, bool)>> {
        let form = Form::new(self.h, t("Smart Paste · Maccy"), 650, 388, self.colors)?;
        form.stretch(41, 298);
        let mut revealed = !self.history.options.presentation_mode;
        let paste_default = self.history.options.paste_by_default;
        let actions = actions::available(source, ocr);
        form.heading(t("Smart Paste"), 18, 10, 242);
        let list = form.control(
            LIST,
            "LISTBOX",
            "",
            (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32 | WS_TABSTOP | WS_VSCROLL,
            16,
            41,
            247,
            257,
        );
        form.control(411, "STATIC", t("Preview"), SS_NOPREFIX, 280, 14, 350, 22);
        let text_box = form.control(
            401,
            "EDIT",
            "",
            (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32 | WS_VSCROLL | WS_TABSTOP,
            278,
            41,
            356,
            257,
        );
        let picture = form.control(402, "STATIC", "", SS_OWNERDRAW, 278, 41, 356, 257);
        let reveal = form.button(REVEAL, t("Show preview"), 348, 154, 216);
        let status = form.control(404, "STATIC", "", SS_NOPREFIX, 18, 306, 615, 38);
        let save = form.button(EXPORT, t("Save as…"), 16, 345, 170);
        form.button(2, t("Cancel"), 298, 345, 106);
        let copy = form.button(COPY, t("Copy"), 412, 345, 106);
        let paste = form.button(PASTE, t("Paste"), 526, 345, 108);
        let enable = |enabled: bool| unsafe {
            EnableWindow(copy, enabled as i32);
            EnableWindow(paste, enabled as i32);
        };
        let reset = || {
            enable(false);
            show(text_box, false);
            show(picture, false);
            form.preview(picture, None);
            show(save, false);
            set(status, t("Processing…"));
            set(text_box, "");
        };
        unsafe {
            for (_, label) in &actions {
                SendMessageW(list, LB_ADDSTRING, 0, wide(t(label)).as_ptr() as isize);
            }
            SendMessageW(list, LB_SETITEMHEIGHT, 0, px(32, form.dpi) as isize);
            SendMessageW(list, LB_SETCURSEL, 0, 0);
            SendMessageW(
                if paste_default { paste } else { copy },
                BM_SETSTYLE,
                BS_DEFPUSHBUTTON as usize,
                1,
            );
            SendMessageW(
                text_box,
                EM_SETMARGINS,
                3,
                (px(8, form.dpi) * 65537) as isize,
            );
        }
        reset();
        show(reveal, !revealed);
        form.open(list);
        let hwnd = form.h as usize;
        let target = (px(338, form.dpi) as u32, px(239, form.dpi) as u32);
        thread::scope(|scope| {
            let (request, work) = mpsc::channel::<(usize, Action)>();
            let (finished, results) = mpsc::channel();
            thread::Builder::new()
                .name("Smart Paste".into())
                .spawn_scoped(scope, move || {
                    while let Ok((mut generation, mut action)) = work.recv() {
                        if source.has_image() {
                            loop {
                                match work.recv_timeout(Duration::from_millis(80)) {
                                    Ok(job) => (generation, action) = job,
                                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                                    Err(mpsc::RecvTimeoutError::Timeout) => break,
                                }
                            }
                        }
                        let value = render(source, ocr, action, target);
                        if finished.send((generation, value)).is_err() {
                            return;
                        }
                        post(hwnd as HWND, WM_APP + 90, 0, 0);
                    }
                })?;
            let mut current = actions[0].0;
            let mut generation = 0;
            let mut output: Option<Rendered> = None;
            request.send((generation, current))?;
            loop {
                let (id, notification) = form.next(self)?;
                match id {
                    2 => return Ok(None),
                    LIST if notification == LBN_SELCHANGE as usize => {
                        let index = unsafe { SendMessageW(list, LB_GETCURSEL, 0, 0) } as usize;
                        let Some(&(action, _)) = actions.get(index) else {
                            continue;
                        };
                        if current == action {
                            continue;
                        }
                        current = action;
                        generation += 1;
                        output = None;
                        reset();
                        request.send((generation, action))?;
                    }
                    READY => {
                        let Ok((serial, result)) = results.try_recv() else {
                            continue;
                        };
                        if serial != generation {
                            continue;
                        }
                        match result {
                            Err(key) => set(status, t(key)),
                            Ok(value) => {
                                enable(value.picture.is_some() || !value.text.is_empty());
                                set(status, &value.status);
                                show(save, value.picture.is_some());
                                output = Some(value);
                            }
                        }
                    }
                    REVEAL => {
                        revealed = true;
                        show(reveal, false);
                        unsafe {
                            SetFocus(list);
                        }
                    }
                    EXPORT => {
                        if let Some(value) = &output
                            && value.clip.has_image()
                            && let Some(path) = save_path(form.h, current == Action::Jpeg)?
                        {
                            let ext = path
                                .extension()
                                .and_then(|e| e.to_str())
                                .unwrap_or_default();
                            let bytes = actions::export(&value.clip, ext);
                            let saved =
                                bytes.is_ok_and(|bytes| std::fs::write(path, bytes).is_ok());
                            set(
                                status,
                                t(if saved {
                                    "Image saved."
                                } else {
                                    "Could not complete this action."
                                }),
                            );
                        }
                    }
                    1 | 3 | COPY | PASTE => {
                        let Some(result) = output.take() else {
                            continue;
                        };
                        if !result.clip.has_image() && result.text.is_empty() {
                            output = Some(result);
                            continue;
                        }
                        let paste = match id {
                            1 => paste_default,
                            3 => !paste_default,
                            PASTE => true,
                            _ => false,
                        };
                        let clip = if current == Action::TextFile {
                            let text = result.clip.plain_text().unwrap_or_default();
                            match self.history.transfers.create(text.as_bytes(), ".txt") {
                                Ok(path) => {
                                    Clip::from_file(&path.to_string_lossy()).inherit_privacy(source)
                                }
                                Err(_) => {
                                    set(status, t("Could not complete this action."));
                                    output = Some(result);
                                    continue;
                                }
                            }
                        } else {
                            result.clip
                        };
                        return Ok(Some((clip, paste)));
                    }
                    _ => {}
                }
                // During presentation mode keep sensitive text out of the
                // native child controls (including accessibility) until asked.
                if matches!(id, READY | REVEAL)
                    && revealed
                    && let Some(result) = &mut output
                {
                    if let Some(image) = result.picture.take() {
                        form.preview(picture, Some(image));
                        show(picture, true);
                    } else {
                        set(text_box, &result.text);
                        show(text_box, true);
                    }
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_truncation_does_not_change_clipboard_payload() {
        let text = "é🌳\n".repeat(1500);
        let preview = render(&Clip::from_text(&text), "", Action::TextFile, (300, 240)).unwrap();
        assert_eq!(preview.clip.plain_text().unwrap(), text);
        assert!(preview.text.ends_with('…'));
        assert!(preview.text.contains("\r\n"));
    }
}
