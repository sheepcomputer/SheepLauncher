use core_foundation::{
    array::{CFArray, CFArrayRef},
    base::{CFRetain, CFType, TCFType},
    dictionary::{CFDictionary, CFDictionaryRef},
    error::CFErrorRef,
    number::CFNumber,
    runloop::{CFRunLoop, CFRunLoopSource, CFRunLoopSourceInvalidate, CFRunLoopSourceRef},
    string::{CFString, CFStringRef},
    url::{CFURL, CFURLCreateWithString, CFURLRef},
};
use core_foundation_sys::stream::CFStreamClientContext;
use std::{
    ffi::c_void,
    ptr,
    sync::{Arc, OnceLock},
    time::Duration,
};
use ureq::{
    Body, Error, Proxy, ProxyProtocol, RequestExt, SendBody,
    http::{Request, Response},
    middleware::MiddlewareNext,
};

type Entry = CFDictionary<CFType, CFType>;
type Routes = CFArray<Entry>;
type Route = Result<Option<Proxy>, ()>;
type Completion = OnceLock<Route>;
type Callback = extern "C" fn(*mut c_void, CFArrayRef, CFErrorRef);

#[link(name = "CFNetwork", kind = "framework")]
unsafe extern "C" {
    fn CFNetworkCopySystemProxySettings() -> CFDictionaryRef;
    fn CFNetworkCopyProxiesForURL(url: CFURLRef, settings: CFDictionaryRef) -> CFArrayRef;
    fn CFNetworkExecuteProxyAutoConfigurationURL(
        pac: CFURLRef,
        target: CFURLRef,
        callback: Callback,
        context: *mut CFStreamClientContext,
    ) -> CFRunLoopSourceRef;
    fn CFNetworkExecuteProxyAutoConfigurationScript(
        script: CFStringRef,
        target: CFURLRef,
        callback: Callback,
        context: *mut CFStreamClientContext,
    ) -> CFRunLoopSourceRef;
    static kCFProxyTypeKey: CFStringRef;
    static kCFProxyTypeNone: CFStringRef;
    static kCFProxyTypeHTTP: CFStringRef;
    static kCFProxyTypeHTTPS: CFStringRef;
    static kCFProxyTypeSOCKS: CFStringRef;
    static kCFProxyTypeAutoConfigurationURL: CFStringRef;
    static kCFProxyTypeAutoConfigurationJavaScript: CFStringRef;
    static kCFProxyAutoConfigurationURLKey: CFStringRef;
    static kCFProxyAutoConfigurationJavaScriptKey: CFStringRef;
    static kCFProxyHostNameKey: CFStringRef;
    static kCFProxyPortNumberKey: CFStringRef;
    static kCFProxyUsernameKey: CFStringRef;
    static kCFProxyPasswordKey: CFStringRef;
}

fn resolve(target: &str, settings: &CFDictionary) -> Route {
    let text = CFString::new(target);
    let raw =
        unsafe { CFURLCreateWithString(ptr::null(), text.as_concrete_TypeRef(), ptr::null()) };
    if raw.is_null() {
        return Err(());
    }
    let url = unsafe { CFURL::wrap_under_create_rule(raw) };
    let raw = unsafe {
        CFNetworkCopyProxiesForURL(url.as_concrete_TypeRef(), settings.as_concrete_TypeRef())
    };
    if raw.is_null() {
        return Err(());
    }
    let routes = unsafe { Routes::wrap_under_create_rule(raw) };
    first_route(&routes, Some(&url))
}

fn first_route(routes: &Routes, target: Option<&CFURL>) -> Route {
    let entry = routes.get(0).ok_or(())?;
    let string = |key: CFStringRef| entry.find(key.cast::<c_void>())?.downcast::<CFString>();
    let kind = string(unsafe { kCFProxyTypeKey }).ok_or(())?;
    let is = |ty| kind == unsafe { CFString::wrap_under_get_rule(ty) };
    let protocol = unsafe {
        if is(kCFProxyTypeNone) {
            return Ok(None);
        } else if is(kCFProxyTypeHTTP) || is(kCFProxyTypeHTTPS) {
            ProxyProtocol::Http
        } else if is(kCFProxyTypeSOCKS) {
            ProxyProtocol::Socks5h
        } else if is(kCFProxyTypeAutoConfigurationURL) {
            let url = entry
                .find(kCFProxyAutoConfigurationURLKey.cast::<c_void>())
                .and_then(|value| value.downcast::<CFURL>())
                .ok_or(())?;
            return automatic(target.ok_or(())?, Pac::Url(url));
        } else if is(kCFProxyTypeAutoConfigurationJavaScript) {
            let script = string(kCFProxyAutoConfigurationJavaScriptKey).ok_or(())?;
            return automatic(target.ok_or(())?, Pac::Script(script));
        } else {
            return Err(());
        }
    };
    let host = string(unsafe { kCFProxyHostNameKey })
        .ok_or(())?
        .to_string();
    let port = entry
        .find(unsafe { kCFProxyPortNumberKey }.cast::<c_void>())
        .and_then(|value| value.downcast::<CFNumber>())
        .and_then(|value| value.to_i32())
        .and_then(|n| u16::try_from(n).ok())
        .filter(|&n| n > 0)
        .ok_or(())?;
    let mut builder = crate::proxy::builder(protocol, &host, port);
    if let Some(user) = string(unsafe { kCFProxyUsernameKey }) {
        builder = builder.username(&user.to_string());
        if let Some(password) = string(unsafe { kCFProxyPasswordKey }) {
            builder = builder.password(&password.to_string());
        }
    }
    builder.build().map(Some).map_err(|_| ())
}

