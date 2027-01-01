//! Windows thumbnail controls. The window callback only posts events to egui.
use crate::{Bus, Msg};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
        UI::{
            Shell::{
                DefSubclassProc, ITaskbarList3, RemoveWindowSubclass, SetWindowSubclass, THB_ICON,
                THB_TOOLTIP, THBN_CLICKED, THUMBBUTTON, TaskbarList,
            },
            WindowsAndMessaging::{
                CreateIcon, DestroyIcon, GetSystemMetrics, HICON, RegisterWindowMessageW,
                SM_CXICON, SM_CYICON, WM_COMMAND, WM_NCDESTROY,
            },
        },
    },
    core::{Result, w},
};
use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};

const PREV: u32 = 0x5041;
const TOGGLE: u32 = 0x5042;
const STOP: u32 = 0x5043;
const NEXT: u32 = 0x5044;
const SUBCLASS: usize = 0x504f4c53;

struct Events {
    bus: Bus,
    created: u32,
    pending: Cell<bool>,
    destroyed: Cell<bool>,
}

// Keep the subclass independent of the address and lifetime of the app.
// Clone the Rc before dispatch, as COM and the window procedure can re-enter.
thread_local! {
    static EVENTS: RefCell<HashMap<*mut std::ffi::c_void, Rc<Events>>> = RefCell::new(HashMap::new());
}

fn command(wparam: WPARAM) -> Option<Msg> {
    if (wparam.0 >> 16) & 0xffff != THBN_CLICKED as usize {
        return None;
    }
    match (wparam.0 & 0xffff) as u32 {
        PREV => Some(Msg::Prev),
        TOGGLE => Some(Msg::Toggle),
        STOP => Some(Msg::Stop),
        NEXT => Some(Msg::Next),
        _ => None,
    }
}

unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    let target = EVENTS
        .try_with(|events| events.borrow().get(&hwnd.0).cloned())
        .ok()
        .flatten();
    if let Some(target) = target {
        if msg == WM_NCDESTROY {
            target.destroyed.set(true);
            target.bus.2.store(0, std::sync::atomic::Ordering::Release);
            let _ = EVENTS.try_with(|events| events.borrow_mut().remove(&hwnd.0));
            // SAFETY: this callback runs on the owner thread, before the HWND expires.
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(subclass), id);
            }
        } else if msg == target.created {
            target.pending.set(true);
            target.bus.1.request_repaint();
        } else if msg == WM_COMMAND
            && let Some(action) = command(wp)
        {
            target.bus.send(action);
            return LRESULT(0);
        }
    }
    // SAFETY: preserve the original arguments for winit and every other subclass.
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

#[derive(Clone, Copy)]
pub(crate) enum Glyph {
    Previous,
    Play,
    Pause,
    Stop,
    Next,
}

impl Glyph {
    pub(crate) fn covers(self, x: i32, y: i32) -> bool {
        let y = y.abs();
        match self {
            Self::Previous => Self::Next.covers(-x, y),
            Self::Next => {
                y <= 21 && ((16..=21).contains(&x) || (x >= -21 && 3 * y <= 2 * (12 - x)))
            }
            Self::Play => x >= -15 && 5 * y <= 3 * (22 - x),
            Self::Pause => y <= 21 && (6..=17).contains(&x.abs()),
            Self::Stop => x.abs() <= 19 && y <= 19,
        }
    }
}

