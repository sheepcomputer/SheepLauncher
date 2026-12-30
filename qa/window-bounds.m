// SPDX-License-Identifier: GPL-3.0-only
// Guest-only checks. Target only the designated Sheep test process.
#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>

static pid_t sheepPID(void) {
    NSString *path = [NSHomeDirectory() stringByAppendingPathComponent:
        @"SheepQA/runtime/SheepLauncher.app/Contents/MacOS/SheepLauncher"];
    pid_t pid = 0;
    for (NSRunningApplication *app in NSWorkspace.sharedWorkspace.runningApplications) {
        if ([app.executableURL.path isEqualToString:path]) {
            if (pid) return 0;
            pid = app.processIdentifier;
        }
    }
    return pid;
}

static NSUInteger largestWindow(NSArray<NSDictionary *> *windows, pid_t pid, CGRect *frame) {
    NSUInteger index = NSNotFound;
    *frame = CGRectZero;
    for (NSUInteger i = 0; i < windows.count; ++i) {
        NSDictionary *window = windows[i];
        if ([window[(id)kCGWindowOwnerPID] intValue] != pid ||
            [window[(id)kCGWindowAlpha] doubleValue] <= 0) continue;
        CGRect rect;
        if (!CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)window[(id)kCGWindowBounds], &rect)) continue;
        if (rect.size.width * rect.size.height > frame->size.width * frame->size.height) {
            *frame = rect;
            index = i;
        }
    }
    return index;
}

static BOOL waitForHidden(NSRunningApplication *sheep, NSTimeInterval timeout) {
    NSDate *until = [NSDate dateWithTimeIntervalSinceNow:timeout];
    while (!sheep.hidden && !sheep.terminated && until.timeIntervalSinceNow > 0) {
        NSDate *tick = [NSDate dateWithTimeIntervalSinceNow:0.04];
        NSEvent *event = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:tick
                                              inMode:NSDefaultRunLoopMode dequeue:YES];
        if (event) [NSApp sendEvent:event];
        [NSApp updateWindows];
    }
    return sheep.hidden && !sheep.terminated;
}