enum Pac {
    Url(CFURL),
    Script(CFString),
}

fn automatic(target: &CFURL, pac: Pac) -> Route {
    extern "C" fn retain(info: *const c_void) -> *const c_void {
        unsafe { Arc::<Completion>::increment_strong_count(info.cast()) };
        info
    }
    extern "C" fn release(info: *const c_void) {
        unsafe { Arc::<Completion>::decrement_strong_count(info.cast()) }
    }
    extern "C" fn description(_: *const c_void) -> CFStringRef {
        unsafe { CFRetain(CFString::new("Launcher proxy resolution").as_CFTypeRef()).cast() }
    }
    extern "C" fn complete(info: *mut c_void, routes: CFArrayRef, error: CFErrorRef) {
        let result = if !error.is_null() || routes.is_null() {
            Err(())
        } else {
            let routes = unsafe { Routes::wrap_under_get_rule(routes) };
            first_route(&routes, None)
        };
        let _ = unsafe { &*info.cast::<Completion>() }.set(result);
    }
    let completion = Arc::new(Completion::new());
    let mut context = CFStreamClientContext {
        version: 0,
        info: Arc::as_ptr(&completion).cast_mut().cast(),
        retain,
        release,
        copyDescription: description,
    };
    let target = target.as_concrete_TypeRef();
    let raw = unsafe {
        match pac {
            Pac::Url(url) => CFNetworkExecuteProxyAutoConfigurationURL(
                url.as_concrete_TypeRef(),
                target,
                complete,
                &mut context,
            ),
            Pac::Script(script) => CFNetworkExecuteProxyAutoConfigurationScript(
                script.as_concrete_TypeRef(),
                target,
                complete,
                &mut context,
            ),
        }
    };
    if raw.is_null() {
        return Err(());
    }
    let source = unsafe { CFRunLoopSource::wrap_under_create_rule(raw) };
    let mode = CFString::new("SheepLauncherProxy");
    let mode = mode.as_concrete_TypeRef();
    let run_loop = CFRunLoop::get_current();
    run_loop.add_source(&source, mode);
    CFRunLoop::run_in_mode(mode, Duration::from_secs(10), true);
    unsafe { CFRunLoopSourceInvalidate(raw) };
    completion.get().cloned().unwrap_or(Err(()))
}

fn system_settings() -> Option<CFDictionary> {
    let settings = unsafe { CFNetworkCopySystemProxySettings() };
    (!settings.is_null()).then(|| unsafe { CFDictionary::wrap_under_create_rule(settings) })
}

pub(super) fn for_target(target: std::net::SocketAddr) -> Route {
    let Some(settings) = system_settings() else {
        return Ok(None);
    };
    target_route(target, &settings)
}

fn target_route(target: std::net::SocketAddr, settings: &CFDictionary) -> Route {
    resolve(&format!("https://{target}/"), settings)
}

pub(super) fn route(
    request: Request<SendBody>,
    next: MiddlewareNext,
) -> Result<Response<Body>, Error> {
    let Some(settings) = system_settings() else {
        return next.handle(request);
    };
    route_with(request, next, &settings)
}

