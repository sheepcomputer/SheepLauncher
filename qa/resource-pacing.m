// SPDX-License-Identifier: GPL-3.0-only
#import "../launcher/minecraft-workspace/src/game_window_agent.m"
#include "resource-audio/mock.inc"

@interface TestGameWindow : NSObject
@property(nonatomic, getter=isVisible) BOOL visible;
@end

@implementation TestGameWindow
- (NSView *)contentView { return nil; }
@end

static void verifyLivePolicy(void) {
    char path[] = "/tmp/sheep-live-policy-XXXXXX";
    int fd = mkstemp(path);
    assert(fd >= 0);
    close(fd);
    NSString *file = [NSString stringWithUTF8String:path];
    void (^publish)(NSString *) = ^(NSString *values) {
        assert([values writeToFile:file atomically:YES encoding:NSUTF8StringEncoding error:NULL]);
    };
    MWAudioLibrary library = mock_library();
    MWAudioDevice device = {.supported = true, .connected = true};
    MWAudioContext context = {&device};
    mockCurrent = &context;
    mw_audio_libraries = &library;
    TestGameWindow *game = [TestGameWindow new];
    game.visible = YES;
    TabSelection selection = {.revision = 1, .pid = getpid(), .mode = MWPaneFocusGame};
    publish(@"1 120 30 5 1");
    updateResourcePolicy(path, selection, (NSWindow *)game, YES, NO, 1.0);
    assert(atomic_load(&frameLimit) == 120 && !device.paused);

    selection.pid = 0;
    updateResourcePolicy(path, selection, (NSWindow *)game, YES, NO, 1.1);
    assert(atomic_load(&frameLimit) == 30 && device.paused);
    game.visible = NO;
    updateResourcePolicy(path, selection, (NSWindow *)game, NO, NO, 1.2);
    assert(atomic_load(&frameLimit) == 30);
    updateResourcePolicy(path, selection, (NSWindow *)game, NO, NO, 1.5);
    assert(atomic_load(&frameLimit) == 5 && device.pauses == 1);
    updateResourcePolicy(path, selection, (NSWindow *)game, NO, YES, 1.6);
    assert(atomic_load(&frameLimit) == 30 && device.paused);

    game.visible = YES;
    publish(@"1 0 24 2 0");
    updateResourcePolicy(path, selection, (NSWindow *)game, NO, NO, 2.0);
    assert(atomic_load(&frameLimit) == 24 && !device.paused && device.resumes == 1);
    publish(@"1 0 24 2 1");
    updateResourcePolicy(path, selection, (NSWindow *)game, NO, NO, 2.5);
    assert(atomic_load(&frameLimit) == 24 && device.paused);
    publish(@"0 0 24 2 1");
    updateResourcePolicy(path, selection, (NSWindow *)game, NO, NO, 3.0);
    assert(!atomic_load(&frameLimit) && !device.paused);

    publish(@"1 0 24 2 1");
    updateResourcePolicy(path, selection, (NSWindow *)game, NO, NO, 3.5);
    assert(atomic_load(&frameLimit) == 24 && device.paused);
    selection.pid = getpid();
    updateResourcePolicy(path, selection, (NSWindow *)game, YES, NO, 3.6);
    assert(!atomic_load(&frameLimit) && !device.paused);
    updateResourcePolicy(path, selection, (NSWindow *)game, NO, NO, 3.7);
    assert(atomic_load(&frameLimit) == 24 && device.paused);
    assert(unlink(path) == 0);
    updateResourcePolicy(path, selection, (NSWindow *)game, NO, NO, 4.0);
    assert(!atomic_load(&frameLimit) && !device.paused && !library.paused);
    mw_audio_libraries = NULL;
    mockCurrent = NULL;
}

int main(void) {
    @autoreleasepool {
        verifyLivePolicy();
        const char *name = "self.sheep.pacing.test";
        int token;
        assert(notify_register_check(name, &token) == NOTIFY_STATUS_OK);
        atomic_store(&placementToken, token);
        atomic_store(&frameLimit, 30);
        NSObject *primary = [NSObject new];
        NSObject *secondary = [NSObject new];
        uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        atomic_store(&frameLimitExpiry, start + 5 * NSEC_PER_SEC);
        uint64_t last = 0;
        for (int i = 0; i <= 12; ++i) {
            assert(notify_post(name) == NOTIFY_STATUS_OK);
            paceGameFrame(primary);
            MWFrameTimer *timer = objc_getAssociatedObject(primary, &frameTimerKey);
            assert(timer && timer->clock.fps == 30);
            if (i) assert(timer->clock.presented - last >= NSEC_PER_SEC / 30);
            last = timer->clock.presented;
            paceGameFrame(secondary);
        }
        assert(clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - start >= 12 * (NSEC_PER_SEC / 30));
        atomic_store(&frameLimitExpiry, 0);
        paceGameFrame(primary);
        MWFrameTimer *expired = objc_getAssociatedObject(primary, &frameTimerKey);
        assert(expired->clock.fps == 0);
        notify_cancel(token);
    }
}