static BOOL hideSheep(NSRunningApplication *sheep) {
    BOOL requested = [sheep hide];
    if (waitForHidden(sheep, 0.65)) return YES;
    if (sheep.terminated || sheep.processIdentifier != sheepPID()) return NO;

    // Give macOS a known window to focus when no other foreground app is available.
    NSWindow *probe = [[NSWindow alloc] initWithContentRect:NSMakeRect(64, 64, 180, 72)
                                                  styleMask:NSWindowStyleMaskTitled
                                                    backing:NSBackingStoreBuffered defer:NO];
    probe.releasedWhenClosed = NO;
    probe.title = @"Sheep QA";
    [probe makeKeyAndOrderFront:nil];
    if (@available(macOS 14.0, *)) {
        [NSApp activate];
    } else {
        [NSApp activateIgnoringOtherApps:YES];
    }
    if (!waitForHidden(sheep, 0.35) && !sheep.terminated && sheep.processIdentifier == sheepPID()) {
        requested = [sheep hide] || requested;
    }
    BOOL hidden = waitForHidden(sheep, 1.0);
    [probe close];
    return hidden || requested;
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        BOOL fullFrame = argc == 3 && !strcmp(argv[2], "frame");
        BOOL order = argc == 3 && !strcmp(argv[2], "order");
        BOOL opacity = argc == 3 && !strcmp(argv[2], "opacity");
        if (argc == 4 && !strcmp(argv[1], "drop-owner")) {
            pid_t pid = sheepPID();
            if (pid <= 0) return 9;
            CGPoint point = CGPointMake(atoi(argv[2]), atoi(argv[3]));
            NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(
                kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID));
            for (NSDictionary *window in windows) {
                if ([window[(id)kCGWindowLayer] intValue] != 0 || [window[(id)kCGWindowAlpha] doubleValue] <= 0) continue;
                CGRect frame;
                if (!CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)window[(id)kCGWindowBounds],
                                                            &frame) || !CGRectContainsPoint(frame, point)) continue;
                puts([window[(id)kCGWindowOwnerPID] intValue] == pid ? "launcher" : "covered");
                return 0;
            }
            puts("outside");
            return 0;
        }
        BOOL gamePointer = argc == 3 && !strcmp(argv[2], "game-pointer");
        if (argc != 2 && !fullFrame && !order && !opacity && !gamePointer) return 1;
        if (!strcmp(argv[1], "activate-sheep") && argc == 2) {
            NSString *guest = [NSHomeDirectory() stringByAppendingPathComponent:@"SheepQA/.guest-only"];
            if (![NSFileManager.defaultManager fileExistsAtPath:guest]) return 8;
            pid_t pid = sheepPID();
            if (pid <= 0) return 9;
            NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
            if (!app.finishedLaunching || app.terminated || pid != sheepPID()) return 10;
            if (app.active) {
                puts("active");
            } else {
                puts([app activateWithOptions:0] ? "requested" : "refused");
            }
            return 0;
        }
        if (!strcmp(argv[1], "hide-sheep") && argc == 2) {
            NSString *guest = [NSHomeDirectory() stringByAppendingPathComponent:@"SheepQA/.guest-only"];
            if (![NSFileManager.defaultManager fileExistsAtPath:guest]) return 8;
            pid_t expected = [NSProcessInfo.processInfo.environment[@"QA_PID"] intValue];
            if (expected <= 0 || expected != sheepPID()) return 9;
            NSRunningApplication *sheep = NSWorkspace.sharedWorkspace.frontmostApplication;
            if (sheep.processIdentifier != expected || !sheep.finishedLaunching) return 10;
            [NSApplication sharedApplication];
            [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
            [NSApp finishLaunching];
            puts(hideSheep(sheep) ? "requested" : "refused");
            return 0;
        }
        if (!strcmp(argv[1], "launcher-active") && argc == 2) {
            pid_t pid = sheepPID();
            puts(pid > 0 && pid == NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier ? "yes" : "no");
            return 0;
        }
        if (!strcmp(argv[1], "frontmost") && argc == 2) {
            printf("%d\n", NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier);
            return 0;
        }
        BOOL grid = !strcmp(argv[1], "sheep-grid-pointer");
        if (gamePointer || ((grid || !strcmp(argv[1], "sheep-pointer")) && argc == 2)) {
            pid_t pid = gamePointer ? atoi(argv[1]) : sheepPID();
            NSScreen *screen = NSScreen.mainScreen;
            if (!screen || pid <= 0 || pid != NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier) return 11;
            if (gamePointer) {
                NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
                if (sheepPID() <= 0 || ![app.executableURL.lastPathComponent isEqualToString:@"java"]) return 12;
            }
            NSPoint point = NSEvent.mouseLocation;
            NSInteger number = [NSWindow windowNumberAtPoint:point belowWindowWithWindowNumber:0];
            CGPoint display = CGPointMake(point.x, NSMaxY(screen.frame) - point.y);
            NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly,
                                                                            kCGNullWindowID));
            NSInteger hit = 0, top = 0;
            const char *owner = "unknown", *visible = "unknown";
            char overlay[96];
            BOOL covered = NO, fullDockLayer = NO;
            for (NSDictionary *window in windows) {
                if ([window[(id)kCGWindowAlpha] doubleValue] <= 0) continue;
                CGRect rect;
                if (!CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)window[(id)kCGWindowBounds],
                                                            &rect) || !CGRectContainsPoint(rect, display)) continue;
                BOOL ours = [window[(id)kCGWindowOwnerPID] intValue] == pid;
                int layer = [window[(id)kCGWindowLayer] intValue];
                // A software cursor follows every VNC move but does not receive clicks.
                if (!ours && layer == CGWindowLevelForKey(kCGCursorWindowLevelKey) &&
                    rect.size.width <= 256 && rect.size.height <= 256) continue;
                // In Tart a display-sized Dock layer can cover every normal window.
                // The caller must also verify that the intended control received the input.
                if ((grid || gamePointer) && !ours && !covered && !fullDockLayer &&
                    layer == CGWindowLevelForKey(kCGDockWindowLevelKey) &&
                    CGRectEqualToRect(rect, CGDisplayBounds(CGMainDisplayID())) &&
                    NSPointInRect(point, screen.visibleFrame) &&
                    [window[(id)kCGWindowNumber] integerValue] != number) {
                    fullDockLayer = YES;
                    continue;
                }
                BOOL elevated = layer > 0;
                const char *kind = !ours ? (elevated ? "other-overlay" : "other")
                                         : elevated ? "sheep-overlay"
                                                    : rect.size.width >= 500 && rect.size.height >= 300
                                                            ? "sheep" : "sheep-small";
                if (!covered) {
                    visible = kind;
                    if (!ours && elevated) {
                        snprintf(overlay, sizeof(overlay), "overlay-%d-%.0fx%.0f",
                                 layer, rect.size.width, rect.size.height);
                        visible = overlay;
                    }
                    if (ours && (!elevated || gamePointer)) top = [window[(id)kCGWindowNumber] integerValue];
                    covered = YES;
                }
                if (number > 0 && [window[(id)kCGWindowNumber] integerValue] == number) {
                    owner = kind;
                    if (ours) hit = number;
                    break;
                }
            }
            if (gamePointer) {
                CGRect frame;
                NSUInteger index = largestWindow(windows, pid, &frame);
                if (index == NSNotFound || !CGRectContainsPoint(frame, display)) return 13;
                NSInteger game = [windows[index][(id)kCGWindowNumber] integerValue];
                const char *target = "covered";
                if (hit == game && game > 0) {
                    target = "game";
                } else if (number <= 0 && top == game && game > 0) {
                    // AppKit can return no hit for a window in another process.
                    target = fullDockLayer ? "game-under-dock" : "game-bounds";
                }
                printf("%.2f %.2f %d %s\n", display.x, display.y, (NSEvent.pressedMouseButtons & 1) != 0, target);
                return 0;
            }
            // AppKit may not resolve a window in another process. Only accept
            // the frontmost visible rectangle when it belongs to Sheep.
            if (!strcmp(owner, "unknown") && top > 0) {
                hit = top;
                owner = fullDockLayer ? "sheep-under-dock-layer" : "sheep-bounds";
            }
            printf("%.0f %.0f %d %ld %s %s\n", display.x, display.y,
                   (NSEvent.pressedMouseButtons & 1) != 0, (long)hit, owner, visible);
            return 0;
        }
        if (!strcmp(argv[1], "top-edge")) {
            NSScreen *screen = NSScreen.mainScreen;
            if (!screen) return 7;
            printf("%.2f\n", (NSMaxY(screen.frame) - NSEvent.mouseLocation.y) * screen.backingScaleFactor);
            return 0;
        }
        if (!strcmp(argv[1], "screen") || !strcmp(argv[1], "visible")) {
            NSScreen *screen = NSScreen.mainScreen;
            if (!screen) return 7;
            NSRect area = !strcmp(argv[1], "screen") ? screen.frame : screen.visibleFrame;
            printf("%.0f %.0f\n", area.size.width, area.size.height);
            return 0;
        }
        pid_t pid = atoi(argv[1]);
        BOOL fullscreenControl = !strcmp(argv[1], "fullscreen-control");
        BOOL prefsClose = !strcmp(argv[1], "prefs-close");
        BOOL editorClose = !strcmp(argv[1], "editor-close");
        BOOL preferences = strcmp(argv[1], "preferences") == 0;
        BOOL front = !strcmp(argv[1], "sheep-front");
        BOOL enumerate = !strcmp(argv[1], "sheep-windows");
        BOOL menu = !strcmp(argv[1], "app-menu");
        if (menu || enumerate || front || prefsClose || editorClose || preferences || fullscreenControl || strcmp(argv[1], "sheep") == 0) {
            pid = sheepPID();
        }
        if (pid <= 0) return 3;
        NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID));
        CGRect largest, editor = CGRectZero, prefs = CGRectZero;
        NSUInteger index = largestWindow(windows, pid, &largest);
        if (opacity) {
            if (index == NSNotFound) {
                puts("hidden");
            } else {
                NSDictionary *window = windows[index];
                puts([window[(id)kCGWindowAlpha] doubleValue] == 1.0 ? "opaque" : "translucent");
            }
            return 0;
        }
        if (order) {
            CGRect host;
            NSUInteger hostIndex = largestWindow(windows, sheepPID(), &host);
            if (hostIndex == NSNotFound) return 11;
            puts(index == NSNotFound ? "hidden" : index < hostIndex ? "above" : "below");
            return 0;
        }
        int prefsID = 0;
        for (NSDictionary *window in windows) {
            if ([window[(id)kCGWindowOwnerPID] intValue] != pid ||
                [window[(id)kCGWindowAlpha] doubleValue] <= 0) continue;
            CGRect rect;
            if (!CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)window[(id)kCGWindowBounds], &rect)) continue;
            if (menu && [window[(id)kCGWindowLayer] intValue] > 0 &&
                rect.origin.x >= 10 && rect.origin.x < 120 && rect.origin.y >= 10 && rect.origin.y < 60 &&
                rect.size.width >= 120 && rect.size.width <= 640 && rect.size.height >= 44 && rect.size.height <= 720) {
                printf("%.0f %.0f %.0f %.0f\n", rect.origin.x, rect.origin.y, rect.size.width, rect.size.height);
                return 0;
            }
            if (enumerate && [window[(id)kCGWindowLayer] intValue] == 0 &&
                rect.size.width >= 500 && rect.size.height >= 300) {
                printf("%d %.0f %.0f %.0f %.0f\n", [window[(id)kCGWindowNumber] intValue],
                       rect.origin.x, rect.origin.y, rect.size.width, rect.size.height);
                continue;
            }
            if (front && [window[(id)kCGWindowLayer] intValue] == 0 &&
                rect.size.width >= 500 && rect.size.height >= 300) {
                printf("%.0f %.0f %.0f %.0f\n", rect.origin.x, rect.origin.y, rect.size.width, rect.size.height);
                return 0;
            }
            if (preferences && rect.size.width == 1010) editor = rect;
            // Instance editors now use the shared 900-point settings window.
            if (editorClose && rect.size.width == 900) {
                if (!CGRectIsEmpty(editor)) return 4;
                editor = rect;
            }
            if ((prefsClose || preferences) && rect.size.width == 900) {
                if (prefsID) return 4;
                prefs = rect;
                prefsID = [window[(id)kCGWindowNumber] intValue];
            }
        }
        if (enumerate || menu) return 0;
        if (front) return 12;
        if (prefsClose) {
            if (CGRectIsEmpty(prefs)) return 10;
            printf("%.0f %.0f\n", prefs.origin.x+14, prefs.origin.y+14);
            return 0;
        }
        if (editorClose) {
            if (CGRectIsEmpty(editor)) return 9;
            printf("%.0f %.0f\n", editor.origin.x + 14, editor.origin.y + 14);
            return 0;
        }
        if (preferences) {
            if (!prefsID || CGRectIsEmpty(editor)) return 5;
            CGPoint point = CGPointMake(CGRectGetMaxX(editor)-20, CGRectGetMidY(editor));
            if (CGRectContainsPoint(prefs, point)) return 6;
            printf("%d %.0f %.0f %.0f %.0f\n", prefsID, point.x, point.y, prefs.origin.x+14, prefs.origin.y+14);
            return 0;
        }
        if (fullscreenControl) {
            if (CGRectIsEmpty(largest)) return 8;
            printf("%.0f %.0f\n", largest.origin.x+54, largest.origin.y+15);
            return 0;
        }
        if (fullFrame) {
            printf("%.0f %.0f %.0f %.0f\n", largest.origin.x, largest.origin.y, largest.size.width, largest.size.height);
        } else {
            printf("%.0f %.0f\n", largest.size.width, largest.size.height);
        }
    }
    return 0;
}
