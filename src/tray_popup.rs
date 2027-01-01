//! A non-activating Win32 toolbar. The tray callback and this window run on the
//! same UI thread, even while the main eframe viewport is hidden.
use super::{Bus, Msg, taskbar::Glyph};
use eframe::egui;
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};
use tray_icon::TrayIconEvent;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

const SHOW_DELAY: Duration = Duration::from_millis(220);
const CROSSING_TIME: Duration = Duration::from_millis(520);
const BUTTON_SIZE: i32 = 36;

thread_local! {
    static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
}

// Native calls such as ShowWindow can synchronously re-enter the window
// procedure. No mutable reference is passed through a window's user data.
fn with_panel(f: impl FnOnce(&mut Panel)) {
    let _ = PANEL.try_with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut()
            && let Some(panel) = slot.as_mut()
        {
            f(panel);
        }
    });
}

#[derive(Default)]
pub struct Popup {
    installed: bool,
}

impl Popup {
    pub fn show(&mut self, _ctx: &egui::Context, bus: &Bus, playing: bool) {
        if !self.installed {
            self.installed = true;
            let panel = Panel::create(bus.clone());
            PANEL.with(|slot| *slot.borrow_mut() = panel);
        }
        with_panel(|p| {
            if p.playing != playing {
                p.playing = playing;
                if p.visible {
                    p.repaint()
                }
            }
        });
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        if self.installed
            && let Some(p) = PANEL.with(|slot| slot.borrow_mut().take())
        {
            // SAFETY: the popup was created on this UI thread.
            unsafe {
                let _ = DestroyWindow(p.window);
            }
        }
    }
}

/// Call directly from TrayIconEvent::set_event_handler. The ordinary click
/// handler and the shell's context menu still receive the original event.
pub fn event(event: &TrayIconEvent) {
    with_panel(|p| match event {
        TrayIconEvent::Enter { rect, position, .. }
        | TrayIconEvent::Move { rect, position, .. } => {
            if matches!(event, TrayIconEvent::Enter { .. }) {
                p.suppressed = false;
            }
            if p.suppressed {
                return;
            }
            let x = rect.position.x as i32;
            let y = rect.position.y as i32;
            p.icon = if rect.size.width > 0 && rect.size.height > 0 {
                RECT {
                    left: x,
                    top: y,
                    right: x + rect.size.width as i32,
                    bottom: y + rect.size.height as i32,
                }
            } else {
                let (x, y) = (position.x as i32, position.y as i32);
                RECT {
                    left: x - 9,
                    top: y - 9,
                    right: x + 9,
                    bottom: y + 9,
                }
            };
            p.last_inside = Instant::now();
            if !p.visible && p.entered.is_none() {
                p.entered = Some(p.last_inside);
                // SAFETY: the owning window receives WM_TIMER on this thread.
                unsafe {
                    SetTimer(Some(p.window), 1, 36, None);
                }
            }
        }
        TrayIconEvent::Click { .. } | TrayIconEvent::DoubleClick { .. } => {
            p.suppressed = true;
            p.hide();
        }
        TrayIconEvent::Leave { .. } => p.suppressed = false,
        _ => {}
    });
}

struct Panel {
    window: HWND,
    bus: Bus,
    icon: RECT,
    bounds: RECT,
    playing: bool,
    visible: bool,
    suppressed: bool,
    entered: Option<Instant>,
    last_inside: Instant,
    over: Option<usize>,
    pressed: Option<usize>,
}