struct Icon(HICON);
impl Icon {
    fn new(glyph: Glyph) -> Result<Self> {
        // A dark rim keeps the ivory glyph legible on a light taskbar too.
        // CreateIcon takes a word-aligned 1-bit AND mask and 32-bit BGRA XOR bitmap.
        let w = unsafe { GetSystemMetrics(SM_CXICON) }.clamp(16, 256) as usize;
        let h = unsafe { GetSystemMetrics(SM_CYICON) }.clamp(16, 256) as usize;
        let stride = w.div_ceil(16) * 2;
        let mut mask = vec![0xff_u8; stride * h];
        let mut pixels = vec![0_u32; w * h];
        for (i, pixel) in pixels.iter_mut().enumerate() {
            let (col, row) = (i % w, i / w);
            let x = ((2 * col + 1) * 32 / w) as i32 - 32;
            let y = ((2 * row + 1) * 32 / h) as i32 - 32;
            *pixel = if glyph.covers(x, y) {
                0xfff2f7fa
            } else if [-3, 3]
                .iter()
                .any(|dx| [-3, 3].iter().any(|dy| glyph.covers(x + dx, y + dy)))
            {
                0xff16232a
            } else {
                continue;
            };
            mask[row * stride + col / 8] &= !(0x80 >> (col % 8));
        }
        // SAFETY: both buffers have h rows of the declared format and outlive CreateIcon.
        unsafe {
            CreateIcon(
                None,
                w as i32,
                h as i32,
                1,
                32,
                mask.as_ptr(),
                pixels.as_ptr().cast(),
            )
            .map(Self)
        }
    }

    fn button(&self, id: u32, tip: &str) -> THUMBBUTTON {
        let mut button = THUMBBUTTON {
            dwMask: THB_ICON | THB_TOOLTIP,
            iId: id,
            hIcon: self.0,
            ..Default::default()
        };
        for (unit, ch) in button.szTip[..259].iter_mut().zip(tip.encode_utf16()) {
            *unit = ch;
        }
        button
    }
}
impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: each handle was created by this Icon and is destroyed once.
        unsafe {
            let _ = DestroyIcon(self.0);
        }
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: the attachment is !Send and owns one successful CoInitializeEx.
        unsafe {
            CoUninitialize();
        }
    }
}

struct Toolbar {
    list: ITaskbarList3,
    play: Icon,
    pause: Icon,
    playing: bool,
    // Drop the COM interface before balancing CoInitializeEx (including S_FALSE).
    _apartment: Apartment,
}
impl Toolbar {
    fn install(hwnd: HWND, playing: bool) -> Result<Self> {
        // SAFETY: the app creates, calls and drops this object on the HWND's UI thread.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        let apartment = Apartment;
        let list: ITaskbarList3 =
            unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)? };
        unsafe {
            list.HrInit()?;
        }
        let bar = Self {
            list,
            play: Icon::new(Glyph::Play)?,
            pause: Icon::new(Glyph::Pause)?,
            playing,
            _apartment: apartment,
        };
        let previous = Icon::new(Glyph::Previous)?;
        let stop = Icon::new(Glyph::Stop)?;
        let next = Icon::new(Glyph::Next)?;
        let buttons = [
            previous.button(PREV, "Предыдущий трек"),
            bar.toggle(playing),
            stop.button(STOP, "Остановить"),
            next.button(NEXT, "Следующий трек"),
        ];
        // SAFETY: Explorer has sent TaskbarButtonCreated. It copies the icons and
        // strings before returning, so only the two toggle icons need to be retained.
        unsafe {
            bar.list.ThumbBarAddButtons(hwnd, &buttons)?;
        }
        Ok(bar)
    }
    fn toggle(&self, playing: bool) -> THUMBBUTTON {
        if playing {
            self.pause.button(TOGGLE, "Пауза")
        } else {
            self.play.button(TOGGLE, "Воспроизвести")
        }
    }
    fn update(&mut self, hwnd: HWND, playing: bool) -> Result<()> {
        if self.playing != playing {
            // SAFETY: update only the previously installed toggle ID on this HWND.
            unsafe {
                self.list
                    .ThumbBarUpdateButtons(hwnd, &[self.toggle(playing)])?;
            }
            self.playing = playing;
        }
        Ok(())
    }
}