fn route_with(
    request: Request<SendBody>,
    next: MiddlewareNext,
    settings: &CFDictionary,
) -> Result<Response<Body>, Error> {
    let proxy =
        resolve(&request.uri().to_string(), settings).map_err(|_| Error::InvalidProxyUrl)?;
    let config = request.middleware_config().ok_or(Error::InvalidProxyUrl)?;
    next.handle(config.proxy(proxy).build())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: &str, value: impl TCFType) -> (CFString, CFType) {
        (CFString::new(key), value.into_CFType())
    }

    #[test]
    fn destination_controls_proxy_type_and_exclusions() {
        let settings = CFDictionary::from_CFType_pairs(&[
            entry("HTTPEnable", CFNumber::from(1)),
            entry("HTTPProxy", CFString::new("plain.invalid")),
            entry("HTTPPort", CFNumber::from(8090)),
            entry("HTTPSEnable", CFNumber::from(1)),
            entry("HTTPSProxy", CFString::new("tunnel.invalid")),
            entry("HTTPSPort", CFNumber::from(8043)),
            entry(
                "ExceptionsList",
                CFArray::from_CFTypes(&[CFString::new("direct.invalid")]),
            ),
        ])
        .to_untyped();
        for (scheme, host, port) in [
            ("http", "plain.invalid", 8090),
            ("https", "tunnel.invalid", 8043),
        ] {
            let proxy = resolve(&format!("{scheme}://host.invalid/folder"), &settings)
                .unwrap()
                .unwrap();
            assert_eq!(proxy.protocol(), ProxyProtocol::Http);
            assert_eq!((proxy.host(), proxy.port()), (host, port));
            assert!(
                resolve(&format!("{scheme}://direct.invalid/"), &settings)
                    .unwrap()
                    .is_none()
            );
        }
        let settings = CFDictionary::from_CFType_pairs(&[
            entry("SOCKSEnable", CFNumber::from(1)),
            entry("SOCKSProxy", CFString::new("socks.invalid")),
            entry("SOCKSPort", CFNumber::from(1081)),
        ])
        .to_untyped();
        let proxy = resolve("https://service.invalid/", &settings)
            .unwrap()
            .unwrap();
        assert_eq!(proxy.protocol(), ProxyProtocol::Socks5h);
        assert_eq!((proxy.host(), proxy.port()), ("socks.invalid", 1081));
    }

    #[test]
    fn system_ipv6_proxies_connect_on_both_protocols() {
        for (kind, protocol) in [
            ("HTTPS", ProxyProtocol::Http),
            ("SOCKS", ProxyProtocol::Socks5h),
        ] {
            crate::proxy::tests::check_ipv6_proxy(protocol, |port| {
                let settings = CFDictionary::from_CFType_pairs(&[
                    entry(&format!("{kind}Enable"), CFNumber::from(1)),
                    entry(&format!("{kind}Proxy"), CFString::new("::1")),
                    entry(&format!("{kind}Port"), CFNumber::from(i32::from(port))),
                ])
                .to_untyped();
                target_route("192.0.2.1:25565".parse().unwrap(), &settings)
                    .unwrap()
                    .unwrap()
            });
        }
    }

    #[test]
    fn automatic_configuration_selects_direct_or_proxy_by_host() {
        let settings = CFDictionary::from_CFType_pairs(&[
            entry("ProxyAutoConfigEnable", CFNumber::from(1)),
            entry("ProxyAutoConfigJavaScript", CFString::new(
                "function FindProxyForURL(url, host) { return host === 'direct.invalid' ? 'DIRECT' : 'PROXY forward.invalid:8081'; }"
            )),
        ]).to_untyped();
        let proxy = resolve("https://service.invalid/", &settings)
            .unwrap()
            .unwrap();
        assert_eq!((proxy.host(), proxy.port()), ("forward.invalid", 8081));
        assert!(
            resolve("https://direct.invalid/", &settings)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn selected_tunnel_receives_connect_without_the_path() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = i32::from(listener.local_addr().unwrap().port());
        let server = std::thread::spawn(move || {
            listener.set_nonblocking(true).unwrap();
            let start = std::time::Instant::now();
            let mut stream = loop {
                if let Ok((stream, _)) = listener.accept() {
                    break stream;
                }
                assert!(
                    start.elapsed().as_secs() < 5,
                    "Proxy did not receive the request"
                );
                std::thread::sleep(Duration::from_millis(10));
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut head = String::new();
            let mut reader = BufReader::new(&stream);
            while !head.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut head).unwrap() > 0);
            }
            assert!(head.starts_with("CONNECT service.invalid:443 "));
            assert!(!head.contains("private-path"));
            stream
                .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n")
                .unwrap();
        });
        let agent = ureq::Agent::config_builder()
            .proxy(None)
            .middleware(
                move |request: Request<SendBody<'_>>, next: MiddlewareNext<'_>| {
                    let settings = CFDictionary::from_CFType_pairs(&[
                        entry("HTTPSEnable", CFNumber::from(1)),
                        entry("HTTPSProxy", CFString::new("127.0.0.1")),
                        entry("HTTPSPort", CFNumber::from(port)),
                    ])
                    .to_untyped();
                    route_with(request, next, &settings)
                },
            )
            .build()
            .new_agent();
        let result = agent
            .get("https://service.invalid/private-path")
            .config()
            .timeout_global(Some(Duration::from_secs(4)))
            .build()
            .call();
        assert!(result.is_err());
        server.join().unwrap();
    }
}
