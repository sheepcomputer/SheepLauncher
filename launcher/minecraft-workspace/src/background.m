#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>

typedef void (^SheepBackgroundHandler)(const char *);

// The preview is a display surface only. All interactive controls belong to GPUI.
@interface SheepPaperPreview : NSView <WKScriptMessageHandler, WKNavigationDelegate>
@property(nonatomic, strong) WKWebView *browser;
@property(nonatomic, copy) SheepBackgroundHandler handler;
@property(nonatomic, copy) NSString *pending;
@property(nonatomic) BOOL ready;
@end

@implementation SheepPaperPreview
- (NSView *)hitTest:(NSPoint)point {
    (void)point;
    return nil;
}

- (void)draw:(NSString *)params {
    if (!self.ready) {
        self.pending = params;
        return;
    }
    NSString *script = [NSString stringWithFormat:@"drawBackground(%@)", params];
    [self.browser evaluateJavaScript:script completionHandler:nil];
}

- (void)webView:(WKWebView *)browser didFinishNavigation:(WKNavigation *)navigation {
    (void)browser;
    (void)navigation;
    self.ready = YES;
    if (self.pending) {
        [self draw:self.pending];
        self.pending = nil;
    }
}

- (void)userContentController:(WKUserContentController *)controller
      didReceiveScriptMessage:(WKScriptMessage *)message {
    (void)controller;
    if (message.frameInfo.isMainFrame && [message.body isKindOfClass:NSString.class]) {
        self.handler([message.body UTF8String]);
    }
}
@end

void *mw_background_preview(const char *html, SheepBackgroundHandler handler) {
    SheepPaperPreview *preview = [SheepPaperPreview new];
    preview.handler = handler;
    preview.wantsLayer = YES;
    preview.layer.cornerRadius = 8;
    preview.layer.masksToBounds = YES;
    WKWebViewConfiguration *config = [WKWebViewConfiguration new];
    config.websiteDataStore = WKWebsiteDataStore.nonPersistentDataStore;
    [config.userContentController addScriptMessageHandler:preview name:@"background"];
    preview.browser = [[WKWebView alloc] initWithFrame:NSMakeRect(0, 0, 1000, 640) configuration:config];
    preview.browser.navigationDelegate = preview;
    [preview.browser setValue:@NO forKey:@"drawsBackground"];
    [preview addSubview:preview.browser];
    [preview.browser loadHTMLString:[NSString stringWithUTF8String:html] baseURL:nil];
    return (__bridge_retained void *)preview;
}

void mw_background_draw(void *handle, const char *params) {
    SheepPaperPreview *preview = (__bridge SheepPaperPreview *)handle;
    [preview draw:[NSString stringWithUTF8String:params]];
}

void mw_background_anchor(void *handle, void *view, float x, float y, float width, float height) {
    SheepPaperPreview *preview = (__bridge SheepPaperPreview *)handle;
    NSView *host = (__bridge NSView *)view;
    if (!host || width <= 0 || height <= 0) {
        [preview removeFromSuperview];
        return;
    }
    NSRect area = NSMakeRect(x, host.isFlipped ? y : NSHeight(host.bounds) - y - height, width, height);
    if (preview.superview != host) [host addSubview:preview positioned:NSWindowAbove relativeTo:nil];
    if (!NSEqualRects(preview.frame, area)) {
        preview.frame = area;
        CGFloat scale = MAX(width / 1000., height / 640.);
        preview.bounds = NSMakeRect((1000. - width / scale) / 2., (640. - height / scale) / 2.,
                                    width / scale, height / scale);
    }
}

void mw_background_release(void *handle) {
    SheepPaperPreview *preview = (__bridge_transfer SheepPaperPreview *)handle;
    [preview removeFromSuperview];
    [preview.browser.configuration.userContentController removeScriptMessageHandlerForName:@"background"];
    [preview.browser stopLoading];
}
