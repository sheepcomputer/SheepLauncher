use gpui::{App, ImageSource, RenderImage, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use sheep_engine::GameProcess;
use std::{
    collections::HashMap,
    os::windows::io::AsRawHandle,
    ptr::null_mut,
    sync::{Arc, Mutex},
    thread::{self, Thread},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{GetLastError, HWND, LPARAM, POINT, RECT, SetLastError, WAIT_TIMEOUT},
    Graphics::Gdi::*,
    System::Threading::{AttachThreadInput, GetCurrentThreadId, GetProcessId, WaitForSingleObject},
    UI::{
        Input::KeyboardAndMouse::{IsWindowEnabled, SetActiveWindow, SetFocus},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

const RETRY_LIMIT: Duration = Duration::from_secs(60);
const INITIAL_DISCOVERY: Duration = Duration::from_secs(300);
const STABLE: Duration = Duration::from_millis(200);
const PREVIEW_INTERVAL: Duration = Duration::from_millis(200);

pub(crate) struct PaneOcclusion {
    pub pid: u32,
    pub bounds: [f32; 4],
    pub pointer_only: bool,
}

pub(crate) struct GameWindows {
    host: HWND,
    scale: f32,
    games: HashMap<u32, Game>,
    activate: Option<u32>,
}

struct Game {
    state: Arc<Mutex<Client>>,
    worker: Thread,
    preview: Option<Arc<RenderImage>>,
    status: Option<bool>,
    generation: u64,
}

#[derive(Default)]
struct Client {
    stopped: bool,
    desired: Option<Placement>,
    focus: Option<u64>,
    focus_version: u64,
    generation: u64,
    hwnd: usize,
    visible: bool,
    standalone: bool,
    preview: Option<Arc<RenderImage>>,
    refresh: bool,
}

impl Client {
    fn clear_window(&mut self) {
        self.hwnd = 0;
        self.visible = false;
        self.preview = None;
        self.generation += 1;
    }

    fn complete_focus(&mut self, request: u64) {
        if self.focus == Some(request) {
            self.focus = None;
        }
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        self.state.lock().unwrap().stopped = true;
        self.worker.unpark();
    }
}

#[derive(Default)]
struct Retry {
    started: Option<Instant>,
    next: Option<Instant>,
}

impl Retry {
    fn pending(&self) -> bool {
        self.next.is_some()
    }

    fn due(&self, now: Instant) -> bool {
        self.next.is_some_and(|next| now >= next)
    }

    fn defer(&mut self, now: Instant) -> bool {
        if now.duration_since(*self.started.get_or_insert(now)) >= RETRY_LIMIT {
            return false;
        }
        self.next = Some(now + STABLE);
        true
    }
}

struct Embedded {
    hwnd: HWND,
    host: HWND,
    pid: u32,
    thread: u32,
    style: u32,
    extended: u32,
    original: RECT,
    placement: Option<Placement>,
}

#[derive(Clone, PartialEq)]
struct Placement {
    frame: [i32; 4],
    cutouts: Vec<[i32; 4]>,
    radius: i32,
    round_top: bool,
}

fn owner(hwnd: HWND) -> (u32, u32) {
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    (pid, thread)
}

fn game_class(hwnd: HWND) -> bool {
    let mut name = [0u16; 32];
    let count = unsafe { GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32) };
    count > 0
        && matches!(
            String::from_utf16_lossy(&name[..count as usize]).as_str(),
            "GLFW30" | "LWJGL"
        )
}

fn candidate(hwnd: HWND, pid: u32) -> bool {
    if owner(hwnd).0 != pid || !game_class(hwnd) {
        return false;
    }
    let mut rect = RECT::default();
    unsafe {
        IsWindowVisible(hwnd) != 0
            && IsIconic(hwnd) == 0
            && IsZoomed(hwnd) == 0
            && IsWindowEnabled(hwnd) != 0
            && GetWindow(hwnd, GW_OWNER).is_null()
            && GetParent(hwnd).is_null()
            && GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CHILD == 0
            && GetWindowLongW(hwnd, GWL_EXSTYLE) as u32
                & (WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED)
                == 0
            && GetClientRect(hwnd, &mut rect) != 0
            && rect.right >= 64
            && rect.bottom >= 64
    }
}

fn discover(pid: u32) -> Option<HWND> {
    struct Search {
        pid: u32,
        found: Option<HWND>,
    }
    unsafe extern "system" fn visit(hwnd: HWND, context: LPARAM) -> i32 {
        let search = unsafe { &mut *(context as *mut Search) };
        if candidate(hwnd, search.pid) {
            if search.found.is_some() {
                return 0;
            }
            search.found = Some(hwnd);
        }
        1
    }
    let mut search = Search { pid, found: None };
    (unsafe { EnumWindows(Some(visit), (&mut search as *mut Search) as LPARAM) } != 0)
        .then_some(search.found)
        .flatten()
}

fn set_style(hwnd: HWND, index: WINDOW_LONG_PTR_INDEX, style: u32) -> bool {
    unsafe {
        SetLastError(0);
        SetWindowLongW(hwnd, index, style as i32) != 0 || GetLastError() == 0
    }
}

fn responsive(hwnd: HWND) -> bool {
    unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_NULL,
            0,
            0,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            75,
            null_mut(),
        ) != 0
    }
}