fn inside(r: RECT, p: POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

fn button(r: RECT, p: POINT) -> Option<usize> {
    inside(r, p).then(|| ((p.x - r.left) * 4 / (r.right - r.left)) as usize)
}

fn placement(icon: RECT, area: RECT, dpi: u32) -> RECT {
    let scale = |n: i32| (n * dpi as i32 + 48) / 96;
    let w = scale(BUTTON_SIZE * 4).min(area.right - area.left);
    let h = scale(BUTTON_SIZE).min(area.bottom - area.top);
    let gap = scale(6);
    let x = (icon.left + (icon.right - icon.left) / 2 - w / 2).clamp(area.left, area.right - w);
    let y = if icon.top - h - gap >= area.top {
        icon.top - h - gap
    } else {
        icon.bottom + gap
    };
    let y = y.clamp(area.top, area.bottom - h);
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

impl Panel {
    fn create(bus: Bus) -> Option<Self> {
        // SAFETY: the class name and procedure have static lifetimes.
        // The native window has no owner and does not appear on the taskbar.
        unsafe {
            let instance = GetModuleHandleW(None).ok()?.into();
            let name = w!("PolarisTrayActions");
            let class = WNDCLASSW {
                hInstance: instance,
                lpszClassName: name,
                lpfnWndProc: Some(window_proc),
                hCursor: LoadCursorW(None, IDC_HAND).ok()?,
                ..Default::default()
            };
            RegisterClassW(&class);
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                name,
                w!("Управление Звуком"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )
            .ok()?;
            Some(Self {
                window,
                bus,
                icon: RECT::default(),
                bounds: RECT::default(),
                playing: false,
                visible: false,
                suppressed: false,
                entered: None,
                last_inside: Instant::now(),
                over: None,
                pressed: None,
            })
        }
    }

    fn open(&mut self, pointer: POINT) -> bool {
        // SAFETY: the monitor is looked up for each opening. All rectangles
        // and the tray cursor are expressed in physical screen coordinates.
        unsafe {
            let monitor = MonitorFromPoint(pointer, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return false;
            }
            let (mut dpi, mut dy) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy);
            let b = placement(self.icon, info.rcWork, dpi.max(96));
            self.bounds = b;
            SetWindowPos(
                self.window,
                Some(HWND_TOPMOST),
                b.left,
                b.top,
                b.right - b.left,
                b.bottom - b.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
            .is_ok()
        }
    }

    fn hide(&mut self) {
        // SAFETY: this window owns the timer. No polling while the panel is idle.
        unsafe {
            let _ = KillTimer(Some(self.window), 1);
            let _ = ShowWindow(self.window, SW_HIDE);
        }
        self.entered = None;
        self.visible = false;
        self.over = None;
        self.pressed = None;
    }

    fn repaint(&self) {
        // SAFETY: the class handles WM_PAINT and paints the complete client area.
        unsafe {
            let _ = InvalidateRect(Some(self.window), None, false);
        }
    }

    fn tick(&mut self) {
        let mut pointer = POINT::default();
        // SAFETY: GetCursorPos fills a valid local POINT.
        if unsafe { GetCursorPos(&mut pointer) }.is_err() {
            self.hide();
            return;
        }
        let on_icon = inside(self.icon, pointer);
        if let Some(entered) = self.entered {
            if !on_icon {
                self.hide();
                return;
            }
            if entered.elapsed() < SHOW_DELAY {
                return;
            }
            self.entered = None;
            if !self.open(pointer) {
                self.hide();
                return;
            }
            self.visible = true;
            self.repaint();
        }
        if !self.visible {
            return;
        }
        let over = button(self.bounds, pointer);
        if over.is_some() || on_icon {
            self.last_inside = Instant::now();
        } else if self.last_inside.elapsed() >= CROSSING_TIME {
            self.hide();
            return;
        }
        if self.over != over {
            self.over = over;
            if over != self.pressed {
                self.pressed = None
            }
            self.repaint();
        }
    }

    fn mouse(&mut self, down: bool, coords: LPARAM) {
        let point = POINT {
            x: self.bounds.left + (coords.0 as i16) as i32,
            y: self.bounds.top + ((coords.0 >> 16) as i16) as i32,
        };
        let hit = button(self.bounds, point);
        if down {
            self.pressed = hit;
            return;
        }
        if hit.is_some() && self.pressed.take() == hit {
            let action = match hit {
                Some(0) => Msg::Prev,
                Some(1) => Msg::Toggle,
                Some(2) => Msg::Stop,
                Some(3) => Msg::Next,
                _ => return,
            };
            self.bus.send(action);
        }
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_TIMER => with_panel(Panel::tick),
        WM_LBUTTONDOWN | WM_LBUTTONUP => with_panel(|p| p.mouse(msg == WM_LBUTTONDOWN, lp)),
        WM_CLOSE | WM_RBUTTONDOWN => with_panel(Panel::hide),
        WM_PAINT => {
            // SAFETY: every BeginPaint is paired with EndPaint, even on re-entry.
            unsafe {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                with_panel(|panel| paint(dc, panel));
                let _ = EndPaint(hwnd, &ps);
            }
        }
        // SAFETY: unhandled window messages retain their original parameters.
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

// Rasterize the same silhouettes as the thumbnail toolbar. A single blit keeps
// the hover highlight and the icon together without GDI background flicker.
fn pixels(w: i32, h: i32, playing: bool, over: Option<usize>) -> Vec<u32> {
    let icons = [
        Glyph::Previous,
        if playing { Glyph::Pause } else { Glyph::Play },
        Glyph::Stop,
        Glyph::Next,
    ];
    let mut buffer = vec![0x393939; (w * h) as usize];
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = x * 4 / w;
            let cx = (2 * i + 1) * w / 8;
            let dx = x - cx;
            let dy = y - h / 2;
            let hover = over == Some(i as usize);
            let inset = (h * 5 / BUTTON_SIZE).max(1);
            let edge = |v: i32| ((2 * v + 1).abs() - (h - 4 * inset)).max(0);
            let lit = hover && edge(dx).pow(2) + edge(dy).pow(2) <= (2 * inset).pow(2);
            let bg = if lit { 45 } else { 15 };
            let fg = if hover { 255 } else { 224 };
            let mut covered = 0;
            if dx.abs() <= h / 4 && dy.abs() <= h / 4 {
                // Four samples per axis, glyph canvas spans half the button.
                let coord = |v, sample| ((8 * v + sample) * 16i32) / h;
                for sy in [1, 3, 5, 7] {
                    for sx in [1, 3, 5, 7] {
                        covered +=
                            u32::from(icons[i as usize].covers(coord(dx, sx), coord(dy, sy)));
                    }
                }
            }
            buffer[(y * w + x) as usize] = (bg + (fg - bg) * covered / 16) * 0x010101;
        }
    }
    buffer
}

fn paint(dc: HDC, p: &Panel) {
    let w = p.bounds.right - p.bounds.left;
    let h = p.bounds.bottom - p.bounds.top;
    if w <= 0 || h <= 0 {
        return;
    }
    let buffer = pixels(w, h, p.playing, p.over);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: the top-down BGRA buffer is valid for h complete rows.
    unsafe {
        SetDIBitsToDevice(
            dc,
            0,
            0,
            w as u32,
            h as u32,
            0,
            0,
            0,
            h as u32,
            buffer.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compact_controls_scale_and_toggle_in_place() {
        for dpi in [96, 120, 144, 192] {
            let b = placement(
                RECT::default(),
                RECT {
                    right: 1920,
                    bottom: 1080,
                    ..Default::default()
                },
                dpi,
            );
            let (w, h) = (b.right - b.left, b.bottom - b.top);
            assert_eq!(w, 144 * dpi as i32 / 96);
            assert_eq!(w, 4 * h);
            let play = pixels(w, h, false, None);
            let pause = pixels(w, h, true, None);
            for i in 0..4 {
                let area = |p: &[u32]| {
                    p.chunks(w as usize)
                        .flat_map(|row| row[i * h as usize..(i + 1) * h as usize].iter().copied())
                        .collect::<Vec<_>>()
                };
                assert!(area(&play).iter().any(|&v| v > 0xaaaaaa));
                assert_eq!(area(&play) != area(&pause), i == 1);
            }
        }
    }

    #[test]
    fn clamps_to_secondary_monitor_and_keeps_icon_clickable() {
        let area = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        for (x, y) in [(-24, 1044), (-1900, 2)] {
            let b = placement(
                RECT {
                    left: x,
                    top: y,
                    right: x + 18,
                    bottom: y + 18,
                },
                area,
                144,
            );
            assert!(
                b.left >= area.left
                    && b.right <= area.right
                    && b.top >= 0
                    && b.bottom <= area.bottom
            );
            assert!(!inside(b, POINT { x, y }));
            for i in 0..4 {
                assert_eq!(
                    button(
                        b,
                        POINT {
                            x: b.left + (2 * i + 1) * (b.right - b.left) / 8,
                            y: (b.top + b.bottom) / 2
                        }
                    ),
                    Some(i as usize)
                );
            }
        }
    }
}
