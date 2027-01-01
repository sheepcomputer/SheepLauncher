use gpui::{App, ImageSource, RenderImage, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use sheep_engine::GameProcess;
use std::{
    collections::HashMap,
    os::windows::io::AsRawHandle,
    ptr::null_mut,
    sync::Arc,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{GetLastError, HWND, LPARAM, POINT, RECT, SetLastError, WAIT_TIMEOUT},
    Graphics::Gdi::*,
    System::Threading::{AttachThreadInput, GetCurrentThreadId, GetProcessId, WaitForSingleObject},
    UI::{
        Input::KeyboardAndMouse::{IsWindowEnabled, SetFocus},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

const DISCOVERY: Duration = Duration::from_secs(60);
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
    process: GameProcess,
    started: Instant,
    candidate: Option<(HWND, Instant)>,
    window: Option<Embedded>,
    standalone: bool,
    preview: Option<Arc<RenderImage>>,
    next_preview: Instant,
}

#[derive(Default)]
struct Retry {
    started: Option<Instant>,
    next: Option<Instant>,
}

impl Retry {
    fn due(&self, now: Instant) -> bool {
        self.next.is_some_and(|next| now >= next)
    }

    fn defer(&mut self, now: Instant) -> bool {
        if now.duration_since(*self.started.get_or_insert(now)) >= DISCOVERY {
            return false;
        }
        self.next = Some(now + STABLE);
        true
    }
}

struct Embedded {
    retry: Retry,
    focus_retry: Retry,
    hwnd: HWND,
    host: HWND,
    pid: u32,
    thread: u32,
    style: u32,
    extended: u32,
    original: RECT,
    placement: Option<Placement>,
}

#[derive(PartialEq)]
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
        // EnumWindows is synchronous and owns this exclusive borrow during the callback.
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
            retry: Retry::default(),
            focus_retry: Retry::default(),
        };
        // Start hidden even if an overlay is open at the instant of attachment.
        if unsafe {
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_HIDEWINDOW | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOMOVE | SWP_NOSIZE,
            )
        } == 0
        {
            return None;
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

    fn focus_request_complete(&self) -> bool {
        if !self.attached() || self.placement.is_none() {
            return false;
        }
        unsafe {
            let foreground = GetForegroundWindow();
            if foreground != self.host && foreground != self.hwnd {
                // Cancel the request when the user has moved to another app.
                return true;
            }
            if IsWindowVisible(self.hwnd) == 0 {
                return false;
            }
            let current = GetCurrentThreadId();
            if current == self.thread {
                SetFocus(self.hwnd);
            } else if AttachThreadInput(current, self.thread, 1) != 0 {
                SetFocus(self.hwnd);
                AttachThreadInput(current, self.thread, 0);
            }
            let mut info = GUITHREADINFO {
                cbSize: size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            GetGUIThreadInfo(self.thread, &mut info) != 0 && info.hwndFocus == self.hwnd
        }
    }

    fn place(&mut self, placement: Option<Placement>) -> bool {
        if !self.attached() {
            return false;
        }
        if self.placement == placement {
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
        // SetWindowRgn takes ownership only on success.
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
                    // A top-down 32-bit DIB is tightly packed BGRA, the format GPUI expects.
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

// GLFW handles clicks without necessarily taking keyboard focus as a child.
// Defer focus to the normal poll so we never call back into the Java thread
// from a synchronous parent notification.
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
            WM_NCDESTROY => {
                RemovePropW(host, CLICKED_GAME);
                RemoveWindowSubclass(host, Some(game_click), id);
            }
            _ => {}
        }
        DefSubclassProc(host, message, wp, lp)
    }
}

// Keep the launcher swap chain from painting over the native GLFW client.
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

    // Only the first game can request a different outer window size. Keep a
    // multi-pane workspace stable and constrain the frame to the monitor.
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
            let now = Instant::now();
            self.games.insert(
                pid,
                Game {
                    process,
                    started: now,
                    candidate: None,
                    window: None,
                    standalone: false,
                    preview: None,
                    next_preview: now,
                },
            );
        } else {
            eprintln!("Game window tracking unavailable");
        }
    }

    pub(crate) fn forget(&mut self, pid: u32, cx: &mut App) {
        if let Some(game) = self.games.remove(&pid)
            && let Some(frame) = game.preview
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
        match self.games.get(&pid) {
            None => Some(false),
            Some(game) if game.standalone => Some(false),
            Some(game) => game.window.as_ref().map(|_| true),
        }
    }

    pub(crate) fn visible(&self, pid: u32) -> bool {
        self.games
            .get(&pid)
            .and_then(|game| game.window.as_ref())
            .is_some_and(|window| window.placement.is_some())
    }

    pub(crate) fn activate(&mut self, pid: Option<u32>) {
        self.activate = pid;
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
        let now = Instant::now();
        for (&pid, game) in &mut self.games {
            if game.standalone {
                continue;
            }
            if unsafe { WaitForSingleObject(game.process.as_raw_handle(), 0) } != WAIT_TIMEOUT {
                game.window = None;
                game.standalone = true;
                changed = true;
                continue;
            }
            if let Some(window) = &game.window {
                if window.attached() {
                    if clicked == window.hwnd
                        && window.placement.is_some()
                        && unsafe { GetForegroundWindow() == self.host }
                    {
                        self.activate = Some(pid);
                        changed = true;
                    }
                    changed |= window.retry.due(now) || window.focus_retry.due(now);
                    continue;
                }
                game.window = None;
                game.started = now;
                game.candidate = None;
                if let Some(frame) = game.preview.take() {
                    cx.drop_image(frame, None);
                }
                changed = true;
            }
            if now.duration_since(game.started) >= DISCOVERY {
                eprintln!("Game window discovery timed out");
                game.standalone = true;
                changed = true;
                continue;
            }
            let Some(hwnd) = discover(pid) else {
                game.candidate = None;
                continue;
            };
            if let Some((previous, since)) = game.candidate
                && previous == hwnd
            {
                if now.duration_since(since) < STABLE {
                    continue;
                }
                // GLFW can show its window before the render thread starts
                // pumping messages. Retry only before mutating the window.
                if !responsive(hwnd) {
                    game.candidate = Some((hwnd, now));
                    continue;
                }
                game.window = Embedded::attach(hwnd, self.host, pid);
                if game.window.is_none() {
                    eprintln!("Game window attachment failed");
                }
                game.standalone = game.window.is_none();
                game.candidate = None;
                changed = true;
            } else {
                game.candidate = Some((hwnd, now));
            }
        }
        changed
    }

    pub(crate) fn hide(&mut self, cx: &mut App) {
        for game in self.games.values_mut() {
            game.refresh_preview(cx, true);
            if let Some(window) = &mut game.window {
                window.retry = Retry::default();
                window.focus_retry = Retry::default();
                if !window.place(None) {
                    game.window = None;
                    game.standalone = true;
                }
            }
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
        cx: &mut App,
    ) {
        self.scale = window.scale_factor();
        let [width, height] = area;
        let [left, top, _, _] = insets;
        let pixels = |value: f32| (value * self.scale).round() as i32;
        for (&pid, game) in &mut self.games {
            let Some(native) = &mut game.window else {
                continue;
            };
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
            if placement.is_none() && native.placement.is_some() && native.attached() {
                game.refresh_preview(cx, true);
            }
            let Some(native) = &mut game.window else {
                continue;
            };
            // Recompute the desired layout on each retry. Never replay a stale
            // resize or focus request after a tab switch. Hide asynchronously
            // even when the renderer is busy so overlays remain accessible.
            let focus = self.activate == Some(pid);
            if !focus || placement.is_none() {
                native.focus_retry = Retry::default();
            }
            let try_focus = focus
                && (native.focus_retry.next.is_none() || native.focus_retry.due(Instant::now()));
            let moving = native.placement != placement;
            if placement.is_some() && moving {
                let now = Instant::now();
                if native.retry.next.is_some() && !native.retry.due(now) {
                    continue;
                }
                if !responsive(native.hwnd) {
                    if native.retry.defer(now) {
                        continue;
                    }
                    eprintln!("Game window placement timed out");
                    game.window = None;
                    game.standalone = true;
                    continue;
                }
            }
            native.retry = Retry::default();
            if !native.place(placement) {
                eprintln!("Game window placement failed");
                game.window = None;
                game.standalone = true;
            } else if try_focus && native.placement.is_some() {
                // Focus alone must never detach a healthy, already placed game.
                let ready = moving || responsive(native.hwnd);
                if !(ready && native.focus_request_complete())
                    && native.focus_retry.defer(Instant::now())
                {
                    continue;
                }
                native.focus_retry = Retry::default();
                self.activate = None;
            }
        }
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
            let window = game.window.as_ref()?;
            (window.hwnd == info.hwndFocus && window.attached()).then_some(pid)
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
        self.games
            .get(&pid)?
            .preview
            .clone()
            .map(ImageSource::Render)
    }

    pub(crate) fn preview(&mut self, pid: u32, cx: &mut App) -> Option<ImageSource> {
        let game = self.games.get_mut(&pid)?;
        game.refresh_preview(cx, false);
        game.preview.clone().map(ImageSource::Render)
    }
}