impl Embedded {
    fn attach(hwnd: HWND, host: HWND, pid: u32) -> Option<Self> {
        if host.is_null() || owner(host).0 != std::process::id() || !candidate(hwnd, pid) {
            return None;
        }
        let mut original = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut original) } == 0 {
            return None;
        }
        let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
        let extended = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
        let child = (style & !(WS_POPUP | WS_OVERLAPPEDWINDOW)) | WS_CHILD | WS_CLIPSIBLINGS;
        let window = Self {
            hwnd,
            host,
            pid,
            thread: owner(hwnd).1,
            style,
            extended,
            original,
            placement: None,
        };
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
            let mut info = GUITHREADINFO {
                cbSize: size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            let worker = GetCurrentThreadId();
            if worker == window.thread && owner(host).1 == worker {
                if GetGUIThreadInfo(worker, &mut info) != 0 && info.hwndActive == hwnd {
                    SetActiveWindow(host);
                }
            } else if worker != window.thread
                && GetGUIThreadInfo(window.thread, &mut info) != 0
                && info.hwndActive == hwnd
            {
                let temporary = CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    windows_sys::w!("STATIC"),
                    null_mut(),
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                );
                if !temporary.is_null() {
                    if AttachThreadInput(worker, window.thread, 1) != 0 {
                        SetActiveWindow(temporary);
                        AttachThreadInput(worker, window.thread, 0);
                    }
                    DestroyWindow(temporary);
                }
            }
            if !window.current()
                || IsWindowVisible(hwnd) != 0
                || GetGUIThreadInfo(window.thread, &mut info) == 0
                || info.hwndActive == hwnd
                || (!info.hwndActive.is_null()
                    && game_class(info.hwndActive)
                    && owner(info.hwndActive).0 != owner(host).0)
            {
                eprintln!("Game window remained active during embedding.");
                return None;
            }
        }
        if !set_style(hwnd, GWL_STYLE, child & !WS_VISIBLE)
            || !set_style(hwnd, GWL_EXSTYLE, extended & !WS_EX_APPWINDOW)
        {
            return None;
        }
        unsafe {
            SetLastError(0);
            if SetParent(hwnd, host).is_null() && GetLastError() != 0 {
                return None;
            }
        }
        if !window.attached() {
            return None;
        }
        Some(window)
    }

    fn current(&self) -> bool {
        owner(self.hwnd) == (self.pid, self.thread) && game_class(self.hwnd)
    }

    fn attached(&self) -> bool {
        self.current() && unsafe { GetParent(self.hwnd) == self.host }
    }

    fn still_requested(&self, state: &Mutex<Client>, desired: Option<&Placement>) -> bool {
        if !self.attached() || owner(self.host).0 != std::process::id() {
            return false;
        }
        let client = state.lock().unwrap();
        !client.stopped && client.hwnd == self.hwnd as usize && client.desired.as_ref() == desired
    }

    fn focus_request_complete(&self, state: &Mutex<Client>, request: u64) -> bool {
        if !self.attached() || self.placement.is_none() {
            return false;
        }
        unsafe {
            let foreground = GetForegroundWindow();
            if foreground != self.host && foreground != self.hwnd {
                return true;
            }
            if IsWindowVisible(self.hwnd) == 0 {
                return false;
            }
            let current = GetCurrentThreadId();
            let mut message = MSG::default();
            PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE);
            let attach = current != self.thread;
            if attach && AttachThreadInput(current, self.thread, 1) == 0 {
                return false;
            }
            if self.still_requested(state, self.placement.as_ref())
                && GetForegroundWindow() == self.host
                && state.lock().unwrap().focus == Some(request)
            {
                SetFocus(self.hwnd);
            }
            if attach {
                AttachThreadInput(current, self.thread, 0);
            }
            let mut info = GUITHREADINFO {
                cbSize: size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            GetGUIThreadInfo(self.thread, &mut info) != 0 && info.hwndFocus == self.hwnd
        }
    }

    fn matches_layout(&self) -> bool {
        let visible = unsafe { GetWindowLongW(self.hwnd, GWL_STYLE) } as u32 & WS_VISIBLE != 0;
        let Some(placement) = &self.placement else {
            return !visible;
        };
        let mut rect = RECT::default();
        let mut origin = POINT::default();
        if !visible
            || unsafe { GetWindowRect(self.hwnd, &mut rect) } == 0
            || unsafe { ClientToScreen(self.host, &mut origin) } == 0
        {
            return false;
        }
        placement.frame
            == [
                rect.left - origin.x,
                rect.top - origin.y,
                rect.right - rect.left,
                rect.bottom - rect.top,
            ]
    }

    fn place(&mut self, placement: Option<Placement>, state: Option<&Mutex<Client>>) -> bool {
        if !self.attached() {
            return false;
        }
        if self.placement == placement && self.matches_layout() {
            return true;
        }
        let Some(next) = placement else {
            if unsafe {
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE
                        | SWP_NOZORDER
                        | SWP_NOMOVE
                        | SWP_NOSIZE
                        | SWP_HIDEWINDOW
                        | SWP_ASYNCWINDOWPOS,
                )
            } == 0
            {
                return false;
            }
            self.placement = None;
            return true;
        };
        let [x, y, width, height] = next.frame;
        if !clip(self.hwnd, &next) {
            return false;
        }
        if !self.attached() || state.is_some_and(|state| !self.still_requested(state, Some(&next)))
        {
            return true;
        }
        let flags = SWP_NOACTIVATE
            | SWP_NOZORDER
            | SWP_SHOWWINDOW
            | SWP_ASYNCWINDOWPOS
            | if self.placement.is_none() {
                SWP_FRAMECHANGED
            } else {
                0
            };
        if unsafe { SetWindowPos(self.hwnd, null_mut(), x, y, width, height, flags) } == 0 {
            return false;
        }
        self.placement = Some(next);
        true
    }
}

