//! The window. It has a frame of its own, but Windows still moves, sizes and snaps it.
//!
//! Some things run a loop of their own until they are over: menus of Windows, dragging, sizing. The program is not held
//! while they do, so it goes on painting and answering in the meantime.
use crate::app::{Act, App, Ask, Button};
use crate::view::{self, CAPTION, TABS};
use brisk_core::config::Config;
use brisk_core::select::Mods;
use brisk_draw::{Card, Gfx, Screen};
use brisk_platform::transfer::{self, Held, Way};
use brisk_platform::{menu, usual, util};
use std::cell::RefCell;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{channel, Receiver};
use std::time::Instant;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const WAKE: u32 = WM_APP;
const TIMER: usize = 1;

struct Shell {
    window: HWND,
    app: App,
    screen: Screen,
    soft: bool,
    /// The graphics card, once its driver is loaded.
    card: Receiver<Result<Card>>,
    tracking: bool,
    /// Half a surrogate pair, waiting for the other.
    half: Option<u16>,
    full: bool,
    /// What the taskbar calls the window: the folder in front.
    title: String,
    /// How many pictures were painted, for the trace.
    count: u32,
    began: Instant,
}

thread_local! {
    static SHELL: RefCell<Option<Shell>> = const { RefCell::new(None) };
}
/// `None` if there is no program yet, or if it is being used further up.
fn with<R>(f: impl FnOnce(&mut Shell) -> R) -> Option<R> {
    SHELL.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
}

/// Tell the window that there are messages. Harmless without one.
pub fn wake(window: isize) {
    if window != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(window as _)), WAKE, WPARAM(0), LPARAM(0));
        }
    }
}

fn settings() -> std::path::PathBuf {
    util::data().join("config.txt")
}

/// With `BRISK_TRACE` set, say how long it took to get here, and do not come to the front.
fn mark(began: Instant, what: &str) -> bool {
    let on = std::env::var_os("BRISK_TRACE").is_some();
    if on {
        eprintln!("{:7.1} ms  {what}", began.elapsed().as_secs_f32() * 1000.0);
    }
    on
}

pub fn run(start: Option<String>, soft: bool) -> Result<()> {
    let began = Instant::now();
    unsafe {
        let _ = windows::Win32::System::Ole::OleInitialize(None);
        let hi = GetModuleHandleW(None)?;
        let class = w!("BriskWindow");
        let icon = LoadIconW(Some(hi.into()), PCWSTR(1 as _)).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc),
            hInstance: hi.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: icon,
            hIconSm: icon,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let cfg = Config::read(&std::fs::read_to_string(settings()).unwrap_or_default());
        let style = WS_OVERLAPPEDWINDOW;
        let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW;
        let window = CreateWindowExW(ex, class, w!("Brisk"), style, CW_USEDEFAULT, CW_USEDEFAULT, 1180, 760, None, None, Some(hi.into()), None)?;
        place(window, &cfg);
        let look = util::look();
        mark(began, "window");
        // The processor paints until the card is ready.
        let gfx = Gfx::new(true)?;
        mark(began, "graphics");
        let scale = GetDpiForWindow(window) as f32 / 96.0;
        let (w, h) = inside(window);
        let screen = gfx.screen(window.0 as isize, w, h)?;
        mark(began, "swap chain");
        let max = cfg.maximized;
        let mut app = App::new(gfx, cfg, look, scale);
        app.link.window.store(window.0 as isize, Relaxed);
        let first = start.unwrap_or_else(|| app.home());
        app.open_tab(&first);
        if app.cfg.split {
            app.split();
        }
        dress(window, &look);
        let (tx, card) = channel();
        SHELL.set(Some(Shell { window, app, screen, soft, card, tracking: false, half: None, full: false, title: String::new(), count: 0, began }));
        // The frame is worked out anew, now without a title bar.
        SetWindowPos(window, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE)?;
        let _ = transfer::accept(window.0 as isize, Box::new(held));
        let _ = AddClipboardFormatListener(window);
        // The first picture is there before the window, so nobody sees it empty.
        with(|s| s.paint(false));
        let quiet = mark(began, "first picture");
        let _ = ShowWindow(
            window,
            if quiet {
                SW_SHOWNOACTIVATE
            } else if max {
                SW_SHOWMAXIMIZED
            } else {
                SW_SHOWNORMAL
            },
        );
        mark(began, "shown");
        if !soft {
            let me = window.0 as isize;
            std::thread::spawn(move || {
                let _ = tx.send(Card::new(false));
                wake(me);
            });
        }
        std::thread::spawn(usual::renew);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        mark(began, &format!("closing, after {} pictures", with(|s| s.count).unwrap_or(0)));
        drop(SHELL.take());
        mark(began, "closed");
        Ok(())
    }
}

