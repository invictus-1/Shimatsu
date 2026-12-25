// SPDX-License-Identifier: GPL-3.0-only
// Copyright (c) 2026 invictus-1. Taken from Saihai.

//! Screen readers. Windows asks a window to describe itself (UI Automation); this answers from a
//! picture of the window in words, made only when someone asks. Until then nothing here runs, and
//! Windows' library for it is not even loaded.
//!
//! Questions arrive on threads of Windows' own, so they read a shared copy. Whatever they want done
//! goes to the window as a message, and is a click there: at a place where that thing can be pressed, with the same
//! questions and refusals. Nothing here knows how to remove anything.
#![allow(non_upper_case_globals)] // Windows' own names, in patterns
use crate::gfx::R;
use std::{
    collections::HashMap,
    ffi::c_void,
    hash::{Hash, Hasher},
    ptr::null_mut,
    sync::{atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst}, Arc, Mutex, OnceLock},
};
use windows_core::IUnknownImpl;
use windows::{
    core::{implement, Error, IUnknown, Interface, Result, BOOL, BSTR, HRESULT, PCWSTR},
    Win32::{
        Foundation::E_FAIL,
        System::{Com::SAFEARRAY, Ole::{SafeArrayCreateVector, SafeArrayPutElement}, Variant::{VARIANT, VT_I4, VT_UNKNOWN}},
        UI::Accessibility::*,
    },
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    Graphics::Gdi::{ClientToScreen, ScreenToClient},
    System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
    UI::Input::KeyboardAndMouse::IsWindowEnabled,
    UI::WindowsAndMessaging::{GetForegroundWindow, PostMessageW, SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_APP},
};

/// What to do is in wparam, and to what in lparam.
pub const WM_ACCESS: u32 = WM_APP + 165;
/// Describe yourself.
pub const LOOK: usize = 0;
/// A click.
pub const PRESS: usize = 1;
/// The same for a tick: a row takes it for the box in it.
pub const TICK: usize = 2;
/// Put the keyboard there.
pub const FOCUS: usize = 3;
/// Scroll it into sight.
pub const SHOW: usize = 4;
/// Take the text from `text()`.
pub const WRITE: usize = 5;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role { Window, Dialog, Button, Switch, Edit, List, Row, Menu, Item, Tabs, Tab, /** One of several, of which one is chosen. */ Choice, Text, /** How big, 1 to 3. */ Heading(u8), Panel }

#[derive(Clone, Debug)]
pub struct Node {
    pub id: u64,
    pub role: Role,
    pub name: String,
    pub help: String,
    pub value: Option<String>,
    /// In the window. Nothing means: scrolled out of sight.
    pub r: R,
    pub on: Option<bool>,
    /// Some of what is in it is ticked.
    pub half: bool,
    pub chosen: Option<bool>,
    pub open: Option<bool>,
    pub dead: bool,
    pub press: bool,
    /// Which one of how many, and how deep.
    pub place: (i32, i32, i32),
    /// One of the things in it is chosen.
    pub picks: bool,
    pub up: usize,
    pub kids: Vec<usize>,
}
impl Node {
    pub fn new(id: u64, role: Role, name: impl Into<String>, r: R) -> Node {
        Node { id, role, name: name.into(), help: String::new(), value: None, r, on: None, half: false, chosen: None, open: None, dead: false, press: false, place: (0, 0, 0), picks: false, up: 0, kids: vec![] }
    }
}
pub fn id(of: impl Hash) -> u64 { let mut h = std::collections::hash_map::DefaultHasher::new(); of.hash(&mut h); h.finish().max(2) }

/// The window in words. The first node is the window itself.
#[derive(Debug)]
pub struct Tree { pub nodes: Vec<Node>, pub focus: usize, /** Said aloud when what it's about changes: its first part. The words alone may count seconds. */ pub news: (u64, String), by: HashMap<u64, usize> }
impl Tree {
    pub fn new(name: &str, r: R) -> Tree { Tree { nodes: vec![Node::new(1, Role::Window, name, r)], focus: 0, news: (0, String::new()), by: HashMap::from([(1, 0)]) } }
    pub fn add(&mut self, up: usize, mut n: Node) -> usize {
        let i = self.nodes.len();
        // Two alike, such as lines of text: each still needs a number of its own.
        while self.by.contains_key(&n.id) { n.id = id((n.id, 7)); }
        self.by.insert(n.id, i);
        n.up = up;
        self.nodes.push(n);
        if self.nodes[i].chosen.is_some() { self.nodes[up].picks = true; }
        self.nodes[up].kids.push(i);
        i
    }
}

