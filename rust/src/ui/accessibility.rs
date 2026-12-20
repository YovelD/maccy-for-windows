//! MSAA implementation for the virtualized, GDI-painted result list. Only
//! visible rows and the current selection are exposed. A client never holds
//! a reference to App or a copy of the snapshot: closing the window revokes
//! all providers, including COM proxies retained by a screen reader.
#![allow(non_snake_case)]
use super::{App, Entry, px, t, visible};
use std::{
    cell::RefCell,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};
use uuid::Uuid;
use windows::{
    Win32::{
        Foundation::{E_INVALIDARG, E_NOTIMPL, HWND as Window, WPARAM as Param},
        System::{Com::*, Variant::VARIANT},
        UI::Accessibility::{
            AccessibleObjectFromWindow, IAccessible, IAccessible_Impl, LresultFromObject,
        },
    },
    core::{BSTR, Error, GUID, HRESULT, Interface, PCWSTR, Result, implement},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    UI::{Accessibility::*, Controls::STATE_SYSTEM_OFFSCREEN, WindowsAndMessaging::*},
};

pub(super) const SELECT: u32 = WM_APP + 23;
static NEXT: AtomicUsize = AtomicUsize::new(1);

struct Row {
    id: Uuid,
    index: usize,
    name: String,
    key: String,
    rect: RECT,
    token: usize,
}

#[derive(Default)]
struct List {
    hwnd: usize,
    rows: Vec<Row>,
    selected: Option<Uuid>,
    controls: Vec<usize>,
    name: String,
}
type Shared = Arc<Mutex<Option<List>>>;
thread_local! {
    static ACTIVE: RefCell<Option<Shared>> = const { RefCell::new(None) };
}