/// Milliseconds one picture takes in a window of this size that is never shown, scrolling all the while.
pub fn pace(dir: &str, soft: bool, w: u32, h: u32) -> Result<(f64, f64)> {
    unsafe {
        let window = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), w!(""), WS_POPUP, 0, 0, w as i32, h as i32, None, None, None, None)?;
        let gfx = Gfx::new(soft)?;
        let mut screen = gfx.screen(window.0 as isize, w, h)?;
        let look = util::Look { dark: true, transparency: true, animations: false, accent: None };
        let mut app = App::new(gfx, Config::default(), look, 1.0);
        app.open_tab(dir);
        let mut times = vec![];
        for i in 0..160 {
            app.pump();
            app.wheel(-0.4);
            let t = Instant::now();
            screen.paint(1.0, false, |p| view::paint(&mut app, p))?;
            // Until the work is really done, not merely handed over.
            screen.finish();
            if i >= 60 {
                times.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            std::thread::sleep(std::time::Duration::from_millis(6));
        }
        let _ = DestroyWindow(window);
        times.sort_by(f64::total_cmp);
        Ok((times[times.len() / 2], times[times.len() * 95 / 100]))
    }
}

/// Where it was last time, if there is still a screen there. Else a good size for the screen it is on.
fn place(window: HWND, cfg: &Config) {
    unsafe {
        let old = cfg.window.map(|[x, y, w, h]| RECT { left: x, top: y, right: x + w, bottom: y + h });
        if let Some(r) = old.filter(|r| !MonitorFromRect(r, MONITOR_DEFAULTTONULL).is_invalid()) {
            let _ = SetWindowPos(window, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            return;
        }
        let k = GetDpiForWindow(window) as f32 / 96.0;
        let _ = SetWindowPos(window, None, 0, 0, (1180.0 * k) as i32, (760.0 * k) as i32, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE);
    }
}
fn dress(window: HWND, look: &util::Look) {
    unsafe {
        let set = |a: DWMWINDOWATTRIBUTE, v: i32| {
            let _ = DwmSetWindowAttribute(window, a, &v as *const _ as _, 4);
        };
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, look.dark as i32);
        set(DWMWA_SYSTEMBACKDROP_TYPE, if look.transparency { DWMSBT_TABBEDWINDOW.0 } else { DWMSBT_NONE.0 });
        let _ = DwmExtendFrameIntoClientArea(window, &MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 });
    }
}
fn inside(window: HWND) -> (u32, u32) {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(window, &mut r);
    }
    ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32)
}
fn mods() -> Mods {
    let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) < 0 };
    // Both at once are AltGr, with which letters are typed.
    Mods { ctrl: down(VK_CONTROL) && !down(VK_MENU), shift: down(VK_SHIFT) }
}
fn held(what: Held, files: &[String]) -> Way {
    let client = |x: i32, y: i32| {
        let mut p = POINT { x, y };
        with(|s| unsafe {
            let _ = ScreenToClient(s.window, &mut p);
        });
        (p.x, p.y)
    };
    let what = match what {
        Held::Over { x, y, ctrl, shift } => {
            let (x, y) = client(x, y);
            Held::Over { x, y, ctrl, shift }
        }
        Held::Dropped { x, y, ctrl, shift } => {
            let (x, y) = client(x, y);
            Held::Dropped { x, y, ctrl, shift }
        }
        Held::Gone => Held::Gone,
    };
    let r = with(|s| {
        let w = s.app.held(what, files);
        s.after();
        w
    });
    r.unwrap_or(Way::No)
}

