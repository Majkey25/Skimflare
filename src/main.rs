#![windows_subsystem = "windows"]
// Win32 callbacks run on this thread. Do not retain a borrowed state across dispatch.
#![allow(unsafe_op_in_unsafe_fn)]
mod media;
mod paint;
mod view;
use std::{
    cell::RefCell,
    fs::File,
    io,
    mem::size_of,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};
use view::{Mode, Row, Source};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::Dialogs::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*,
        WindowsAndMessaging::*,
    },
};
// Only one expensive decode or search may be active. A replacement cancels
// queued work even when Windows is still decoding the prior document.
type Work = Box<dyn FnOnce() + Send>;
fn worker() -> &'static mpsc::Sender<Work> {
    static QUEUE: std::sync::OnceLock<mpsc::Sender<Work>> = std::sync::OnceLock::new();
    QUEUE.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Work>();
        thread::spawn(move || {
            for run in rx {
                run()
            }
        });
        tx
    })
}
const DONE: u32 = WM_APP + 10;
const TIMER: usize = 7;
fn wheel_steps(rest: &mut i32, delta: i32) -> i32 {
    if delta.signum() != rest.signum() {
        *rest = 0
    }
    *rest += delta;
    let steps = *rest / 120;
    *rest %= 120;
    steps
}
#[test]
fn trackpad() {
    let mut rest = 0;
    for _ in 0..3 {
        assert_eq!(wheel_steps(&mut rest, 30), 0)
    }
    assert_eq!(wheel_steps(&mut rest, 30), 1);
    assert_eq!(wheel_steps(&mut rest, -40), 0);
    assert_eq!(wheel_steps(&mut rest, 240), 2);
}
fn file_id(file: &File) -> Option<(u32, u32, u32)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    let mut data = BY_HANDLE_FILE_INFORMATION::default();
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut data) };
    (ok != 0).then_some((
        data.dwVolumeSerialNumber,
        data.nFileIndexHigh,
        data.nFileIndexLow,
    ))
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn human(b: u64) -> String {
    for (shift, name) in [(40, "TiB"), (30, "GiB"), (20, "MiB"), (10, "KiB")] {
        if b >= 1 << shift {
            return format!("{:.2} {name}", b as f64 / (1u64 << shift) as f64);
        }
    }
    format!("{b} B")
}
fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
enum Reply {
    Found(Option<u64>),
    Image(media::Picture),
}
type Answer = Result<Reply, String>;
struct Pending {
    rx: mpsc::Receiver<Answer>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}
struct App {
    hwnd: HWND,
    path: PathBuf,
    src: Source,
    original: Mode,
    pos: u64,
    rows: Vec<Row>,
    cols: usize,
    lines: usize,
    pic: Option<media::Picture>,
    job: Option<Pending>,
    follow: bool,
    wheel: i32,
    query: String,
    hit: Option<u64>,
    status: String,
    searching: bool,
    edit: HWND,
    dpi: i32,
    w: i32,
    h: i32,
    font: HFONT,
    zoom: i32,
}
impl App {
    fn new(path: PathBuf) -> io::Result<Self> {
        let src = Source::open(File::open(&path)?)?;
        Ok(Self {
            hwnd: null_mut(),
            path,
            original: src.mode,
            pos: src.first(),
            src,
            rows: vec![],
            cols: 100,
            lines: 24,
            pic: None,
            job: None,
            follow: false,
            wheel: 0,
            query: String::new(),
            hit: None,
            status: String::new(),
            searching: false,
            edit: null_mut(),
            dpi: 96,
            w: 0,
            h: 0,
            font: null_mut(),
            zoom: 0,
        })
    }
    fn d(&self, n: i32) -> i32 {
        (n * self.dpi + 48) / 96
    }
    fn top(&self) -> i32 {
        self.d(if self.searching { 116 } else { 64 })
    }
    fn line(&self) -> i32 {
        self.d(23 + self.zoom)
    }