static TREE: Mutex<Option<Arc<Tree>>> = Mutex::new(None);
static TEXT: Mutex<String> = Mutex::new(String::new());
static STALE: AtomicBool = AtomicBool::new(true);
static WINDOW: AtomicIsize = AtomicIsize::new(0);

fn window() -> HWND { WINDOW.load(SeqCst) as HWND }
/// Has a screen reader, or anything else that asks, looked at this window?
pub fn on() -> bool { WINDOW.load(SeqCst) != 0 }
/// A window that waits for a box of Windows' own takes no clicks, so it takes none from here either.
pub fn takes_clicks(h: HWND) -> bool { unsafe { IsWindowEnabled(h) != 0 } }
pub fn text() -> String { std::mem::take(&mut *TEXT.lock().unwrap_or_else(|e| e.into_inner())) }
fn put(t: Tree) -> (Option<Arc<Tree>>, Arc<Tree>) { let t = Arc::new(t); (TREE.lock().unwrap_or_else(|e| e.into_inner()).replace(t.clone()), t) }
fn send(what: usize, id: u64) -> bool { let mut out = 0; unsafe { SendMessageTimeoutW(window(), WM_ACCESS, what, id as LPARAM, SMTO_ABORTIFHUNG, 500, &mut out) != 0 } }
/// The newest description. The window makes a new one only if it has been drawn since the last.
fn tree() -> Arc<Tree> {
    let none = TREE.lock().unwrap_or_else(|e| e.into_inner()).is_none();
    if (STALE.swap(false, SeqCst) || none) && !send(LOOK, 0) { STALE.store(true, SeqCst); }
    TREE.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| Arc::new(Tree::new("", R::default())))
}

// ---- the window's side ----

/// Windows' library, by hand: linking it would load it every time Shimatsu opens.
struct Lib {
    give: unsafe extern "system" fn(HWND, WPARAM, LPARAM, *mut c_void) -> LRESULT,
    host: unsafe extern "system" fn(HWND, *mut *mut c_void) -> i32,
    listening: unsafe extern "system" fn() -> i32,
    event: unsafe extern "system" fn(*mut c_void, i32) -> i32,
    changed: unsafe extern "system" fn(*mut c_void, i32, *const VARIANT, *const VARIANT) -> i32,
    layout: unsafe extern "system" fn(*mut c_void, i32, *mut i32, i32) -> i32,
    notify: unsafe extern "system" fn(*mut c_void, i32, i32, *const c_void, *const c_void) -> i32,
}
static LIB: OnceLock<Option<Lib>> = OnceLock::new();
fn lib() -> Option<&'static Lib> {
    LIB.get_or_init(|| unsafe {
        let m = LoadLibraryExW(windows_sys::w!("UIAutomationCore.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if m.is_null() { return None; }
        macro_rules! get { ($n:literal) => { std::mem::transmute(GetProcAddress(m, $n.as_ptr() as *const u8)?) } }
        Some(Lib { give: get!(c"UiaReturnRawElementProvider"), host: get!(c"UiaHostProviderFromHwnd"), listening: get!(c"UiaClientsAreListening"), event: get!(c"UiaRaiseAutomationEvent"), changed: get!(c"UiaRaiseAutomationPropertyChangedEvent"), layout: get!(c"UiaRaiseStructureChangedEvent"), notify: get!(c"UiaRaiseNotificationEvent") })
    }).as_ref()
}

/// Answers WM_GETOBJECT, if it is for this.
pub unsafe fn ask(h: HWND, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if lp as i32 != UiaRootObjectId { return None; }
    let l = lib()?;
    WINDOW.store(h as isize, SeqCst);
    let e: IRawElementProviderSimple = El(1).into();
    Some((l.give)(h, wp, lp, e.as_raw()))
}
/// The window is going away.
pub unsafe fn close(h: HWND) { if WINDOW.swap(0, SeqCst) != 0 { if let Some(l) = lib() { (l.give)(h, 0, 0, null_mut()); } } }
/// A new description, because a thread asked for one.
pub fn looked(t: Option<Tree>) { match t { Some(t) => { put(t); } None => STALE.store(true, SeqCst) } }
/// After each drawing. If a screen reader is listening, tells it what is different.
/// `t` is only called then, and must not hold on to anything the window needs to answer questions.
pub unsafe fn drawn(t: impl FnOnce() -> Option<Tree>) {
    if WINDOW.load(SeqCst) == 0 { return; }
    STALE.store(true, SeqCst);
    let Some(l) = lib() else { return };
    if (l.listening)() == 0 { return; }
    let Some(t) = t() else { return };
    let (old, new) = put(t);
    STALE.store(false, SeqCst);
    let raise = |id: u64, f: &dyn Fn(*mut c_void)| { let e: IRawElementProviderSimple = El(id).into(); f(e.as_raw()); };
    let Some(old) = old else { return };
    let (a, b) = (&old.nodes[old.focus], &new.nodes[new.focus]);
    // The page, or what lies over it, is another.
    let shape = |t: &Tree| t.nodes[0].kids.iter().map(|k| t.nodes[*k].id).collect::<Vec<_>>();
    if shape(&old) != shape(&new) { raise(1, &|e| { (l.layout)(e, StructureChangeType_ChildrenInvalidated.0, null_mut(), 0); }); }
    if a.id != b.id {
        if GetForegroundWindow() == window() { raise(b.id, &|e| { (l.event)(e, UIA_AutomationFocusChangedEventId.0); }); }
        if b.chosen == Some(true) { raise(b.id, &|e| { (l.event)(e, UIA_SelectionItem_ElementSelectedEventId.0); }); }
    } else {
        let state = |on: Option<bool>| VARIANT::from(on.map_or(0, |o| o as i32));
        let tick = |n: &Node| VARIANT::from(ticked(n).0);
        if (a.on, a.half) != (b.on, b.half) { raise(b.id, &|e| { (l.changed)(e, UIA_ToggleToggleStatePropertyId.0, &tick(a), &tick(b)); }); }
        if a.chosen != b.chosen && b.chosen == Some(true) { raise(b.id, &|e| { (l.event)(e, UIA_SelectionItem_ElementSelectedEventId.0); }); }
        if a.open != b.open { raise(b.id, &|e| { (l.changed)(e, UIA_ExpandCollapseExpandCollapseStatePropertyId.0, &state(a.open), &state(b.open)); }); }
    }
    if old.news.0 != new.news.0 && !new.news.1.is_empty() {
        let (say, what) = (BSTR::from(new.news.1.as_str()), BSTR::from("shimatsu"));
        raise(1, &|e| { (l.notify)(e, NotificationKind_Other.0, NotificationProcessing_MostRecent.0, *(&say as *const BSTR as *const *const c_void), *(&what as *const BSTR as *const *const c_void)); });
    }
}
/// The window came to the front or left it: say where the keyboard is.
pub unsafe fn front() {
    if WINDOW.load(SeqCst) == 0 { return; }
    let Some(l) = lib() else { return };
    if (l.listening)() == 0 { return; }
    let t = tree();
    let e: IRawElementProviderSimple = El(t.nodes[t.focus].id).into();
    (l.event)(e.as_raw(), UIA_AutomationFocusChangedEventId.0);
}

// ---- the answers ----

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot, IInvokeProvider, IToggleProvider, IValueProvider, ISelectionProvider, ISelectionItemProvider, IExpandCollapseProvider, IScrollItemProvider)]
struct El(u64);