impl Shell {
    fn paint(&mut self, wait: bool) {
        let scale = self.app.scale;
        let app = &mut self.app;
        app.dirty = false;
        self.count += 1;
        if self.screen.paint(scale, wait, |p| view::paint(app, p)).is_err() {
            // The graphics card was taken away or started anew.
            let _ = Card::new(self.soft).and_then(|c| self.change(c));
        }
        if !self.full && self.app.tab().since.is_none() {
            self.full = true;
            mark(self.began, "picture with the files");
        }
        self.after();
    }
    fn change(&mut self, card: Card) -> Result<()> {
        let gfx = Gfx::with(card, Some(&self.app.gfx))?;
        self.screen.renew(&gfx)?;
        self.app.gfx = gfx;
        self.app.dirty = true;
        mark(self.began, "other card");
        Ok(())
    }
    /// After something has happened: paint if need be, and see when to wake up next.
    fn after(&mut self) {
        unsafe {
            let title = self.app.tab().title();
            if title != self.title {
                let _ = SetWindowTextW(self.window, &HSTRING::from(&title));
                self.title = title;
            }
            if self.app.dirty || self.app.moving() {
                let _ = InvalidateRect(Some(self.window), None, false);
            }
            match self.app.wake() {
                Some(t) => {
                    let ms = t.saturating_duration_since(Instant::now()).as_millis() as u32 + 1;
                    SetTimer(Some(self.window), TIMER, ms, None);
                }
                None => {
                    let _ = KillTimer(Some(self.window), TIMER);
                }
            }
        }
    }
    fn units(&self, l: LPARAM) -> (f32, f32) {
        let (x, y) = point(l);
        (x as f32 / self.app.scale, y as f32 / self.app.scale)
    }
    fn save(&mut self) {
        unsafe {
            let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            if GetWindowPlacement(self.window, &mut p).is_ok() {
                let r = p.rcNormalPosition;
                self.app.cfg.window = Some([r.left, r.top, r.right - r.left, r.bottom - r.top]);
                self.app.cfg.maximized = IsZoomed(self.window).as_bool();
            }
        }
        let (file, new) = (settings(), settings().with_extension("new"));
        let _ = std::fs::create_dir_all(util::data());
        // Written beside it and swapped in, so there is always a whole one.
        if std::fs::write(&new, self.app.cfg.write()).is_ok() {
            let _ = std::fs::rename(new, file);
        }
    }
}

fn point(l: LPARAM) -> (i32, i32) {
    (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32)
}

