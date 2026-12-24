// SPDX-License-Identifier: GPL-3.0-only
#import "../launcher/minecraft-workspace/src/game_window_agent.m"
#include <assert.h>

int main(void) {
    @autoreleasepool {
        const char *name = "self.sheep.pacing.test";
        int token;
        assert(notify_register_check(name, &token) == NOTIFY_STATUS_OK);
        atomic_store(&placementToken, token);
        atomic_store(&frameLimit, 30);
        NSObject *primary = [NSObject new];
        NSObject *secondary = [NSObject new];
        uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        atomic_store(&frameLimitExpiry, start + 5 * NSEC_PER_SEC);
        for (int i = 0; i <= 12; ++i) {
            assert(notify_post(name) == NOTIFY_STATUS_OK);
            paceGameFrame(primary);
            paceGameFrame(secondary);
        }
        assert(clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - start >= 12 * (NSEC_PER_SEC / 30));
        notify_cancel(token);
    }
}
