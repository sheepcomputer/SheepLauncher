// SPDX-License-Identifier: GPL-3.0-only
// Keep the guest display sending frames when the tested background is still.
#import <AppKit/AppKit.h>

int main(void) {
    @autoreleasepool {
        NSFileManager *files = NSFileManager.defaultManager;
        if (![files fileExistsAtPath:@"../.guest-only"] || ![files fileExistsAtPath:@"background-running"]) return 1;
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyProhibited];
        NSWindow *tick = [[NSWindow alloc] initWithContentRect:NSMakeRect(2, 2, 8, 8)
            styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
        tick.ignoresMouseEvents = YES;
        tick.hasShadow = NO;
        tick.level = NSFloatingWindowLevel;
        [tick orderFrontRegardless];
        double deadline = NSProcessInfo.processInfo.systemUptime + 600;
        __block BOOL light = NO;
        [NSTimer scheduledTimerWithTimeInterval:0.1 repeats:YES block:^(NSTimer *timer) {
            if (![files fileExistsAtPath:@"background-running"] || NSProcessInfo.processInfo.systemUptime > deadline)
                [NSApp terminate:nil];
            light = !light;
            tick.backgroundColor = light ? NSColor.whiteColor : NSColor.blackColor;
            [tick display];
        }];
        [NSApp run];
    }
}