/// Do what the program has asked for, now that nobody holds it.
fn serve() {
    while let Some((ask, window, scale)) = with(|s| s.app.asks.pop_front().map(|a| (a, s.window, s.app.scale))).flatten() {
        unsafe {
            match ask {
                Ask::Minimize => drop(ShowWindow(window, SW_MINIMIZE)),
                Ask::Maximize => drop(ShowWindow(window, if IsZoomed(window).as_bool() { SW_RESTORE } else { SW_MAXIMIZE })),
                Ask::Close => {
                    let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                Ask::Drag(paths) => {
                    let _ = ReleaseCapture();
                    let _ = transfer::drag(window.0 as isize, &paths);
                    with(|s| s.app.release());
                }
                Ask::Menu { dir, paths, x, y } => {
                    let mut p = POINT { x: (x * scale) as i32, y: (y * scale) as i32 };
                    let _ = ClientToScreen(window, &mut p);
                    let r = menu::show(window.0 as isize, &dir, &paths, p.x, p.y);
                    if r == Ok(menu::Chosen::Rename) {
                        with(|s| s.app.act(Act::Rename));
                    }
                }
                Ask::Verb { dir, paths, verb } => {
                    let _ = menu::verb(window.0 as isize, &dir, &paths, verb);
                }
            }
        }
        with(|s| s.after());
    }
}

/// What a point of the window is to Windows: an edge to pull, a title bar to move it by, or ours.
fn hit(window: HWND, l: LPARAM, zoomed: bool) -> u32 {
    unsafe {
        let (x, y) = point(l);
        let mut p = POINT { x, y };
        let _ = ScreenToClient(window, &mut p);
        let (w, _) = inside(window);
        let w = w as i32;
        let r = with(|s| {
            let k = s.app.scale;
            let edge = (6.0 * k) as i32;
            if !zoomed && p.y < edge {
                return if p.x < edge * 2 {
                    HTTOPLEFT
                } else if p.x > w - edge * 2 {
                    HTTOPRIGHT
                } else {
                    HTTOP
                };
            }
            let (x, y) = (p.x as f32 / k, p.y as f32 / k);
            if s.app.frame.maximize.contains(x, y) {
                // Only so does Windows offer its layouts there.
                return HTMAXBUTTON;
            }
            let free = !s.app.spots.iter().any(|s| s.r.contains(x, y));
            if y < TABS && free && x < w as f32 / k - 3.0 * CAPTION {
                HTCAPTION
            } else {
                HTCLIENT
            }
        });
        r.unwrap_or(HTCLIENT)
    }
}

unsafe extern "system" fn proc(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(r) = menu::message(msg, w, l) {
        return r;
    }
    let r = handle(window, msg, w, l);
    if msg != WM_PAINT {
        serve();
    }
    r.unwrap_or_else(|| DefWindowProcW(window, msg, w, l))
}

/// `None`: whatever Windows does with it.
unsafe fn handle(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    let done = Some(LRESULT(0));
    match msg {
        WM_NCCALCSIZE if w.0 != 0 => {
            // The whole height is ours; the other sides keep the edges by which the window is sized.
            let p = &mut *(l.0 as *mut NCCALCSIZE_PARAMS);
            let top = p.rgrc[0].top;
            DefWindowProcW(window, msg, w, l);
            p.rgrc[0].top = top;
            if IsZoomed(window).as_bool() {
                let dpi = GetDpiForWindow(window);
                p.rgrc[0].top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            }
            done
        }
        WM_NCHITTEST => {
            let r = DefWindowProcW(window, msg, w, l);
            if r.0 != HTCLIENT as isize {
                return Some(r);
            }
            Some(LRESULT(hit(window, l, IsZoomed(window).as_bool()) as isize))
        }
        WM_NCMOUSEMOVE | WM_NCLBUTTONDOWN | WM_NCLBUTTONUP | WM_NCLBUTTONDBLCLK | WM_NCMOUSELEAVE => {
            let on = w.0 as u32 == HTMAXBUTTON && msg != WM_NCMOUSELEAVE;
            with(|s| {
                let c = s.app.frame.maximize.center_point();
                if on {
                    s.app.moved(c.0, c.1, Mods::default());
                } else {
                    s.app.leave();
                }
                if on && msg == WM_NCLBUTTONUP {
                    s.app.act(Act::Maximize);
                }
                s.after();
            });
            // Windows would draw a button of its own there.
            if on && msg != WM_NCMOUSEMOVE {
                done
            } else {
                None
            }
        }
        WM_ERASEBKGND => Some(LRESULT(1)),
        WM_PAINT => {
            let _ = ValidateRect(Some(window), None);
            with(|s| s.paint(true));
            done
        }
        WM_SIZE => {
            with(|s| {
                if w.0 as u32 == SIZE_MINIMIZED {
                    s.screen.trim();
                    return;
                }
                s.app.maximized = w.0 as u32 == SIZE_MAXIMIZED;
                let (w, h) = inside(window);
                let _ = s.screen.resize(w, h);
                // At once, or the edge would run ahead of the picture.
                s.paint(false);
            });
            done
        }
        WM_GETMINMAXINFO => {
            let k = GetDpiForWindow(window) as f32 / 96.0;
            (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (460.0 * k) as i32, y: (320.0 * k) as i32 };
            done
        }
        WM_DPICHANGED => {
            let r = &*(l.0 as *const RECT);
            with(|s| s.app.rescale((w.0 & 0xffff) as f32 / 96.0));
            let _ = SetWindowPos(window, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            done
        }
        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            with(|s| {
                let look = util::look();
                if look != s.app.look {
                    dress(window, &look);
                    s.app.relook(look);
                    s.after();
                }
            });
            None
        }
        WM_DEVICECHANGE => {
            with(|s| crate::jobs::look_for_drives(&s.app.link));
            None
        }
        WM_CLIPBOARDUPDATE => {
            with(|s| {
                s.app.clipboard();
                s.after();
            });
            done
        }
        WAKE => {
            with(|s| {
                if let Ok(Ok(c)) = s.card.try_recv() {
                    let _ = s.change(c);
                }
                s.app.pump();
                s.after();
            });
            done
        }
        // Files are still being copied: go out of sight now, and really when they are done.
        WM_CLOSE if with(|s| s.app.leave_when_done()) == Some(true) => {
            let _ = ShowWindow(window, SW_HIDE);
            done
        }
        WM_TIMER if w.0 == TIMER => {
            with(|s| {
                s.app.tick();
                s.after();
            });
            done
        }
        WM_SETCURSOR if (l.0 & 0xffff) as u32 == HTCLIENT => {
            let shape = with(|s| {
                let a = &s.app;
                if a.on_edge() {
                    IDC_SIZEWE
                } else if a.mouse.is_some_and(|(x, y)| a.fields.iter().any(|f| f.1.contains(x, y)) && a.menu.is_none()) {
                    IDC_IBEAM
                } else {
                    IDC_ARROW
                }
            });
            SetCursor(LoadCursorW(None, shape.unwrap_or(IDC_ARROW)).ok());
            Some(LRESULT(1))
        }
        WM_MOUSEMOVE => {
            with(|s| {
                if !s.tracking {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
                    s.tracking = TrackMouseEvent(&mut t).is_ok();
                }
                let (x, y) = s.units(l);
                s.app.moved(x, y, mods());
                s.after();
            });
            done
        }
        WM_MOUSELEAVE => {
            with(|s| {
                s.tracking = false;
                s.app.leave();
                s.after();
            });
            done
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_MBUTTONDOWN => {
            let b = match msg {
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => Button::Left,
                WM_MBUTTONDOWN => Button::Middle,
                _ => Button::Right,
            };
            if b == Button::Left {
                SetCapture(window);
            }
            with(|s| {
                let (x, y) = s.units(l);
                s.app.down(x, y, b, mods(), msg == WM_LBUTTONDBLCLK);
                s.after();
            });
            done
        }
        WM_LBUTTONUP => {
            with(|s| {
                let (x, y) = s.units(l);
                s.app.up(x, y);
                s.after();
            });
            let _ = ReleaseCapture();
            done
        }
        WM_CAPTURECHANGED => {
            with(|s| {
                s.app.release();
                s.after();
            });
            done
        }
        WM_XBUTTONUP => {
            with(|s| {
                s.app.act(if w.0 >> 16 == 1 { Act::Back } else { Act::Forward });
                s.after();
            });
            Some(LRESULT(1))
        }
        WM_MOUSEWHEEL => {
            with(|s| {
                s.app.wheel((w.0 >> 16) as i16 as f32 / 120.0);
                s.after();
            });
            done
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let alt = msg == WM_SYSKEYDOWN;
            let used = with(|s| {
                let used = s.app.key(VIRTUAL_KEY(w.0 as u16), mods(), alt);
                s.after();
                used
            });
            if used == Some(true) || !alt {
                done
            } else {
                None
            }
        }
        WM_CHAR => {
            with(|s| {
                let u = w.0 as u16;
                let c = match (s.half.take(), u) {
                    (_, 0xd800..=0xdbff) => {
                        s.half = Some(u);
                        return;
                    }
                    (Some(a), 0xdc00..=0xdfff) => char::decode_utf16([a, u]).next().and_then(|c| c.ok()),
                    _ => char::from_u32(u as u32),
                };
                c.into_iter().for_each(|c| s.app.char(c));
                s.after();
            });
            done
        }
        // Without this, every Alt with an arrow would make a sound.
        WM_SYSCHAR if w.0 != ' ' as usize => done,
        WM_DESTROY => {
            with(|s| s.save());
            transfer::keep();
            let _ = windows::Win32::System::Ole::RevokeDragDrop(window);
            PostQuitMessage(0);
            done
        }
        _ => None,
    }
}