impl Game {
    fn refresh_preview(&mut self, cx: &mut App, force: bool) {
        let now = Instant::now();
        if !force && now < self.next_preview {
            return;
        }
        let Some(window) = &self.window else { return };
        if window.placement.is_none() || !window.attached() {
            return;
        }
        self.next_preview = now + PREVIEW_INTERVAL;
        if let Some(frame) = capture(window.hwnd)
            && let Some(previous) = self.preview.replace(frame)
        {
            cx.drop_image(previous, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::{Win32::System::LibraryLoader::GetModuleHandleW, w};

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
        assert!(!retry.defer(start + DISCOVERY));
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
            let original_style = GetWindowLongW(game, GWL_STYLE);
            let original_ex = GetWindowLongW(game, GWL_EXSTYLE);
            let mut original = RECT::default();
            assert_ne!(GetWindowRect(game, &mut original), 0);
            let mut child = Embedded::attach(game, host, pid).unwrap();
            assert_eq!(GetParent(game), host);
            assert!(child.place(None));
            assert_eq!(IsWindowVisible(game), 0);
            assert!(child.place(Some(Placement {
                frame: [18, 46, 280, 160],
                cutouts: Vec::new(),
                radius: 0,
                round_top: false,
            })));
            assert_ne!(IsWindowVisible(game), 0);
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
            assert!(child.place(Some(Placement {
                frame: [20, 40, 290, 190],
                cutouts: vec![[0, 0, 50, 20]],
                radius: 0,
                round_top: false,
            })));
            let region = CreateRectRgn(0, 0, 0, 0);
            assert_ne!(GetWindowRgn(game, region), ERROR);
            assert_eq!(PtInRegion(region, 10, 10), 0);
            assert_ne!(PtInRegion(region, 70, 70), 0);
            DeleteObject(region);
            assert!(child.place(None));
            assert_eq!(IsWindowVisible(game), 0);
            drop(child);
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