    fn repaint(&self) {
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }
    fn layout(&mut self) {
        let mut rc = RECT::default();
        unsafe { GetClientRect(self.hwnd, &mut rc) };
        self.w = rc.right;
        self.h = rc.bottom;
        self.cols =
            (((self.w - self.d(148)) / self.d(10 + self.zoom / 2).max(1)).clamp(10, 350)) as usize;
        self.lines =
            ((self.h - self.top() - self.d(67)) / self.line().max(1)).clamp(1, 140) as usize;
        if !self.edit.is_null() {
            unsafe {
                MoveWindow(
                    self.edit,
                    self.d(32),
                    self.d(78),
                    (self.w - self.d(350)).max(35),
                    self.d(27),
                    1,
                );
            }
        }
        if self.follow {
            self.bottom()
        } else if self.pic.is_none() {
            self.seek(self.pos)
        } else {
            self.repaint()
        }
    }
    fn read(&mut self, at: u64) -> io::Result<()> {
        let target = at.clamp(self.src.first(), self.src.size);
        self.rows = self.src.rows(target, self.cols, self.lines + 1)?;
        self.pos = self.rows.first().map_or(target, |r| r.pos);
        Ok(())
    }
    fn seek(&mut self, at: u64) {
        if let Err(e) = self.read(at) {
            self.status = e.to_string();
            self.rows.clear()
        }
        self.repaint()
    }
    fn bottom(&mut self) {
        if let Ok(meta) = self.src.file.metadata() {
            self.src.size = meta.len()
        }
        match self.src.before(self.src.size, self.cols, self.lines) {
            Ok(p) => self.seek(p),
            Err(e) => {
                self.status = e.to_string();
                self.repaint()
            }
        }
    }
    fn submit(&mut self, task: impl FnOnce(&AtomicBool) -> Answer + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let flag = Arc::new(AtomicBool::new(false));
        self.job = Some(Pending {
            rx,
            cancel: flag.clone(),
        });
        let handle = self.hwnd as isize;
        let request: Work = Box::new(move || {
            if flag.load(Ordering::Relaxed) {
                return;
            }
            let answer = task(&flag);
            if tx.send(answer).is_ok() {
                unsafe {
                    PostMessageW(handle as HWND, DONE, 0, 0);
                }
            }
        });
        if worker().send(request).is_err() {
            self.job = None;
            self.status = "Preview worker stopped".into();
        }
        self.repaint();
    }
    fn picture(&mut self, page: u32) {
        if self.job.is_some() {
            return;
        }
        self.status = "Rendering…".to_string();
        let path = self.path.clone();
        self.submit(move |_| media::load(&path, page).map(Reply::Image));
    }
    fn receive(&mut self) {
        let Some(answer) = self.job.as_ref().and_then(|job| job.rx.try_recv().ok()) else {
            return;
        };
        self.job = None;
        self.status.clear();
        match answer {
            Ok(Reply::Image(p)) => {
                self.rows.clear();
                self.pic = Some(p)
            }
            Ok(Reply::Found(Some(p))) => {
                self.hit = Some(p);
                self.status = format!(
                    "Match at byte {p}     /     Enter   Next      Shift + Enter   Previous"
                );
                let start = self
                    .src
                    .before(p, self.cols, self.lines.min(8).saturating_sub(1))
                    .unwrap_or(p);
                self.seek(start);
                if self.rows.len() < self.lines {
                    self.bottom();
                }
                if self.pos > p || self.rows.get(self.lines).is_some_and(|row| row.pos <= p) {
                    self.seek(p)
                }
            }
            Ok(Reply::Found(None)) => {
                self.hit = None;
                self.status = "No match".into()
            }
            Err(e) => {
                self.status = format!(
                    "Cannot preview  ·  {}",
                    e.lines().next().unwrap_or("Read error")
                )
            }
        }
        self.repaint();
    }
    fn last_error(&mut self) {
        if self.pic.is_some() || media::supports(&self.path) {
            return;
        }
        self.hit = None;
        self.search_box(true);
        unsafe {
            SetWindowTextW(self.edit, wide("ERROR").as_ptr());
            SendMessageW(self.edit, 0xb1, 0, -1);
        }
        self.bottom();
        self.search(true, true);
    }
    fn search_box(&mut self, show: bool) {
        if self.pic.is_some() || media::supports(&self.path) {
            return;
        }
        self.searching = show;
        unsafe {
            if show {
                self.set_follow(false);
                ShowWindow(self.edit, SW_SHOW);
                SetFocus(self.edit);
                SendMessageW(self.edit, 0x00b1, 0, -1);
            } else {
                ShowWindow(self.edit, SW_HIDE);
                SetFocus(self.hwnd);
                self.job = None;
                self.status.clear();
                self.hit = None;
            }
        }
        self.layout();
    }
    fn search(&mut self, back: bool, from_end: bool) {
        if self.pic.is_some() || media::supports(&self.path) {
            return;
        }
        if let Ok(meta) = self.src.file.metadata() {
            self.src.size = meta.len()
        }
        let mut chars = [0u16; 513];
        let n = unsafe { GetWindowTextW(self.edit, chars.as_mut_ptr(), chars.len() as i32) };
        let text = String::from_utf16_lossy(&chars[..n as usize]);
        if text.is_empty() {
            self.search_box(true);
            return;
        }
        self.set_follow(false);
        if self.query != text {
            self.hit = None;
            self.query = text
        }
        let src = self.src.clone();
        let key = src.mode.bytes(&self.query);
        let first = src.first();
        let split = if from_end {
            src.size
        } else if let Some(h) = self.hit {
            if back { h } else { h + 1 }
        } else if back {
            self.rows.get(self.lines).map_or(src.size, |r| r.pos)
        } else {
            self.pos
        };
        self.status = if back {
            "Searching backward…"
        } else {
            "Searching…"
        }
        .into();
        self.submit(move |flag| {
            let cancelled = || flag.load(Ordering::Relaxed);
            let ranges = if back {
                [(first, split), (split, src.size)]
            } else {
                [(split, src.size), (first, split)]
            };
            for (a, b) in ranges {
                if let Some(pos) = src
                    .find(&key, a, b, back, cancelled)
                    .map_err(|e| e.to_string())?
                {
                    return Ok(Reply::Found(Some(pos)));
                }
                if cancelled() {
                    break;
                }
            }
            Ok(Reply::Found(None))
        });
    }
    fn refresh_tail(&mut self) {
        let next = File::open(&self.path).and_then(|f| {
            let new = file_id(&f);
            let meta = f.metadata()?;
            if new.is_some()
                && new == file_id(&self.src.file)
                && meta.len() == self.src.size
                && self.src.modified.is_some()
                && meta.modified().ok() == self.src.modified
            {
                Ok(None)
            } else {
                Source::open(f).map(Some)
            }
        });
        match next {
            Ok(Some(mut source)) => {
                let mode = self.src.mode;
                let manual = self.original != mode;
                self.original = source.mode;
                if manual {
                    source.mode = mode;
                }
                self.src = source;
                self.status.clear();
                self.bottom();
            }
            Ok(None) => {
                if !self.status.is_empty() {
                    self.status.clear();
                    self.repaint()
                }
            }
            Err(_) => {
                if self.status.is_empty() {
                    self.status = "Waiting for the log file…".into();
                    self.repaint()
                }
            }
        }
    }
    fn set_follow(&mut self, on: bool) {
        if self.pic.is_some() || media::supports(&self.path) {
            return;
        }
        self.follow = on;
        unsafe {
            if on {
                if self.searching {
                    self.search_box(false);
                }
                SetTimer(self.hwnd, TIMER, 700, None);
                self.bottom()
            } else {
                KillTimer(self.hwnd, TIMER);
                self.repaint();
            }
        }
    }
    fn move_by(&mut self, amt: i32) {
        self.set_follow(false);
        if let Some(p) = &self.pic {
            let next = (p.page as i64 + amt.signum() as i64).clamp(0, p.pages as i64 - 1) as u32;
            if next != p.page {
                self.picture(next)
            }
        } else if amt < 0 {
            if let Ok(p) = self.src.before(self.pos, self.cols, (-amt) as usize) {
                self.seek(p)
            }
        } else if self.rows.len() > self.lines {
            self.seek(self.rows[(amt as usize).min(self.lines)].pos)
        }
    }
    fn jump(&mut self, num: i32, den: i32) {
        if den <= 0 {
            return;
        }
        let scale = (num as f64 / den as f64).clamp(0., 1.);
        if let Some(p) = &self.pic {
            if p.pages > 1 {
                self.picture((scale * (p.pages - 1) as f64).round() as u32)
            }
            return;
        }
        self.set_follow(false);
        if scale >= 0.99999 {
            self.bottom()
        } else {
            self.seek(((self.src.size as f64 * scale) as u64).min(self.src.size.saturating_sub(1)))
        }
    }
    fn key(&mut self, k: u16, ctrl: bool, shift: bool) -> bool {
        if ctrl && k == VK_F {
            self.search_box(true);
            return true;
        }
        if k == VK_ESCAPE || ctrl && k == VK_W {
            if self.searching && k == VK_ESCAPE {
                self.search_box(false)
            } else {
                unsafe {
                    PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
                }
            }
            return true;
        }
        if k == VK_F3 && !self.searching {
            self.search_box(true);
            return true;
        }
        if k == VK_F3 || k == VK_RETURN && self.searching {
            self.search(shift, false);
            return true;
        }
        if ctrl && k == VK_O {
            unsafe {
                PostMessageW(self.hwnd, WM_APP + 2, 0, 0);
            }
            return true;
        }
        if self.searching && unsafe { GetFocus() } == self.edit {
            if ctrl && k == VK_A {
                unsafe {
                    SendMessageW(self.edit, 0x00b1, 0, -1);
                }
                return true;
            }
            return false;
        }
        match k {
            VK_DOWN | VK_RIGHT => self.move_by(1),
            VK_UP | VK_LEFT => self.move_by(-1),
            VK_NEXT | VK_SPACE => self.move_by(self.lines as i32),
            VK_PRIOR => self.move_by(-(self.lines as i32)),
            VK_HOME => self.jump(0, 1),
            VK_END => self.jump(1, 1),
            VK_F5 => {
                if self.pic.is_none() {
                    if let Ok(m) = self.src.file.metadata() {
                        self.src.size = m.len()
                    }
                    if self.pos >= self.src.size {
                        self.bottom()
                    } else {
                        self.seek(self.pos)
                    }
                }
            }
            VK_E if !ctrl => self.last_error(),
            VK_L if !ctrl => self.set_follow(!self.follow),
            VK_H if self.pic.is_none() && self.job.is_none() => {
                self.src.mode = if self.src.mode != Mode::Hex {
                    Mode::Hex
                } else if self.original == Mode::Hex {
                    Mode::Utf8
                } else {
                    self.original
                };
                self.hit = None;
                self.layout()
            }
            VK_OEM_PLUS | VK_ADD | VK_OEM_MINUS | VK_SUBTRACT | VK_0 if ctrl => {
                self.zoom = if k == VK_0 {
                    0
                } else {
                    (self.zoom
                        + if k == VK_OEM_PLUS || k == VK_ADD {
                            2
                        } else {
                            -2
                        })
                    .clamp(-4, 12)
                };
                self.layout()
            }
            _ => return false,
        }
        true
    }
    fn click(&mut self, x: i32, y: i32) {
        if y >= self.h - self.d(62) && y <= self.h - self.d(32) {
            self.jump(x - self.d(24), self.w - self.d(48));
            return;
        }
        if y < self.d(62) {
            let right = self.w - x;
            if right <= self.d(100) {
                self.key(VK_O, true, false);
            } else if right < self.d(202) {
                if self.pic.is_some() {
                    self.move_by(1)
                } else {
                    self.search_box(!self.searching)
                }
            } else if right < self.d(302) {
                if self.pic.is_some() {
                    self.move_by(-1)
                } else {
                    self.set_follow(!self.follow)
                }
            }
        } else if self.searching && y < self.top() {
            let r = self.w - x;
            if r < self.d(76) {
                self.search_box(false)
            } else if r < self.d(315) {
                self.search(r > self.d(176), false)
            }
        } else {
            unsafe {
                SetFocus(self.hwnd);
            }
        }
    }
}
thread_local! {static STATE:RefCell<Option<App>>=const{RefCell::new(None)};}
fn access<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}

