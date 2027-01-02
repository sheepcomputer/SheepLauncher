use std::{
    ptr::null_mut,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    Microsoft::Web::WebView2::Win32::*, NavigationCompletedEventHandler,
    WebMessageReceivedEventHandler, take_pwstr,
};
use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
    },
    core::{HSTRING, PCWSTR, PWSTR},
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn pump() {
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
fn receive<T>(rx: &Receiver<T>, seconds: u64, signal: &async_channel::Receiver<()>) -> Option<T> {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < deadline && !signal.is_closed() {
        pump();
        match rx.recv_timeout(Duration::from_millis(5)) {
            Ok(value) => return Some(value),
            Err(mpsc::RecvTimeoutError::Disconnected) => return None,
            _ => {}
        }
    }
    None
}

struct Host(HWND);
impl Drop for Host {
    fn drop(&mut self) {
        unsafe {
            if !self.0.0.is_null() {
                DestroyWindow(self.0.0);
            }
            CoUninitialize();
        }
    }
}
struct Controller(ICoreWebView2Controller);
impl Drop for Controller {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Close();
        }
    }
}

pub(super) struct Renderer {
    messages: Receiver<String>,
    web: ICoreWebView2,
    _controller: Controller,
    _host: Host,
}

impl Renderer {
    pub(super) fn start(html: &str, signal: &async_channel::Receiver<()>) -> Option<Self> {
        let data = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("SheepLauncher")
            .join("BackgroundWebView");
        let data = HSTRING::from(data.as_path());
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
            let host = Host(HWND(CreateWindowExW(
                WS_EX_TOOLWINDOW,
                windows_sys::w!("STATIC"),
                null_mut(),
                WS_POPUP,
                0,
                0,
                960,
                540,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )));
            if host.0.0.is_null() {
                return None;
            }
            let (tx, rx) = mpsc::channel();
            let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
                move |status, environment| {
                    let _ = tx.send(status.ok().and(environment));
                    Ok(())
                },
            ));
            CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &data, None, &handler).ok()?;
            let environment = receive(&rx, 15, signal)??;
            let (tx, rx) = mpsc::channel();
            let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                move |status, controller| {
                    let _ = tx.send(status.ok().and(controller));
                    Ok(())
                },
            ));
            environment
                .CreateCoreWebView2Controller(host.0, &handler)
                .ok()?;
            let controller = Controller(receive(&rx, 15, signal)??);
            controller
                .0
                .SetBounds(RECT {
                    left: 0,
                    top: 0,
                    right: 960,
                    bottom: 540,
                })
                .ok()?;
            controller.0.SetIsVisible(true).ok()?;
            let web = controller.0.CoreWebView2().ok()?;
            let settings = web.Settings().ok()?;
            settings.SetAreDevToolsEnabled(false).ok()?;
            settings.SetAreDefaultContextMenusEnabled(false).ok()?;
            let mut token = 0;
            let (tx, messages) = mpsc::channel();
            web.add_WebMessageReceived(
                &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut text = PWSTR::null();
                        if args.TryGetWebMessageAsString(&mut text).is_ok() {
                            let _ = tx.send(take_pwstr(text));
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )
            .ok()?;
            let (tx, rx) = mpsc::channel();
            web.add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                    let mut ok = windows::core::BOOL::default();
                    let loaded =
                        args.is_some_and(|args| args.IsSuccess(&mut ok).is_ok() && ok.as_bool());
                    let _ = tx.send(loaded);
                    Ok(())
                })),
                &mut token,
            )
            .ok()?;
            let page = html.replace(
                "window.webkit.messageHandlers.background.postMessage",
                "window.chrome.webview.postMessage",
            ) + "<script>window.chrome.webview.addEventListener('message', event => window.drawBackground(event.data));</script>";
            web.NavigateToString(&HSTRING::from(page.as_str())).ok()?;
            if !receive(&rx, 10, signal)? {
                return None;
            }
            web.remove_NavigationCompleted(token).ok()?;
            Some(Self {
                messages,
                web,
                _controller: controller,
                _host: host,
            })
        }
    }

    pub(super) fn draw(
        &self,
        request: &serde_json::Value,
        signal: &async_channel::Receiver<()>,
    ) -> Option<String> {
        let input = HSTRING::from(request.to_string());
        unsafe {
            self.web.PostWebMessageAsJson(&input).ok()?;
        }
        let response = receive(&self.messages, 8, signal)?;
        let frame: serde_json::Value = serde_json::from_str(&response).ok()?;
        (frame["id"] == request["id"]).then_some(response)
    }
    pub(super) fn idle(&self) {
        pump();
    }
}
