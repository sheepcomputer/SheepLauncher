// SPDX-License-Identifier: GPL-3.0-only
// Synthetic desktop beneath Sheep. No window capture or accessibility access.
#import <AppKit/AppKit.h>

@interface Stripes : NSView
@end
@implementation Stripes
- (void)drawRect:(NSRect)dirty {
    NSColor *orange = [NSColor colorWithSRGBRed:1 green:0.55 blue:0 alpha:1];
    NSColor *blue = [NSColor colorWithSRGBRed:0 green:0.48 blue:1 alpha:1];
    for (int x = 0; x < self.bounds.size.width; x += 48) {
        [(x % 96 ? orange : blue) setFill];
        NSRectFill(NSMakeRect(x, 0, 48, self.bounds.size.height));
    }
}
@end

int main(void) {
    @autoreleasepool {
        NSFileManager *files = NSFileManager.defaultManager;
        if (![files fileExistsAtPath:@"../.guest-only"]) return 1;
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyProhibited];
        NSWindow *window = [[NSWindow alloc] initWithContentRect:NSScreen.mainScreen.frame
            styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
        window.contentView = [Stripes new];
        window.ignoresMouseEvents = YES;
        // Cover windows left open in the test desktop. Sheep opens above this
        // nonactivating window when the fixture starts the launcher.
        window.level = NSNormalWindowLevel;
        [window orderFrontRegardless];
        double deadline = NSProcessInfo.processInfo.systemUptime + 600;
        [NSTimer scheduledTimerWithTimeInterval:0.5 repeats:YES block:^(NSTimer *timer) {
            if (![files fileExistsAtPath:@"glass-running"] || NSProcessInfo.processInfo.systemUptime > deadline)
                [NSApp terminate:nil];
        }];
        [NSApp run];
        [window orderOut:nil];
    }
}