impl Drop for Embedded {
    fn drop(&mut self) {
        if !self.current() {
            return;
        }
        let parent = unsafe { GetParent(self.hwnd) };
        if !parent.is_null() && parent != self.host {
            return;
        }
        unsafe {
            if parent == self.host {
                SetLastError(0);
                if SetParent(self.hwnd, null_mut()).is_null() && GetLastError() != 0 {
                    ShowWindowAsync(self.hwnd, SW_SHOWNOACTIVATE);
                    return;
                }
            }
            SetWindowRgn(self.hwnd, null_mut(), 0);
        }
        set_style(self.hwnd, GWL_STYLE, self.style);
        set_style(self.hwnd, GWL_EXSTYLE, self.extended);
        let rect = self.original;
        unsafe {
            SetWindowPos(
                self.hwnd,
                null_mut(),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_FRAMECHANGED
                    | SWP_SHOWWINDOW
                    | SWP_NOACTIVATE
                    | SWP_NOZORDER
                    | SWP_ASYNCWINDOWPOS,
            );
        }
    }
}

fn clip(hwnd: HWND, placement: &Placement) -> bool {
    let [_, _, width, height] = placement.frame;
    let radius = placement.radius.min(width / 2).min(height / 2);
    unsafe {
        let region = if radius > 0 {
            CreateRoundRectRgn(
                0,
                if placement.round_top { 0 } else { -radius },
                width,
                height,
                radius * 2,
                radius * 2,
            )
        } else {
            CreateRectRgn(0, 0, width, height)
        };
        if region.is_null() {
            return false;
        }
        for &[left, top, right, bottom] in &placement.cutouts {
            let cutout = CreateRectRgn(left, top, right, bottom);
            if cutout.is_null() {
                DeleteObject(region);
                return false;
            }
            let result = CombineRgn(region, region, cutout, RGN_DIFF);
            DeleteObject(cutout);
            if result == ERROR {
                DeleteObject(region);
                return false;
            }
        }
        if SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
            return false;
        }
    }
    true
}

