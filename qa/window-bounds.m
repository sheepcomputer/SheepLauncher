// SPDX-License-Identifier: GPL-3.0-only
// Guest-only checks. Report only geometry for the designated test process.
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

int main(int argc, const char **argv) {
    @autoreleasepool {
        BOOL fullFrame = argc == 3 && !strcmp(argv[2], "frame");
        BOOL order = argc == 3 && !strcmp(argv[2], "order");
        if (argc != 2 && !fullFrame && !order) return 1;
        if (!strcmp(argv[1], "frontmost") && argc == 2) {
            printf("%d\n", NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier);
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
        if (enumerate || front || prefsClose || editorClose || preferences || fullscreenControl || strcmp(argv[1], "sheep") == 0) {
            pid = sheepPID();
        }
        if (pid <= 0) return 3;
        NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID));
        CGRect largest, editor = CGRectZero, prefs = CGRectZero;
        NSUInteger index = largestWindow(windows, pid, &largest);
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
        if (enumerate) return 0;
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
