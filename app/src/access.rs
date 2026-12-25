// SPDX-License-Identifier: GPL-3.0-only
//! UI Automation sees only a snapshot of the controls actually drawn. No UI pointer
//! or removal command crosses into COM. Keyboard and mouse use the existing actions.
use crate::{demo::KINDS, gfx::R, theme::THEMES, ui::{Act, App, FILTERS, PAGES}, words::{fill, key, tr}, words_said::{said, title}};
use std::{ptr::null_mut, sync::{Arc, Mutex}};
use windows::{core::{implement, Error, Result, HRESULT, IUnknown}, Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::{Com::SAFEARRAY, Ole::{SafeArrayCreateVector, SafeArrayDestroy, SafeArrayPutElement}, Variant::{VARIANT, VT_I4}},
    UI::Accessibility::*,
}};
use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::ClientToScreen};

#[derive(Clone, PartialEq)]
struct Row { action: Act, name: String, area: R }
struct View { hwnd: usize, rows: Vec<Row>, focus: Option<usize> }
static CURRENT: Mutex<Option<Arc<View>>> = Mutex::new(None);

fn name(a: &App, act: Act) -> String {
    let label = || a.labels.iter().rev().find(|v| v.0 == act).map(|v| v.1.clone()).unwrap_or_default();
    let tick = |b| if b { key("Select {name}, checked") } else { key("Select {name}, unchecked") };
    // One of several, and whether it's the one chosen.
    let one = |s: &str, on: bool| if on { fill("{name}, selected", &[("name", &s)]) } else { s.to_string() };
    match act {
        Act::Min => tr("Minimize").into(),
        Act::Max => if a.maximized { tr("Restore||the window's size") } else { tr("Maximize") }.into(),
        Act::Close => tr("Close||the window").into(),
        Act::Find => fill("Find, {text}", &[("text", &a.find)]),
        Act::Page(p) => { let s = PAGES.iter().find(|x| x.0 == p).map_or("", |x| tr(x.1)); if p == a.page { fill("{name}, current page", &[("name", &s)]) } else { s.into() } },
        Act::Filter(i) => one(tr(FILTERS[i]), a.filter == i),
        Act::Theme(i) => one(&fill("{name} theme", &[("name", &tr(THEMES[i].name))]), a.theme == i),
        Act::Pick(i) => format!("{}, {}", a.progs[i].name, a.progs[i].maker),
        Act::Tick(i) => fill(tick(a.progs[i].ticked), &[("name", &a.progs[i].name)]),
        Act::Item(g,i) => format!("{}, {}", a.groups[g].items[i].name, said(&a.groups[g].items[i].says)),
        Act::ItemTick(g,i) => fill(tick(a.groups[g].items[i].ticked), &[("name", &a.groups[g].items[i].name)]),
        Act::Group(g) => fill(if a.groups[g].open { key("{name}, expanded") } else { key("{name}, collapsed") }, &[("name", &tr(KINDS[a.groups[g].kind]))]),
        Act::GroupTick(g) => fill("Select group {name}", &[("name", &tr(KINDS[a.groups[g].kind]))]),
        Act::Start(i) => fill(if a.starts[i].on { key("{name}, on||a switch") } else { key("{name}, off||a switch") }, &[("name", &a.starts[i].name)]),
        Act::HRow(i) => format!("{}, {}", title(&a.history[i].name), said(&a.history[i].what)),
        Act::Undo(i) => format!("{} {}", label(), title(&a.history[i].name)),
        Act::WRow(i) => format!("{}, {}", a.witems[i].name, said(&a.witems[i].says)),
        Act::ShowRecord(i) => crate::words_said::title(&a.records[i].setup_name()),
        Act::Menu(i) => a.menu.as_ref().and_then(|m| m.items.get(i)).map(|v| v.0.clone()).unwrap_or_default(),
        Act::Side(true) => tr("Show details").into(),
        Act::Side(false) => tr("Back to the list").into(),
        _ => label(),
    }
}