struct Attachment {
    hwnd: HWND,
    target: Rc<Events>,
    bar: Option<Toolbar>,
    retry: Option<Instant>,
    failures: u8,
}
impl Attachment {
    fn new(hwnd: HWND, bus: &Bus) -> Option<Self> {
        // SAFETY: eframe gives us its current live, thread-local Win32 window.
        let created = unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) };
        if created == 0
            || !unsafe { SetWindowSubclass(hwnd, Some(subclass), SUBCLASS, 0) }.as_bool()
        {
            return None;
        }
        let target = Rc::new(Events {
            bus: bus.clone(),
            created,
            pending: Cell::new(false),
            destroyed: Cell::new(false),
        });
        EVENTS.with(|events| events.borrow_mut().insert(hwnd.0, target.clone()));
        Some(Self {
            hwnd,
            target,
            bar: None,
            retry: None,
            failures: 0,
        })
    }
    fn sync(&mut self, playing: bool) {
        if self.target.pending.replace(false) {
            // Explorer (re)created the taskbar button, including after a shell restart.
            self.bar = None;
            self.retry = None;
            self.failures = 0;
        } else if let Some(deadline) = self.retry {
            if let Some(wait) = deadline.checked_duration_since(Instant::now()) {
                self.target.bus.1.request_repaint_after(wait);
                return;
            }
            self.retry = None;
        } else if self.bar.is_none() || self.failures >= 4 {
            return;
        }
        let result = if let Some(bar) = &mut self.bar {
            bar.update(self.hwnd, playing)
        } else {
            Toolbar::install(self.hwnd, playing).map(|bar| self.bar = Some(bar))
        };
        if result.is_ok() {
            self.failures = 0;
        } else {
            self.failures += 1;
            if self.failures < 4 {
                let delay = Duration::from_millis(125 << self.failures);
                self.retry = Some(Instant::now() + delay);
                self.target.bus.1.request_repaint_after(delay);
            }
        }
    }
}
impl Drop for Attachment {
    fn drop(&mut self) {
        if !self.target.destroyed.get() {
            let _ = EVENTS.try_with(|events| events.borrow_mut().remove(&self.hwnd.0));
            // SAFETY: the window is still attached and this is its owner thread.
            unsafe {
                let _ = RemoveWindowSubclass(self.hwnd, Some(subclass), SUBCLASS);
            }
        }
    }
}

#[derive(Default)]
pub struct Taskbar(Option<Attachment>);
impl Taskbar {
    pub fn set_hidden(&self, bus: &Bus, hidden: bool) {
        let Some(window) = self.0.as_ref() else {
            return;
        };
        let hwnd = if hidden && !window.target.destroyed.get() {
            window.hwnd.0 as isize
        } else {
            0
        };
        if bus.2.swap(hwnd, std::sync::atomic::Ordering::AcqRel) != hwnd && hwnd != 0 {
            bus.wake();
        }
    }

    pub fn update(&mut self, frame: &eframe::Frame, bus: &Bus, playing: bool) {
        let Ok(handle) = frame.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(win) = handle.as_raw() else {
            return;
        };
        let hwnd = HWND(win.hwnd.get() as *mut _);
        if self
            .0
            .as_ref()
            .is_none_or(|a| a.hwnd != hwnd || a.target.destroyed.get())
        {
            self.0 = None;
            self.0 = Attachment::new(hwnd, bus);
        }
        if let Some(a) = &mut self.0 {
            a.sync(playing)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_only_our_thumbnail_commands() {
        let click = |id: u32| command(WPARAM(((THBN_CLICKED << 16) | id) as usize));
        assert!(matches!(click(PREV), Some(Msg::Prev)));
        assert!(matches!(click(TOGGLE), Some(Msg::Toggle)));
        assert!(matches!(click(STOP), Some(Msg::Stop)));
        assert!(matches!(click(NEXT), Some(Msg::Next)));
        assert!(click(10).is_none());
        assert!(command(WPARAM(TOGGLE as usize)).is_none());
    }
}
