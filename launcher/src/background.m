#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>

typedef void (^SheepBackgroundHandler)(const char *);

@interface SheepPaperPreview : NSView <WKScriptMessageHandler, WKNavigationDelegate>
@property(nonatomic, strong) WKWebView *browser;
@property(nonatomic, copy) SheepBackgroundHandler handler;
@property(nonatomic, copy) NSString *pending;
@property(nonatomic, copy) NSString *pendingSource;
@property(nonatomic) BOOL ready;
@property(nonatomic) NSUInteger drawRevision;
@end

@implementation SheepPaperPreview
- (NSView *)hitTest:(NSPoint)point {
    (void)point;
    return nil;
}

- (void)fail {
    self.pending = nil;
    self.pendingSource = nil;
    self.handler("");
}

- (void)draw:(NSString *)params hasSource:(BOOL)hasSource {
    if (!self.ready) {
        if (hasSource) self.pendingSource = params;
        self.pending = params;
        return;
    }
    NSString *script = [NSString stringWithFormat:@"void drawBackground(%@)", params];
    NSUInteger revision = ++self.drawRevision;
    __weak SheepPaperPreview *weakSelf = self;
    [self.browser evaluateJavaScript:script completionHandler:^(id result, NSError *error) {
        (void)result;
        if (error && weakSelf.drawRevision == revision) [weakSelf fail];
    }];
}

- (void)webView:(WKWebView *)browser didFinishNavigation:(WKNavigation *)navigation {
    self.ready = YES;
    if (self.pending) {
        NSString *params = self.pending;
        if (self.pendingSource && self.pendingSource != self.pending) {
            params = [NSString stringWithFormat:@"{...%@,...%@}", self.pendingSource, self.pending];
        }
        self.pendingSource = nil;
        self.pending = nil;
        [self draw:params hasSource:NO];
    }
}

- (void)webView:(WKWebView *)browser didFailProvisionalNavigation:(WKNavigation *)navigation
      withError:(NSError *)error {
    [self fail];
}

- (void)webView:(WKWebView *)browser didFailNavigation:(WKNavigation *)navigation
      withError:(NSError *)error {
    [self fail];
}

- (void)webViewWebContentProcessDidTerminate:(WKWebView *)browser {
    [self fail];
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

void mw_background_draw(void *handle, const char *params, bool hasSource) {
    SheepPaperPreview *preview = (__bridge SheepPaperPreview *)handle;
    [preview draw:[NSString stringWithUTF8String:params] hasSource:hasSource];
}

void mw_background_anchor(void *handle, void *view, float x, float y, float width, float height, bool visible, float radius) {
    SheepPaperPreview *preview = (__bridge SheepPaperPreview *)handle;
    NSView *host = (__bridge NSView *)view;
    if (!host || width <= 0 || height <= 0) {
        [preview removeFromSuperview];
        return;
    }
    NSRect area = NSMakeRect(x, host.isFlipped ? y : NSHeight(host.bounds) - y - height, width, height);
    if (preview.superview != host) [host addSubview:preview positioned:NSWindowAbove relativeTo:nil];
    preview.layer.cornerRadius = radius;
    preview.alphaValue = visible ? 1.0 : 0.001;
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