unsafe fn choose(owner: HWND) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let mut path = vec![0u16; 32768];
    let filter = wide("All files\0*.*\0");
    let mut desc = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrFilter: filter.as_ptr(),
        Flags: OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_DONTADDTORECENT,
        ..Default::default()
    };
    if GetOpenFileNameW(&mut desc) == 0 {
        return None;
    }
    let len = path.iter().position(|&x| x == 0)?;
    Some(std::ffi::OsString::from_wide(&path[..len]).into())
}
unsafe fn error(hwnd: HWND, s: &str) {
    MessageBoxW(
        hwnd,
        wide(s).as_ptr(),
        wide("Skimflare").as_ptr(),
        MB_OK | MB_ICONERROR,
    );
}
unsafe fn show(hwnd: HWND, path: PathBuf) {
    let path = match std::path::absolute(path) {
        Ok(p) => p,
        Err(e) => {
            error(hwnd, &e.to_string());
            return;
        }
    };
    let mut a = match App::new(path) {
        Ok(a) => a,
        Err(e) => {
            error(hwnd, &e.to_string());
            return;
        }
    };
    if let Some((old, font)) = access(|a| (a.edit, a.font)) {
        DestroyWindow(old);
        DeleteObject(font);
        KillTimer(hwnd, TIMER);
    }
    a.hwnd = hwnd;
    a.dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let title = wide(&format!("{}   ·   Skimflare", name(&a.path)));
    SetWindowTextW(hwnd, title.as_ptr());
    a.edit = CreateWindowExW(
        0,
        wide("EDIT").as_ptr(),
        null(),
        WS_CHILD | ES_AUTOHSCROLL as u32,
        0,
        0,
        0,
        0,
        hwnd,
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    SendMessageW(a.edit, 0xc5, 512, 0);
    a.font = paint::font(a.d(16), false, false);
    SendMessageW(a.edit, WM_SETFONT, a.font as usize, 1);
    a.layout();
    if media::supports(&a.path) {
        a.picture(0)
    }
    STATE.with(|s| *s.borrow_mut() = Some(a));
    SetFocus(hwnd);
}
unsafe extern "system" fn proc(hwnd: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_DESTROY => {
            STATE.with(|s| {
                if let Some(a) = s.borrow_mut().take() {
                    DeleteObject(a.font);
                }
            });
            PostQuitMessage(0);
        }
        WM_ERASEBKGND => return 1,
        WM_SIZE => {
            if w != SIZE_MINIMIZED as usize {
                access(|s| s.layout());
            }
        }
        WM_DPICHANGED => {
            access(|s| {
                s.dpi = (w & 65535) as i32;
                let old = s.font;
                s.font = paint::font(s.d(16), false, false);
                SendMessageW(s.edit, WM_SETFONT, s.font as usize, 1);
                DeleteObject(old);
            });
            let r = &*(l as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        WM_GETMINMAXINFO => {
            let min = &mut *(l as *mut MINMAXINFO);
            let dpi = GetDpiForWindow(hwnd).max(96) as i32;
            min.ptMinTrackSize = POINT {
                x: 590 * dpi / 96,
                y: 340 * dpi / 96,
            };
        }
        WM_PAINT => {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut p);
            access(|s| paint::draw(s, dc));
            EndPaint(hwnd, &p);
        }
        WM_PRINTCLIENT => {
            access(|s| paint::draw(s, w as HDC));
        }
        WM_MOUSEWHEEL => {
            access(|s| {
                let steps = wheel_steps(&mut s.wheel, (w >> 16) as i16 as i32);
                if steps != 0 {
                    s.move_by(-3 * steps)
                }
            });
        }
        WM_LBUTTONDOWN => {
            access(|s| s.click(l as i16 as i32, (l >> 16) as i16 as i32));
        }
        WM_TIMER if w == TIMER => {
            access(|s| {
                if s.follow {
                    s.refresh_tail()
                }
            });
        }
        DONE => {
            access(App::receive);
        }
        WM_DROPFILES => {
            use std::os::windows::ffi::OsStringExt;
            let drop = w as HDROP;
            let n = DragQueryFileW(drop, 0, null_mut(), 0);
            let mut path = vec![0u16; n as usize + 1];
            let got = DragQueryFileW(drop, 0, path.as_mut_ptr(), n + 1);
            DragFinish(drop);
            if got > 0 {
                show(
                    hwnd,
                    std::ffi::OsString::from_wide(&path[..got as usize]).into(),
                )
            }
        }
        _ if m == WM_APP + 2 => {
            if let Some(p) = choose(hwnd) {
                show(hwnd, p)
            }
        }
        _ => return DefWindowProcW(hwnd, m, w, l),
    }
    0
}
fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let Some(path) = std::env::args_os()
            .nth(1)
            .map(PathBuf::from)
            .or_else(|| choose(null_mut()))
        else {
            return;
        };
        let instance = GetModuleHandleW(null());
        let class = wide("Skimflare.Preview");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: LoadIconW(instance, 101usize as *const u16),
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let dpi = GetDpiForSystem() as i32;
        let mut work = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0);
        let width = (1060 * dpi / 96).min(work.right - work.left - 20);
        let height = (710 * dpi / 96).min(work.bottom - work.top - 20);
        let hwnd = CreateWindowExW(
            WS_EX_ACCEPTFILES,
            class.as_ptr(),
            wide("Skimflare").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            work.left + (work.right - work.left - width) / 2,
            work.top + (work.bottom - work.top - height) / 2,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&1i32 as *const i32).cast(),
            4,
        );
        show(hwnd, path);
        if access(|_| ()).is_none() {
            DestroyWindow(hwnd);
            return;
        }
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        let mut m = MSG::default();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            if m.message == WM_KEYDOWN
                && access(|s| {
                    s.key(
                        m.wParam as u16,
                        GetKeyState(VK_CONTROL as i32) < 0,
                        GetKeyState(VK_SHIFT as i32) < 0,
                    )
                }) == Some(true)
            {
                continue;
            }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}