fn rows(a: &App) -> Vec<Row> {
    a.stops().map(|(area, action)| Row { action, area, name: name(a, action) }).collect()
}

pub fn paint(h: *mut std::ffi::c_void, app: &App, focus: Option<Act>) {
    if !unsafe { UiaClientsAreListening() }.as_bool() && CURRENT.lock().unwrap().is_none() { return; }
    let list = rows(app);
    let selected = app.menu.as_ref().and_then(|m| m.sel.map(Act::Menu)).or(focus);
    let index = list.iter().position(|r| Some(r.action) == selected);
    let view = Arc::new(View { hwnd: h as usize, rows: list, focus: index });
    let previous = CURRENT.lock().unwrap().replace(view.clone());
    if let Some(i) = index {
        if previous.is_none_or(|p| p.focus != index || p.rows.get(i).map(|r| &r.name) != Some(&view.rows[i].name)) {
            let provider: IRawElementProviderSimple = Child(Node(view, Some(i))).into();
            unsafe { let _ = UiaRaiseAutomationEvent(&provider, UIA_AutomationFocusChangedEventId); }
        }
    }
}
pub fn object(h: *mut std::ffi::c_void, wp: usize, lp: isize) -> isize {
    let view = CURRENT.lock().unwrap().get_or_insert_with(|| Arc::new(View { hwnd: h as usize, rows: vec![], focus: None })).clone();
    let root: IRawElementProviderSimple = Root(Node(view, None)).into();
    unsafe { UiaReturnRawElementProvider(HWND(h), WPARAM(wp), LPARAM(lp), &root).0 }
}
pub fn close() { *CURRENT.lock().unwrap() = None; *REQUEST.lock().unwrap() = None; }

struct Node(Arc<View>, Option<usize>);
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot)]
struct Root(Node);
#[implement(IRawElementProviderSimple, IRawElementProviderFragment)]
struct Child(Node);

fn unavailable() -> Error { Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32)) }
impl Node {
    fn view(&self) -> Result<Arc<View>> {
        let v = CURRENT.lock().unwrap().clone().ok_or_else(unavailable)?;
        if self.0.hwnd != v.hwnd || self.1.is_some_and(|i| self.0.rows.get(i) != v.rows.get(i)) { return Err(unavailable()); }
        Ok(v)
    }
    fn fragment(v: Arc<View>, index: Option<usize>) -> Result<IRawElementProviderFragment> {
        match index {
            None => Ok(Root(Node(v, None)).into()),
            Some(i) if i < v.rows.len() => Ok(Child(Node(v, Some(i))).into()),
            _ => Err(Error::empty()),
        }
    }
    fn bounds(&self) -> Result<UiaRect> {
        let v = self.view()?;
        let mut p = POINT::default();
        if unsafe { ClientToScreen(v.hwnd as _, &mut p) } == 0 { return Err(unavailable()); }
        let area = if let Some(i) = self.1 { v.rows[i].area } else {
            let mut r = windows_sys::Win32::Foundation::RECT::default();
            if unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(v.hwnd as _, &mut r) } == 0 { return Err(unavailable()); }
            R::new(0, 0, r.right, r.bottom)
        };
        Ok(UiaRect { left: (p.x + area.x) as f64, top: (p.y + area.y) as f64, width: area.w as f64, height: area.h as f64 })
    }
}

impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let v = self.0.view()?;
        let b = self.0.bounds()?;
        let i = v.rows.iter().rposition(|r| r.area.has((x-b.left) as i32, (y-b.top) as i32));
        Node::fragment(v, i)
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let v = self.0.view()?;
        Node::fragment(v.clone(), v.focus)
    }
}