fn ticked(n: &Node) -> ToggleState { if n.half { ToggleState_Indeterminate } else if n.on == Some(true) { ToggleState_On } else { ToggleState_Off } }
fn gone() -> Error { Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32)) }
fn none<T>() -> Result<T> { Err(Error::empty()) }
fn array(n: &[i32]) -> Result<*mut SAFEARRAY> {
    unsafe {
        let a = SafeArrayCreateVector(VT_I4, 0, n.len() as u32);
        if a.is_null() { return Err(E_FAIL.into()); }
        for (i, v) in n.iter().enumerate() { SafeArrayPutElement(a, &(i as i32), v as *const i32 as *const c_void)?; }
        Ok(a)
    }
}
impl El {
    fn find(&self) -> Result<(Arc<Tree>, usize)> { let t = tree(); let i = *t.by.get(&self.0).ok_or_else(gone)?; Ok((t, i)) }
    fn with<T>(&self, f: impl FnOnce(&Node) -> T) -> Result<T> { let (t, i) = self.find()?; Ok(f(&t.nodes[i])) }
    fn tell(&self, what: usize) -> Result<()> {
        if self.with(|n| n.dead)? { return Err(Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTENABLED as i32))); }
        send(what, self.0);
        Ok(())
    }
}
impl IRawElementProviderSimple_Impl for El_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> { Ok(ProviderOptions_ServerSideProvider) }
    fn GetPatternProvider(&self, p: UIA_PATTERN_ID) -> Result<IUnknown> {
        let has = self.with(|n| match p {
            UIA_InvokePatternId => n.press && n.on.is_none() && n.chosen.is_none(),
            UIA_TogglePatternId => n.on.is_some(),
            UIA_ValuePatternId => n.value.is_some(),
            UIA_SelectionPatternId => n.picks,
            UIA_SelectionItemPatternId => n.chosen.is_some(),
            UIA_ExpandCollapsePatternId => n.open.is_some(),
            UIA_ScrollItemPatternId => n.role == Role::Row,
            _ => false,
        })?;
        if has { Ok(self.to_interface()) } else { none() }
    }
    fn GetPropertyValue(&self, p: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let (t, i) = self.find()?;
        let n = &t.nodes[i];
        Ok(match p {
            UIA_ControlTypePropertyId => match n.role {
                Role::Window | Role::Panel => if i == 0 { UIA_WindowControlTypeId } else { UIA_GroupControlTypeId }, Role::Dialog => UIA_WindowControlTypeId, Role::Button => UIA_ButtonControlTypeId, Role::Switch => UIA_CheckBoxControlTypeId, Role::Choice => UIA_RadioButtonControlTypeId, Role::Edit => UIA_EditControlTypeId,
                Role::List => UIA_ListControlTypeId, Role::Row => UIA_ListItemControlTypeId, Role::Menu => UIA_MenuControlTypeId, Role::Item => UIA_MenuItemControlTypeId, Role::Tabs => UIA_TabControlTypeId, Role::Tab => UIA_TabItemControlTypeId,
                Role::Text | Role::Heading(_) => UIA_TextControlTypeId,
            }.0.into(),
            UIA_NamePropertyId => n.name.as_str().into(),
            UIA_HelpTextPropertyId if !n.help.is_empty() => n.help.as_str().into(),
            UIA_AutomationIdPropertyId => format!("{:x}", n.id).as_str().into(),
            UIA_IsEnabledPropertyId => (!n.dead).into(),
            UIA_IsKeyboardFocusablePropertyId => (n.press || n.chosen.is_some() || n.on.is_some() || n.value.is_some() || i == t.focus).into(),
            UIA_HasKeyboardFocusPropertyId => (i == t.focus && unsafe { GetForegroundWindow() } == window()).into(),
            UIA_IsOffscreenPropertyId => (n.r.w <= 0 || n.r.h <= 0).into(),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => true.into(),
            // Without it a screen reader takes it for another program's, and says each typed letter twice.
            UIA_ProcessIdPropertyId => (std::process::id() as i32).into(),
            UIA_IsDialogPropertyId => (n.role == Role::Dialog).into(),
            UIA_HeadingLevelPropertyId => match n.role { Role::Heading(l) => (HeadingLevel1.0 + l as i32 - 1).into(), _ => HeadingLevel_None.0.into() },
            UIA_PositionInSetPropertyId if n.place.0 > 0 => n.place.0.into(),
            UIA_SizeOfSetPropertyId if n.place.1 > 0 => n.place.1.into(),
            UIA_LevelPropertyId if n.place.2 > 0 => n.place.2.into(),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        let (1, Some(l)) = (self.0, lib()) else { return none() };
        unsafe {
            let mut p = null_mut();
            let e = (l.host)(window(), &mut p);
            if e < 0 || p.is_null() { return Err(E_FAIL.into()); }
            Ok(IRawElementProviderSimple::from_raw(p))
        }
    }
}
impl IRawElementProviderFragment_Impl for El_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let (t, i) = self.find()?;
        let (n, up) = (&t.nodes[i], &t.nodes[t.nodes[i].up]);
        let beside = |by: isize| { if i == 0 { return None; } let at = up.kids.iter().position(|k| *k == i)?; up.kids.get(at.checked_add_signed(by)?).copied() };
        let to = match d {
            NavigateDirection_Parent if i > 0 => Some(n.up),
            NavigateDirection_FirstChild => n.kids.first().copied(),
            NavigateDirection_LastChild => n.kids.last().copied(),
            NavigateDirection_NextSibling => beside(1),
            NavigateDirection_PreviousSibling => beside(-1),
            _ => None,
        };
        to.map_or_else(none, |k| Ok(El(t.nodes[k].id).into()))
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> { if self.0 == 1 { return none(); } array(&[UiaAppendRuntimeId as i32, (self.0 >> 32) as i32, self.0 as i32]) }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let r = self.with(|n| n.r)?;
        if r.w <= 0 || r.h <= 0 || self.0 == 1 { return Ok(UiaRect::default()); }
        let mut p = POINT { x: r.x, y: r.y };
        unsafe { ClientToScreen(window(), &mut p); }
        Ok(UiaRect { left: p.x as f64, top: p.y as f64, width: r.w as f64, height: r.h as f64 })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> { none() }
    fn SetFocus(&self) -> Result<()> { self.tell(FOCUS) }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> { Ok(El(1).into()) }
}
impl IRawElementProviderFragmentRoot_Impl for El_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let t = tree();
        let mut p = POINT { x: x as i32, y: y as i32 };
        unsafe { ScreenToClient(window(), &mut p); }
        // Children come after their parents, so the last is the innermost. 
        let at = t.nodes.iter().rposition(|n| n.r.has(p.x, p.y) && !matches!(n.role, Role::Text | Role::Heading(_))).unwrap_or(0);
        Ok(El(t.nodes[at].id).into())
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> { let t = tree(); if t.focus == 0 { none() } else { Ok(El(t.nodes[t.focus].id).into()) } }
}
impl IInvokeProvider_Impl for El_Impl {
    // Posted, not sent: what it starts may take a while, such as Windows asking for an administrator.
    fn Invoke(&self) -> Result<()> { if self.with(|n| n.dead)? { return Err(Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTENABLED as i32))); } unsafe { PostMessageW(window(), WM_ACCESS, PRESS, self.0 as LPARAM); } Ok(()) }
}
impl IToggleProvider_Impl for El_Impl {
    fn Toggle(&self) -> Result<()> { self.tell(TICK) }
    fn ToggleState(&self) -> Result<ToggleState> { self.with(ticked) }
}
impl IValueProvider_Impl for El_Impl {
    fn SetValue(&self, v: &PCWSTR) -> Result<()> {
        if self.with(|n| n.role != Role::Edit)? { return Err(Error::from_hresult(HRESULT(UIA_E_INVALIDOPERATION as i32))); }
        *TEXT.lock().unwrap_or_else(|e| e.into_inner()) = if v.is_null() { String::new() } else { String::from_utf16_lossy(unsafe { v.as_wide() }) };
        self.tell(WRITE)
    }
    fn Value(&self) -> Result<BSTR> { self.with(|n| BSTR::from(n.value.as_deref().unwrap_or(""))) }
    fn IsReadOnly(&self) -> Result<BOOL> { self.with(|n| (n.role != Role::Edit).into()) }
}
impl ISelectionProvider_Impl for El_Impl {
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
        let (t, i) = self.find()?;
        let on: Vec<u64> = t.nodes[i].kids.iter().map(|k| &t.nodes[*k]).filter(|n| n.chosen == Some(true)).map(|n| n.id).collect();
        unsafe {
            let a = SafeArrayCreateVector(VT_UNKNOWN, 0, on.len() as u32);
            if a.is_null() { return Err(E_FAIL.into()); }
            for (i, id) in on.into_iter().enumerate() { let e: IRawElementProviderSimple = El(id).into(); SafeArrayPutElement(a, &(i as i32), e.as_raw())?; }
            Ok(a)
        }
    }
    fn CanSelectMultiple(&self) -> Result<BOOL> { Ok(false.into()) }
    fn IsSelectionRequired(&self) -> Result<BOOL> { Ok(false.into()) }
}
impl ISelectionItemProvider_Impl for El_Impl {
    fn Select(&self) -> Result<()> { self.tell(PRESS) }
    fn AddToSelection(&self) -> Result<()> { self.tell(PRESS) }
    fn RemoveFromSelection(&self) -> Result<()> { Err(Error::from_hresult(HRESULT(UIA_E_INVALIDOPERATION as i32))) }
    fn IsSelected(&self) -> Result<BOOL> { self.with(|n| (n.chosen == Some(true)).into()) }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> { let (t, i) = self.find()?; Ok(El(t.nodes[t.nodes[i].up].id).into()) }
}
impl IExpandCollapseProvider_Impl for El_Impl {
    fn Expand(&self) -> Result<()> { if self.with(|n| n.open)? == Some(false) { self.tell(PRESS)?; } Ok(()) }
    fn Collapse(&self) -> Result<()> { if self.with(|n| n.open)? == Some(true) { self.tell(PRESS)?; } Ok(()) }
    fn ExpandCollapseState(&self) -> Result<ExpandCollapseState> { self.with(|n| if n.open == Some(true) { ExpandCollapseState_Expanded } else { ExpandCollapseState_Collapsed }) }
}
impl IScrollItemProvider_Impl for El_Impl { fn ScrollIntoView(&self) -> Result<()> { self.tell(SHOW) } }

/// Everything says which program it belongs to: else a screen reader says each typed letter twice.
#[cfg(test)]
#[test]
fn it_says_whose_window_it_is() {
    let e: IRawElementProviderSimple = El(1).into();
    assert_eq!(i32::try_from(&unsafe { e.GetPropertyValue(UIA_ProcessIdPropertyId) }.unwrap()).unwrap(), std::process::id() as i32);
}