fn capture(hwnd: HWND) -> Option<Arc<RenderImage>> {
    let mut rect = RECT::default();
    unsafe {
        if GetClientRect(hwnd, &mut rect) == 0 || rect.right <= 0 || rect.bottom <= 0 {
            return None;
        }
        let scale = (480. / rect.right.max(rect.bottom) as f32).min(1.);
        let width = (rect.right as f32 * scale).round().max(1.) as i32;
        let height = (rect.bottom as f32 * scale).round().max(1.) as i32;
        let source = GetDC(hwnd);
        if source.is_null() {
            return None;
        }
        let buffer = CreateCompatibleDC(source);
        if buffer.is_null() {
            ReleaseDC(hwnd, source);
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = null_mut();
        let bitmap = CreateDIBSection(buffer, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
        let mut frame = None;
        if !bitmap.is_null() {
            let old = SelectObject(buffer, bitmap);
            if !old.is_null() {
                if StretchBlt(
                    buffer,
                    0,
                    0,
                    width,
                    height,
                    source,
                    0,
                    0,
                    rect.right,
                    rect.bottom,
                    SRCCOPY,
                ) != 0
                    && GdiFlush() != 0
                    && !pixels.is_null()
                {
                    let bytes = std::slice::from_raw_parts(
                        pixels.cast::<u8>(),
                        (width * height * 4) as usize,
                    );
                    let mut bytes = bytes.to_vec();
                    for pixel in bytes.chunks_exact_mut(4) {
                        pixel[3] = 255;
                    }
                    if bytes.chunks_exact(4).any(|pixel| pixel[..3] != [0, 0, 0]) {
                        frame = image::RgbaImage::from_raw(width as u32, height as u32, bytes);
                    }
                }
                SelectObject(buffer, old);
            }
            DeleteObject(bitmap);
        }
        DeleteDC(buffer);
        ReleaseDC(hwnd, source);
        frame.map(|image| Arc::new(RenderImage::new([image::Frame::new(image)])))
    }
}

const CLICKED_GAME: *const u16 = windows_sys::w!("Sheep.ClickedGame");

unsafe extern "system" fn game_click(
    host: HWND,
    message: u32,
    wp: usize,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> isize {
    unsafe {
        match message {
            WM_PARENTNOTIFY
                if matches!(
                    wp as u16 as u32,
                    WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN
                ) =>
            {
                let point = POINT {
                    x: lp as i16 as i32,
                    y: (lp >> 16) as i16 as i32,
                };
                let child =
                    ChildWindowFromPointEx(host, point, CWP_SKIPINVISIBLE | CWP_SKIPDISABLED);
                if !child.is_null() && child != host {
                    SetPropW(host, CLICKED_GAME, child);
                }
            }
            WM_HOTKEY if super::hotkeys::receive(host, wp as i32) => return 0,
            WM_ACTIVATE if wp as u16 == 0 => super::hotkeys::clear(host),
            WM_INPUTLANGCHANGE => super::hotkeys::clear(host),
            WM_NCDESTROY => {
                super::hotkeys::clear(host);
                RemovePropW(host, CLICKED_GAME);
                RemoveWindowSubclass(host, Some(game_click), id);
            }
            _ => {}
        }
        DefSubclassProc(host, message, wp, lp)
    }
}

fn prepare_host(host: HWND) -> HWND {
    if host.is_null() || owner(host).0 != std::process::id() {
        return null_mut();
    }
    let style = unsafe { GetWindowLongW(host, GWL_STYLE) } as u32;
    if style & WS_CLIPCHILDREN != 0 || set_style(host, GWL_STYLE, style | WS_CLIPCHILDREN) {
        if unsafe { SetWindowSubclass(host, Some(game_click), 1, 0) } != 0 {
            return host;
        }
        null_mut()
    } else {
        null_mut()
    }
}

impl GameWindows {
    pub(crate) fn new(window: &Window) -> Self {
        let host = match HasWindowHandle::window_handle(window)
            .ok()
            .map(|handle| handle.as_raw())
        {
            Some(RawWindowHandle::Win32(handle)) => prepare_host(handle.hwnd.get() as HWND),
            _ => null_mut(),
        };
        Self {
            host,
            scale: window.scale_factor(),
            games: HashMap::new(),
            activate: None,
        }
    }

    pub(crate) fn fit_first_game(
        &self,
        preferred: Option<[f32; 2]>,
        maximize: bool,
    ) -> Option<gpui::Size<gpui::Pixels>> {
        let host = self.host;
        if host.is_null() || self.scale <= 0.0 {
            return None;
        }
        unsafe {
            let mut client = RECT::default();
            if maximize {
                ShowWindow(host, SW_MAXIMIZE);
            } else {
                let [width, height] = preferred?;
                let mut monitor = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                let mut frame = RECT::default();
                if IsZoomed(host) != 0
                    || IsIconic(host) != 0
                    || GetMonitorInfoW(
                        MonitorFromWindow(host, MONITOR_DEFAULTTONEAREST),
                        &mut monitor,
                    ) == 0
                    || GetWindowRect(host, &mut frame) == 0
                    || GetClientRect(host, &mut client) == 0
                {
                    return None;
                }
                let work = monitor.rcWork;
                let w = ((width * self.scale).round() as i32)
                    .saturating_add(frame.right - frame.left - client.right)
                    .min(work.right - work.left);
                let h = ((height * self.scale).round() as i32)
                    .saturating_add(frame.bottom - frame.top - client.bottom)
                    .min(work.bottom - work.top);
                if w <= 0
                    || h <= 0
                    || SetWindowPos(
                        host,
                        null_mut(),
                        frame.left.clamp(work.left, work.right - w),
                        frame.top.clamp(work.top, work.bottom - h),
                        w,
                        h,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    ) == 0
                {
                    return None;
                }
            }
            if GetClientRect(host, &mut client) == 0 {
                return None;
            }
            Some(gpui::size(
                gpui::px(client.right as f32 / self.scale),
                gpui::px(client.bottom as f32 / self.scale),
            ))
        }
    }

    pub(crate) fn track(&mut self, pid: u32, process: Option<GameProcess>) {
        if let Some(process) = process
            && unsafe { GetProcessId(process.as_raw_handle()) } == pid
            && !self.host.is_null()
        {
            let state = Arc::new(Mutex::new(Client::default()));
            let host = self.host as usize;
            let shared = state.clone();
            match thread::Builder::new()
                .spawn(move || run_client(process, pid, host as HWND, shared))
            {
                Ok(worker) => {
                    self.games.insert(
                        pid,
                        Game {
                            state,
                            worker: worker.thread().clone(),
                            preview: None,
                            status: None,
                            generation: 0,
                        },
                    );
                }
                Err(error) => eprintln!("Game window tracking unavailable: {error}"),
            }
        } else {
            eprintln!("Game window tracking unavailable");
        }
    }

    pub(crate) fn forget(&mut self, pid: u32, cx: &mut App) {
        if let Some(mut game) = self.games.remove(&pid)
            && let Some(frame) = game.preview.take()
        {
            cx.drop_image(frame, None);
        }
        if self.activate == Some(pid) {
            self.activate = None;
        }
    }

    pub(crate) fn has_games(&self) -> bool {
        !self.games.is_empty()
    }

    pub(crate) fn status(&self, pid: u32) -> Option<bool> {
        self.games.get(&pid).map_or(Some(false), |game| game.status)
    }

    pub(crate) fn visible(&self, pid: u32) -> bool {
        self.games
            .get(&pid)
            .is_some_and(|game| game.state.lock().unwrap().visible)
    }

    pub(crate) fn activate(&mut self, pid: Option<u32>) {
        self.activate = pid;
        for game in self.games.values() {
            game.state.lock().unwrap().focus = None;
        }
        if pid.is_none() && unsafe { GetForegroundWindow() == self.host } {
            unsafe {
                SetFocus(self.host);
            }
        }
    }

    pub(crate) fn poll(&mut self, cx: &mut App) -> bool {
        let mut changed = false;
        let clicked = if self.host.is_null() {
            null_mut()
        } else {
            unsafe { RemovePropW(self.host, CLICKED_GAME) }
        };
        let mut activation = None;
        for (&pid, game) in &mut self.games {
            let mut client = game.state.lock().unwrap();
            let status = if client.standalone {
                Some(false)
            } else if client.hwnd != 0 {
                Some(true)
            } else {
                None
            };
            if status != game.status {
                game.status = status;
                changed = true;
            }
            if !clicked.is_null()
                && clicked as usize == client.hwnd
                && client.visible
                && unsafe { GetForegroundWindow() == self.host }
            {
                activation = Some(pid);
                changed = true;
            }
            let frame = client.preview.take();
            let generation = client.generation;
            drop(client);
            if generation != game.generation {
                game.generation = generation;
                if let Some(previous) = game.preview.take() {
                    cx.drop_image(previous, None);
                }
                changed = true;
            }
            if let Some(frame) = frame {
                if let Some(previous) = game.preview.replace(frame) {
                    cx.drop_image(previous, None);
                }
                changed = true;
            }
        }
        if activation.is_some() {
            self.activate(activation);
        }
        changed
    }

    pub(crate) fn hide(&mut self, _cx: &mut App) {
        for game in self.games.values() {
            game.request(None, false);
        }
    }

    pub(crate) fn layout(
        &mut self,
        window: &Window,
        panes: &[(u32, [f32; 4])],
        occlusions: &[PaneOcclusion],
        area: [f32; 2],
        insets: [f32; 4],
        radius: f32,
        round_top: bool,
        overlay: bool,
        _cx: &mut App,
    ) {
        self.scale = window.scale_factor();
        let [width, height] = area;
        let [left, top, _, _] = insets;
        let pixels = |value: f32| (value * self.scale).round() as i32;
        for (&pid, game) in &mut self.games {
            let placement = panes
                .iter()
                .find(|(id, _)| *id == pid && !overlay)
                .and_then(|(_, [x, y, w, h])| {
                    let x0 = pixels(left + 1. + x * width);
                    let y0 = pixels(top + y * height);
                    let x1 = pixels(left + 1. + (x + w) * width);
                    let y1 = pixels(top + (y + h) * height);
                    if x0 >= x1 || y0 >= y1 {
                        return None;
                    }
                    let cutouts = occlusions
                        .iter()
                        .filter(|cutout| cutout.pid == pid)
                        .map(|cutout| {
                            let [x, y, w, h] = cutout.bounds;
                            let margin = i32::from(cutout.pointer_only);
                            [
                                pixels(left + 1. + x * width) - x0 - margin,
                                pixels(top + y * height) - y0 - margin,
                                pixels(left + 1. + (x + w) * width) - x0 + margin,
                                pixels(top + (y + h) * height) - y0 + margin,
                            ]
                        })
                        .collect();
                    Some(Placement {
                        frame: [x0, y0, x1 - x0, y1 - y0],
                        cutouts,
                        radius: pixels(radius),
                        round_top,
                    })
                });
            let focus = self.activate == Some(pid) && placement.is_some();
            game.request(placement, focus);
            if focus {
                self.activate = None;
            }
        }
    }

    pub(crate) fn keyboard_command(
        &self,
        enabled: bool,
        bindings: &crate::keybindings::TabKeybindings,
    ) -> Option<(u32, crate::keybindings::TabCommand)> {
        super::hotkeys::poll(
            self.host,
            if enabled { self.focus_pid() } else { None },
            bindings,
        )
    }

    pub(crate) fn focus_pid(&self) -> Option<u32> {
        if unsafe { GetForegroundWindow() } != self.host {
            return None;
        }
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetGUIThreadInfo(0, &mut info) } == 0 {
            return None;
        }
        self.games.iter().find_map(|(&pid, game)| {
            let client = game.state.lock().unwrap();
            (client.visible && client.hwnd == info.hwndFocus as usize).then_some(pid)
        })
    }

    pub(crate) fn pointer(&self) -> Option<gpui::Point<gpui::Pixels>> {
        let mut point = POINT::default();
        unsafe {
            if GetForegroundWindow() != self.host
                || GetCursorPos(&mut point) == 0
                || ScreenToClient(self.host, &mut point) == 0
            {
                return None;
            }
        }
        Some(gpui::point(
            gpui::px(point.x as f32 / self.scale),
            gpui::px(point.y as f32 / self.scale),
        ))
    }

    pub(crate) fn cached_preview(&self, pid: u32) -> Option<ImageSource> {
        let game = self.games.get(&pid)?;
        if game.state.lock().unwrap().generation != game.generation {
            return None;
        }
        game.preview.clone().map(ImageSource::Render)
    }

    pub(crate) fn preview(&mut self, pid: u32, _cx: &mut App) -> Option<ImageSource> {
        let game = self.games.get(&pid)?;
        game.state.lock().unwrap().refresh = true;
        self.cached_preview(pid)
    }
}

impl Game {
    fn request(&self, desired: Option<Placement>, focus: bool) {
        let mut state = self.state.lock().unwrap();
        if state.desired != desired || focus {
            state.desired = desired;
            if state.desired.is_none() {
                state.focus = None;
            } else if focus {
                state.focus_version += 1;
                state.focus = Some(state.focus_version);
            }
            self.worker.unpark();
        }
    }
}

fn discovery_interval(elapsed: Duration) -> Duration {
    if elapsed < RETRY_LIMIT {
        STABLE
    } else {
        Duration::from_secs(1)
    }
}

fn run_client(process: GameProcess, pid: u32, host: HWND, state: Arc<Mutex<Client>>) {
    let mut started = Instant::now();
    let mut discovery_limit = INITIAL_DISCOVERY;
    let mut candidate = None;
    let mut embedded: Option<Embedded> = None;
    let mut retry = Retry::default();
    let mut focus_retry = Retry::default();
    let mut last_focus = None;
    let mut next_preview = started;
    loop {
        if state.lock().unwrap().stopped
            || unsafe { WaitForSingleObject(process.as_raw_handle(), 0) } != WAIT_TIMEOUT
            || owner(host).0 != std::process::id()
        {
            break;
        }
        let now = Instant::now();
        if embedded.as_ref().is_some_and(|window| !window.attached()) {
            state.lock().unwrap().clear_window();
            embedded = None;
            started = now;
            discovery_limit = RETRY_LIMIT;
            next_preview = now;
            retry = Retry::default();
            focus_retry = Retry::default();
        }
        if embedded.is_none() {
            if now.duration_since(started) >= discovery_limit {
                break;
            }
            let Some(hwnd) = discover(pid) else {
                candidate = None;
                thread::park_timeout(discovery_interval(now.duration_since(started)));
                continue;
            };
            let (previous, since) = candidate.get_or_insert((hwnd, now));
            if *previous != hwnd {
                candidate = Some((hwnd, now));
            } else if now.duration_since(*since) >= STABLE && responsive(hwnd) {
                if state.lock().unwrap().stopped
                    || unsafe { WaitForSingleObject(process.as_raw_handle(), 0) } != WAIT_TIMEOUT
                {
                    break;
                }
                embedded = Embedded::attach(hwnd, host, pid);
                if embedded.is_none() {
                    break;
                }
                state.lock().unwrap().hwnd = hwnd as usize;
                candidate = None;
                continue;
            }
            thread::park_timeout(STABLE);
            continue;
        }
        let window = embedded.as_mut().unwrap();
        let (desired, focus, refresh) = {
            let mut client = state.lock().unwrap();
            let refresh = client.refresh && now >= next_preview;
            if refresh {
                client.refresh = false;
            }
            (client.desired.clone(), client.focus, refresh)
        };
        if focus != last_focus {
            last_focus = focus;
            focus_retry = Retry::default();
        }
        let moving = window.placement != desired || !window.matches_layout();
        if !moving {
            state.lock().unwrap().visible = desired.is_some();
            retry = Retry::default();
        }
        let hiding = desired.is_none() && window.placement.is_some();
        if !moving && (desired.is_none() || (focus.is_none() && !refresh)) {
            thread::park_timeout(STABLE);
            continue;
        }
        if moving && !hiding && retry.pending() && !retry.due(now) {
            thread::park_timeout(STABLE);
            continue;
        }
        let ready = responsive(window.hwnd);
        if !window.still_requested(&state, desired.as_ref()) {
            continue;
        }
        if !ready && !hiding {
            if let Some(request) = focus
                && !moving
                && !focus_retry.defer(now)
            {
                state.lock().unwrap().complete_focus(request);
                focus_retry = Retry::default();
            }
            if moving && !retry.defer(now) {
                break;
            }
            thread::park_timeout(STABLE);
            continue;
        }
        if window.placement != desired {
            retry = Retry::default();
        }
        if ready
            && (hiding || refresh || (moving && now >= next_preview))
            && window.placement.is_some()
            && window.attached()
        {
            next_preview = now + PREVIEW_INTERVAL;
            let frame = capture(window.hwnd);
            if !window.still_requested(&state, desired.as_ref()) {
                continue;
            }
            if let Some(frame) = frame {
                state.lock().unwrap().preview = Some(frame);
            }
        }
        if moving && !window.place(desired.clone(), Some(&state)) {
            break;
        }
        if !window.still_requested(&state, desired.as_ref()) {
            continue;
        }
        let matched = window.matches_layout();
        if moving && !matched && !retry.defer(now) {
            break;
        }
        let visible = window.placement.is_some() && matched;
        state.lock().unwrap().visible = visible;
        if let Some(request) = focus
            && visible
            && (!focus_retry.pending() || focus_retry.due(now))
            && (window.focus_request_complete(&state, request) || !focus_retry.defer(now))
        {
            state.lock().unwrap().complete_focus(request);
            focus_retry = Retry::default();
        }
        thread::park_timeout(if moving {
            Duration::from_millis(50)
        } else {
            STABLE
        });
    }
    let mut client = state.lock().unwrap();
    client.clear_window();
    client.standalone = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::{Win32::System::LibraryLoader::GetModuleHandleW, w};

    #[test]
    fn windows_game_slow_start_reduces_polling_before_fallback() {
        assert_eq!(discovery_interval(Duration::ZERO), STABLE);
        let slow = Duration::from_secs(150);
        assert!(slow < INITIAL_DISCOVERY);
        assert_eq!(discovery_interval(slow), Duration::from_secs(1));
        assert_eq!(RETRY_LIMIT, Duration::from_secs(60));
    }

    #[test]
    fn windows_game_retry_is_bounded() {
        let mut retry = Retry::default();
        let start = Instant::now();
        assert!(!retry.due(start));
        assert!(retry.defer(start));
        assert!(!retry.due(start));
        assert!(retry.due(start + STABLE));
        assert!(retry.defer(start + STABLE));
        assert!(!retry.due(start + STABLE));
        assert!(!retry.defer(start + RETRY_LIMIT));
    }

    #[test]
    fn windows_game_latest_layout_and_focus_are_per_client() {
        let game = || Game {
            state: Arc::new(Mutex::new(Client::default())),
            worker: thread::current(),
            preview: None,
            status: None,
            generation: 0,
        };
        let first = game();
        let second = game();
        let placement = |x| Placement {
            frame: [x, 10, 200, 100],
            cutouts: vec![[0, 0, 10, 5]],
            radius: 4,
            round_top: false,
        };
        first.request(Some(placement(0)), true);
        let stale = first.state.lock().unwrap().focus.unwrap();
        first.request(Some(placement(0)), true);
        {
            let mut client = first.state.lock().unwrap();
            client.complete_focus(stale);
            assert_ne!(client.focus, Some(stale));
            assert!(client.focus.is_some());
        }
        second.request(Some(placement(200)), false);
        first.request(Some(placement(80)), false);
        first.request(None, false);
        first.request(Some(placement(10)), false);
        let first = first.state.lock().unwrap();
        let second = second.state.lock().unwrap();
        assert!(first.desired == Some(placement(10)));
        assert!(second.desired == Some(placement(200)));
        assert!(first.focus.is_none() && second.focus.is_none());
    }

    #[test]
    fn windows_game_recreated_window_invalidates_old_preview() {
        let mut client = Client::default();
        let generation = client.generation;
        client.hwnd = 1;
        client.visible = true;
        client.preview = Some(Arc::new(RenderImage::new([image::Frame::new(
            image::RgbaImage::new(1, 1),
        )])));
        client.clear_window();
        client.hwnd = 1;
        assert_ne!(client.generation, generation);
        assert!(client.preview.is_none());
        assert!(!client.visible);
    }

    #[test]
    fn windows_game_delayed_renderer_recovers_independently() {
        use std::sync::mpsc;
        let (created, window) = mpsc::channel();
        let (resume, wait) = mpsc::channel();
        let (pumping, ready) = mpsc::channel();
        let worker = thread::spawn(move || unsafe {
            let hwnd = CreateWindowExW(
                0,
                w!("STATIC"),
                w!("Delayed renderer"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                320,
                240,
                null_mut(),
                null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            );
            assert!(!hwnd.is_null());
            created.send(hwnd as usize).unwrap();
            if wait.recv_timeout(Duration::from_secs(5)).is_ok() {
                pumping.send(()).unwrap();
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&msg);
                }
            }
            DestroyWindow(hwnd);
        });
        let delayed = window.recv_timeout(Duration::from_secs(5)).unwrap() as HWND;
        unsafe {
            let sibling = CreateWindowExW(
                0,
                w!("STATIC"),
                w!("Responsive renderer"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                320,
                240,
                null_mut(),
                null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            );
            assert!(!sibling.is_null());
            assert!(!responsive(delayed));
            assert!(responsive(sibling));
            resume.send(()).unwrap();
            ready.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(responsive(delayed));
            assert!(responsive(sibling));
            DestroyWindow(sibling);
            assert_ne!(PostThreadMessageW(owner(delayed).1, WM_QUIT, 0, 0), 0);
        }
        worker.join().unwrap();
    }

    #[test]
    fn windows_game_attach_preview_and_restore() {
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let class = WNDCLASSW {
                hInstance: instance,
                lpszClassName: w!("GLFW30"),
                lpfnWndProc: Some(DefWindowProcW),
                ..Default::default()
            };
            assert_ne!(RegisterClassW(&class), 0);
            let host = CreateWindowExW(
                0,
                w!("STATIC"),
                w!("Sheep fixture"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                40,
                40,
                600,
                500,
                null_mut(),
                null_mut(),
                instance,
                std::ptr::null(),
            );
            assert!(!host.is_null());
            let before = GetWindowLongW(host, GWL_STYLE) as u32;
            assert_eq!(prepare_host(host), host);
            assert_eq!(
                GetWindowLongW(host, GWL_STYLE) as u32,
                before | WS_CLIPCHILDREN
            );
            assert_eq!(prepare_host(host), host);
            let windows = GameWindows {
                host,
                scale: 1.,
                games: HashMap::new(),
                activate: None,
            };
            let preferred = windows.fit_first_game(Some([500., 360.]), false).unwrap();
            assert_eq!(preferred, gpui::size(gpui::px(500.), gpui::px(360.)));
            assert!(windows.fit_first_game(None, true).is_some());
            assert_ne!(IsZoomed(host), 0);
            ShowWindow(host, SW_RESTORE);
            let game = CreateWindowExW(
                0,
                class.lpszClassName,
                w!("Synthetic game"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                60,
                60,
                400,
                320,
                null_mut(),
                null_mut(),
                instance,
                std::ptr::null(),
            );
            assert!(!host.is_null() && !game.is_null());
            let pid = std::process::id();
            assert!(!candidate(host, pid));
            assert!(!candidate(game, pid.wrapping_add(1)));
            assert_eq!(discover(pid), Some(game));
            let sibling = CreateWindowExW(
                0,
                class.lpszClassName,
                w!("Second synthetic game"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                80,
                80,
                400,
                320,
                null_mut(),
                null_mut(),
                instance,
                std::ptr::null(),
            );
            assert!(!sibling.is_null());
            assert_eq!(discover(pid), None);
            let mut other = Embedded::attach(sibling, host, pid).unwrap();
            assert_eq!(discover(pid), Some(game));
            let original_style = GetWindowLongW(game, GWL_STYLE);
            let original_ex = GetWindowLongW(game, GWL_EXSTYLE);
            let mut original = RECT::default();
            assert_ne!(GetWindowRect(game, &mut original), 0);
            let mut child = Embedded::attach(game, host, pid).unwrap();
            assert_eq!(GetParent(game), host);
            assert!(child.place(None, None));
            assert_eq!(IsWindowVisible(game), 0);
            assert!(child.place(
                Some(Placement {
                    frame: [18, 46, 280, 160],
                    cutouts: Vec::new(),
                    radius: 0,
                    round_top: false,
                }),
                None
            ));
            assert_ne!(IsWindowVisible(game), 0);
            assert!(other.place(
                Some(Placement {
                    frame: [304, 46, 150, 160],
                    cutouts: Vec::new(),
                    radius: 0,
                    round_top: false,
                }),
                None
            ));
            assert!(other.matches_layout());
            assert!(child.matches_layout());
            SendMessageW(
                host,
                WM_PARENTNOTIFY,
                WM_LBUTTONDOWN as usize,
                (80 << 16) | 320,
            );
            assert_eq!(RemovePropW(host, CLICKED_GAME), sibling);
            let mut client = RECT::default();
            assert_ne!(GetClientRect(game, &mut client), 0);
            assert_eq!((client.right, client.bottom), (280, 160));
            SendMessageW(
                host,
                WM_PARENTNOTIFY,
                WM_LBUTTONDOWN as usize,
                (80 << 16) | 40,
            );
            assert_eq!(RemovePropW(host, CLICKED_GAME), game);
            let dc = GetDC(game);
            assert!(!dc.is_null());
            let brush = CreateSolidBrush(0x00332211);
            assert_ne!(FillRect(dc, &client, brush), 0);
            DeleteObject(brush);
            ReleaseDC(game, dc);
            let image = capture(game).expect("the visible game has a preview");
            let bytes = image.as_bytes(0).unwrap();
            assert!(
                bytes
                    .chunks_exact(4)
                    .any(|pixel| pixel == [0x33, 0x22, 0x11, 0xff])
            );
            assert!(child.place(
                Some(Placement {
                    frame: [20, 40, 290, 190],
                    cutouts: vec![[0, 0, 50, 20]],
                    radius: 0,
                    round_top: false,
                }),
                None
            ));
            let region = CreateRectRgn(0, 0, 0, 0);
            assert_ne!(GetWindowRgn(game, region), ERROR);
            assert_eq!(PtInRegion(region, 10, 10), 0);
            assert_ne!(PtInRegion(region, 70, 70), 0);
            DeleteObject(region);
            assert!(child.place(None, None));
            assert_eq!(IsWindowVisible(game), 0);
            assert!(other.matches_layout());
            assert_ne!(IsWindowVisible(sibling), 0);
            drop(child);
            assert!(other.matches_layout());
            drop(other);
            assert!(GetParent(sibling).is_null());
            DestroyWindow(sibling);
            assert!(GetParent(game).is_null());
            assert_eq!(GetWindowLongW(game, GWL_STYLE), original_style);
            assert_eq!(GetWindowLongW(game, GWL_EXSTYLE), original_ex);
            let mut restored = RECT::default();
            assert_ne!(GetWindowRect(game, &mut restored), 0);
            assert_eq!(
                (restored.left, restored.top, restored.right, restored.bottom),
                (original.left, original.top, original.right, original.bottom)
            );
            assert_ne!(IsWindowVisible(game), 0);
            DestroyWindow(game);
            DestroyWindow(host);
            UnregisterClassW(class.lpszClassName, instance);
        }
    }
}