macro_rules! provider {
    ($ty:ty) => {
        impl IRawElementProviderSimple_Impl for $ty {
            fn ProviderOptions(&self) -> Result<ProviderOptions> { Ok(ProviderOptions_ServerSideProvider) }
            fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> { Err(Error::empty()) }
            fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
                if self.0.1.is_some() { return Err(Error::empty()); }
                unsafe { UiaHostProviderFromHwnd(HWND(self.0.view()?.hwnd as _)) }
            }
            fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
                let v = self.0.view()?;
                let child = self.0.1;
                let row = child.map(|i| &v.rows[i]);
                Ok(if id == UIA_NamePropertyId { VARIANT::from(row.map_or("Shimatsu", |r| r.name.as_str())) }
                    else if id == UIA_ControlTypePropertyId { VARIANT::from(if row.is_none() { UIA_WindowControlTypeId.0 }
                        else if row.is_some_and(|r| r.action == Act::Find) { UIA_EditControlTypeId.0 } else { UIA_ButtonControlTypeId.0 }) }
                    else if id == UIA_IsKeyboardFocusablePropertyId || id == UIA_IsControlElementPropertyId ||
                        id == UIA_IsContentElementPropertyId || id == UIA_IsEnabledPropertyId { VARIANT::from(true) }
                    else if id == UIA_HasKeyboardFocusPropertyId { VARIANT::from(child == v.focus) }
                    else { VARIANT::default() })
            }
        }
        impl IRawElementProviderFragment_Impl for $ty {
            fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
                let v = self.0.view()?;
                let target = match self.0.1 {
                    None if d == NavigateDirection_FirstChild => Some(0),
                    None if d == NavigateDirection_LastChild && !v.rows.is_empty() => Some(v.rows.len()-1),
                    Some(_) if d == NavigateDirection_Parent => None,
                    Some(i) if d == NavigateDirection_PreviousSibling && i > 0 => Some(i-1),
                    Some(i) if d == NavigateDirection_NextSibling => Some(i+1),
                    _ => return Err(Error::empty()),
                };
                Node::fragment(v, target)
            }
            fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
                let Some(i) = self.0.1 else { return Ok(null_mut()); };
                unsafe {
                    let a = SafeArrayCreateVector(VT_I4, 0, 2);
                    if a.is_null() { return Err(unavailable()); }
                    for (n, val) in [UiaAppendRuntimeId as i32, i as i32+1].iter().enumerate() {
                        if let Err(e) = SafeArrayPutElement(a, &(n as i32), std::ptr::from_ref(val).cast()) {
                            let _ = SafeArrayDestroy(a);
                            return Err(e);
                        }
                    }
                    Ok(a)
                }
            }
            fn BoundingRectangle(&self) -> Result<UiaRect> { self.0.bounds() }
            fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> { Ok(null_mut()) }
            fn SetFocus(&self) -> Result<()> {
                let view = self.0.view()?;
                let Some(i) = self.0.1 else { return Ok(()); };
                *REQUEST.lock().unwrap() = Some((view.hwnd, view.rows[i].clone()));
                unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(view.hwnd as _, FOCUS, 0, 0); }
                Ok(())
            }
            fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> { Ok(Root(Node(self.0.view()?, None)).into()) }
        }
    }
}
provider!(Root_Impl);
provider!(Child_Impl);

static REQUEST: Mutex<Option<(usize, Row)>> = Mutex::new(None);
pub const FOCUS: u32 = 0x8000 + 165;
pub fn requested(h: *mut std::ffi::c_void, a: &App) -> Option<Act> {
    let (id, want) = REQUEST.lock().unwrap().take()?;
    (h as usize == id && rows(a).contains(&want)).then_some(want.action)
}

#[test]
fn every_demo_control_has_a_reader_name() {
    let mut a = App::new(1.0);
    a.cv.resize(1320, 812);
    for (p, ..) in crate::ui::PAGES {
        a.act(Act::Page(p));
        a.render();
        for r in rows(&a) { assert!(!r.name.is_empty(), "{p:?} {:?}", r.action); }
    }
}