pub(super) fn clear() {
    if let Some(tree) = ACTIVE.take() {
        *tree.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

fn row_name(entry: &Entry, private: bool, index: usize) -> String {
    if private {
        return format!("{} {}", t(&entry.kind), index + 1);
    }
    entry.title.chars().take(200).collect()
}

pub(super) fn sync(app: &App) {
    if !visible(app.h) {
        return;
    }
    let rows = &app.rows;
    let layout = app.layout;
    let p = &app.history.options;
    let tree =
        ACTIVE.with_borrow_mut(|current| current.get_or_insert_with(Default::default).clone());
    // Work is bounded by the viewport, regardless of history size. Do not
    // allocate COM objects while painting or hold the lock over a Win32 call.
    let controls = [app.query, app.body]
        .into_iter()
        .filter(|&h| visible(h) && (h != app.body || !p.presentation_mode))
        .map(|h| h as usize)
        .collect::<Vec<_>>();
    let start = rows.at(0).unwrap_or_default();
    let end = rows
        .offsets
        .partition_point(|&y| y < rows.scroll + layout.height())
        .min(rows.indices.len());
    let selected = app.selected_id();
    let mut guard = tree.lock().unwrap_or_else(|e| e.into_inner());
    let list = guard.get_or_insert_with(List::default);
    let mut reorder = list.controls != controls;
    let mut changed = list.selected != selected;
    list.hwnd = app.h as usize;
    list.controls = controls;
    list.selected = selected;
    list.name = t("Clipboard history").to_owned();
    let extra = (rows.selected < rows.indices.len() && !(start..end).contains(&rows.selected))
        .then_some(rows.selected);
    let mut count = 0;
    let mut child = 0;
    for (n, index) in (start..end).chain(extra).enumerate() {
        let Some(e) = app.history.items.get(rows.indices[index]) else {
            break;
        };
        let d = |v| px(v, layout.dpi);
        let y =
            |i: usize| d(layout.top + (rows.offsets[i] - rows.scroll).clamp(0, layout.height()));
        let rect = RECT {
            left: d(8),
            right: d(layout.list - 12),
            top: y(index),
            bottom: y(index + 1),
        };
        if list.rows.get(n).is_none_or(|r| r.id != e.id) {
            reorder = true;
        }
        let row = Row {
            id: e.id,
            index,
            name: row_name(e, p.presentation_mode, index),
            key: rows.label(index, e, p),
            rect,
            token: list
                .rows
                .get(n)
                .filter(|r| r.id == e.id)
                .map(|r| r.token)
                .unwrap_or_else(|| NEXT.fetch_add(1, Ordering::Relaxed)),
        };
        if Some(e.id) == selected {
            child = n as i32 + 1;
            changed |= list
                .rows
                .get(n)
                .is_none_or(|r| r.name != row.name || r.key != row.key);
        }
        if n == list.rows.len() {
            list.rows.push(row)
        } else {
            list.rows[n] = row
        }
        count += 1;
    }
    reorder |= count != list.rows.len();
    list.rows.truncate(count);
    drop(guard);
    unsafe {
        if reorder {
            NotifyWinEvent(EVENT_OBJECT_REORDER, app.h, OBJID_CLIENT, 0);
        }
        if changed && child != 0 {
            NotifyWinEvent(EVENT_OBJECT_SELECTION, app.h, OBJID_CLIENT, child);
        }
    }
}

pub(super) fn selection(app: &App, token: WPARAM) -> Option<usize> {
    if !visible(app.h) {
        return None;
    }
    let tree = ACTIVE.with_borrow(Clone::clone)?;
    let lock = tree.lock().ok()?;
    let row = lock.as_ref()?.rows.iter().find(|r| r.token == token)?;
    let item = app.history.items.get(*app.rows.indices.get(row.index)?)?;
    (row.id == item.id).then_some(row.index)
}

pub(super) fn get_object(h: HWND, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if l as i32 != OBJID_CLIENT || !visible(h) {
        return None;
    }
    let tree = ACTIVE.with_borrow(Clone::clone)?;
    if tree.lock().ok()?.as_ref()?.hwnd != h as usize {
        return None;
    }
    let object: IAccessible = Provider { tree, row: None }.into();
    Some(unsafe { LresultFromObject(&IAccessible::IID, Param(w), &object) }.0)
}

#[implement(IAccessible)]
struct Provider {
    tree: Shared,
    row: Option<Uuid>,
}

fn unavailable() -> Error {
    HRESULT(0x80010108u32 as i32).into() // RPC_E_DISCONNECTED
}

fn native(hwnd: usize) -> Result<IDispatch> {
    let mut p = std::ptr::null_mut();
    unsafe {
        AccessibleObjectFromWindow(
            Window(hwnd as _),
            OBJID_WINDOW as u32,
            &IAccessible::IID,
            &mut p,
        )?;
        if p.is_null() {
            return Err(unavailable());
        }
        IAccessible::from_raw(p).cast()
    }
}

impl Provider_Impl {
    fn read<T>(&self, f: impl FnOnce(&List, Option<&Row>) -> Result<T>) -> Result<T> {
        let lock = self.tree.lock().map_err(|_| unavailable())?;
        let list = lock.as_ref().ok_or_else(unavailable)?;
        let row = match self.row {
            Some(id) => Some(
                list.rows
                    .iter()
                    .find(|r| r.id == id)
                    .ok_or_else(unavailable)?,
            ),
            None => None,
        };
        f(list, row)
    }
    fn element<T>(&self, target: &VARIANT, f: impl FnOnce(&List, Option<&Row>) -> T) -> Result<T> {
        let child = i32::try_from(target)?;
        self.read(|list, own| {
            if child == 0 {
                return Ok(f(list, own));
            }
            if child < 0 || own.is_some() {
                return Err(E_INVALIDARG.into());
            }
            let row = list.rows.get(child as usize - 1).ok_or(E_INVALIDARG)?;
            Ok(f(list, Some(row)))
        })
    }
    fn dispatch(&self, row: Option<Uuid>) -> Result<IDispatch> {
        let provider: IAccessible = Provider {
            tree: self.tree.clone(),
            row,
        }
        .into();
        provider.cast()
    }
}

impl IDispatch_Impl for Provider_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> {
        Ok(0)
    }
    fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> {
        Err(E_NOTIMPL.into())
    }
    fn GetIDsOfNames(
        &self,
        _: *const GUID,
        _: *const PCWSTR,
        _: u32,
        _: u32,
        _: *mut i32,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn Invoke(
        &self,
        _: i32,
        _: *const GUID,
        _: u32,
        _: DISPATCH_FLAGS,
        _: *const DISPPARAMS,
        _: *mut VARIANT,
        _: *mut EXCEPINFO,
        _: *mut u32,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

impl IAccessible_Impl for Provider_Impl {
    fn accParent(&self) -> Result<IDispatch> {
        let h = self.read(|list, _| Ok(list.hwnd))?;
        if self.row.is_some() {
            self.dispatch(None)
        } else {
            native(h)
        }
    }
    fn accChildCount(&self) -> Result<i32> {
        self.read(|list, row| {
            Ok(if row.is_some() {
                0
            } else {
                (list.rows.len() + list.controls.len()) as i32
            })
        })
    }
    fn get_accChild(&self, v: &VARIANT) -> Result<IDispatch> {
        let child = i32::try_from(v)?;
        if self.row.is_some() || child < 1 {
            return Err(E_INVALIDARG.into());
        }
        let (row, control) = self.read(|list, _| {
            let n = child as usize - 1;
            Ok((
                list.rows.get(n).map(|r| r.id),
                list.controls.get(n.wrapping_sub(list.rows.len())).copied(),
            ))
        })?;
        if let Some(id) = row {
            self.dispatch(Some(id))
        } else {
            native(control.ok_or(E_INVALIDARG)?)
        }
    }
    fn get_accName(&self, v: &VARIANT) -> Result<BSTR> {
        self.element(v, |list, r| {
            BSTR::from(r.map_or(&list.name, |r| &r.name).as_str())
        })
    }
    fn get_accRole(&self, v: &VARIANT) -> Result<VARIANT> {
        self.element(v, |_, r| {
            VARIANT::from(if r.is_some() {
                ROLE_SYSTEM_LISTITEM
            } else {
                ROLE_SYSTEM_LIST
            } as i32)
        })
    }
    fn get_accState(&self, v: &VARIANT) -> Result<VARIANT> {
        self.element(v, |list, r| {
            let mut state = 0u32;
            if let Some(row) = r {
                state |= STATE_SYSTEM_SELECTABLE;
                if Some(row.id) == list.selected {
                    state |= STATE_SYSTEM_SELECTED;
                }
                if row.rect.bottom == row.rect.top {
                    state |= STATE_SYSTEM_OFFSCREEN;
                }
            }
            VARIANT::from(state as i32)
        })
    }
    fn get_accKeyboardShortcut(&self, v: &VARIANT) -> Result<BSTR> {
        self.element(v, |_, r| BSTR::from(r.map_or("", |row| row.key.as_str())))
    }
    fn accSelection(&self) -> Result<VARIANT> {
        match self.read(|list, r| Ok(list.selected.filter(|_| r.is_none())))? {
            Some(id) => Ok(self.dispatch(Some(id))?.into()),
            None => Ok(VARIANT::default()),
        }
    }
    fn accFocus(&self) -> Result<VARIANT> {
        self.accSelection()
    }
    fn accSelect(&self, flags: i32, v: &VARIANT) -> Result<()> {
        if !(1..=3).contains(&flags) {
            return Err(E_INVALIDARG.into());
        }
        let (h, token) = self.element(v, |list, row| (list.hwnd, row.map(|r| r.token)))?;
        if unsafe { PostMessageW(h as HWND, SELECT, token.ok_or(E_INVALIDARG)?, 0) } == 0 {
            return Err(unavailable());
        }
        Ok(())
    }
    fn accLocation(
        &self,
        x: *mut i32,
        y: *mut i32,
        w: *mut i32,
        h: *mut i32,
        v: &VARIANT,
    ) -> Result<()> {
        if [x, y, w, h].iter().any(|p| p.is_null()) {
            return Err(E_INVALIDARG.into());
        }
        let (hwnd, rect) = self.element(v, |list, row| (list.hwnd, row.map(|r| r.rect)))?;
        let win = super::screen_rect(hwnd as HWND);
        let area = rect.unwrap_or(RECT {
            left: 0,
            top: 0,
            right: win.right - win.left,
            bottom: win.bottom - win.top,
        });
        unsafe {
            *x = win.left + area.left;
            *y = win.top + area.top;
            *w = area.right - area.left;
            *h = area.bottom - area.top;
        }
        Ok(())
    }
    fn accNavigate(&self, dir: i32, v: &VARIANT) -> Result<VARIANT> {
        let id = self.element(v, |list, row| {
            let n = row.and_then(|r| list.rows.iter().position(|v| v.id == r.id));
            let target = match (dir as u32, n) {
                (NAVDIR_FIRSTCHILD, None) => list.rows.first(),
                (NAVDIR_LASTCHILD, None) => list.rows.last(),
                (NAVDIR_NEXT | NAVDIR_DOWN, Some(i)) => list.rows.get(i + 1),
                (NAVDIR_PREVIOUS | NAVDIR_UP, Some(i)) => {
                    i.checked_sub(1).and_then(|j| list.rows.get(j))
                }
                _ => None,
            };
            target.map(|r| r.id)
        })?;
        id.map(|id| self.dispatch(Some(id)).map(VARIANT::from))
            .transpose()
            .map(Option::unwrap_or_default)
    }
    fn accHitTest(&self, x: i32, y: i32) -> Result<VARIANT> {
        let hwnd = self.read(|list, _| Ok(list.hwnd))?;
        let win = super::screen_rect(hwnd as HWND);
        let (x, y) = (x.saturating_sub(win.left), y.saturating_sub(win.top));
        self.read(|list, own| {
            let inside = |r: &Row| {
                (r.rect.left..r.rect.right).contains(&x) && (r.rect.top..r.rect.bottom).contains(&y)
            };
            if let Some(r) = own {
                return Ok(if inside(r) {
                    0i32.into()
                } else {
                    VARIANT::default()
                });
            }
            Ok(list
                .rows
                .iter()
                .position(inside)
                .map(|i| VARIANT::from(i as i32 + 1))
                .unwrap_or_default())
        })
    }
    fn get_accValue(&self, _: &VARIANT) -> Result<BSTR> {
        Err(E_NOTIMPL.into())
    }
    fn get_accDescription(&self, _: &VARIANT) -> Result<BSTR> {
        Err(E_NOTIMPL.into())
    }
    fn get_accHelp(&self, _: &VARIANT) -> Result<BSTR> {
        Err(E_NOTIMPL.into())
    }
    fn get_accHelpTopic(&self, _: *mut BSTR, _: &VARIANT) -> Result<i32> {
        Err(E_NOTIMPL.into())
    }
    fn get_accDefaultAction(&self, _: &VARIANT) -> Result<BSTR> {
        Err(E_NOTIMPL.into())
    }
    fn accDoDefaultAction(&self, _: &VARIANT) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn put_accName(&self, _: &VARIANT, _: &BSTR) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn put_accValue(&self, _: &VARIANT, _: &BSTR) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn msaa_selection_redaction_and_revocation() -> Result<()> {
        let entry = Entry {
            id: Uuid::new_v4(),
            title: "Private αβ".into(),
            kind: "Text".into(),
            ..Default::default()
        };
        let row = Row {
            id: entry.id,
            index: 0,
            name: row_name(&entry, false, 0),
            key: "Ctrl+1".into(),
            rect: RECT {
                bottom: 36,
                ..Default::default()
            },
            token: 1,
        };
        let tree = Arc::new(Mutex::new(Some(List {
            rows: vec![row],
            selected: Some(entry.id),
            ..Default::default()
        })));
        ACTIVE.replace(Some(tree.clone()));
        let root: IAccessible = Provider {
            tree: tree.clone(),
            row: None,
        }
        .into();
        let child = VARIANT::from(1i32);
        let own = VARIANT::from(0i32);
        // Exercise the generated COM vtables directly, without opening a
        // window, starting Narrator, or accessing the real clipboard.
        unsafe {
            assert_eq!(root.accChildCount()?, 1);
            let object: IAccessible = root.get_accChild(&child)?.cast()?;
            assert_eq!(object.get_accName(&own)?.to_string(), entry.title);
            assert_eq!(root.get_accKeyboardShortcut(&child)?.to_string(), "Ctrl+1");
            let selected: IAccessible = IDispatch::try_from(&root.accSelection()?)?.cast()?;
            assert_ne!(
                i32::try_from(&selected.get_accState(&own)?)? as u32 & STATE_SYSTEM_SELECTED,
                0
            );
            tree.lock().unwrap().as_mut().unwrap().rows[0].name = row_name(&entry, true, 0);
            assert!(!selected.get_accName(&own)?.to_string().contains("Private"));
            assert!(!root.get_accName(&child)?.to_string().contains("Private"));
            clear();
            assert!(object.get_accName(&own).is_err());
            assert!(root.accChildCount().is_err());
        }
        Ok(())
    }
}
