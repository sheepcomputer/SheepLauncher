// SPDX-License-Identifier: GPL-3.0-only
// cc -std=c11 -Wall -Wextra -Werror qa/resource-policy.c -o /tmp/resource-policy
#define _POSIX_C_SOURCE 200809L
#include "../launcher/minecraft-workspace/src/frame_pacing.h"
#include "../launcher/minecraft-workspace/src/resource_policy.h"

#include <assert.h>
#include <stdlib.h>
#include <unistd.h>

static MWResourceSettings load(const char *data)
{
    char name[] = "/tmp/sheep-policy-XXXXXX";
    int fd = mkstemp(name);
    assert(fd >= 0);
    FILE *file = fdopen(fd, "w");
    assert(file);
    assert(fputs(data, file) >= 0);
    assert(fclose(file) == 0);
    MWResourceSettings settings = mw_read_resource_settings(name);
    assert(unlink(name) == 0);
    return settings;
}

int main(void)
{
    MWResourceSettings settings = load("1 120 30 5 1\n");
    for (int state = 0; state < 16; ++state) {
        bool active = state & 1;
        bool hidden = state & 2;
        bool preview = state & 4;
        settings.mute = state & 8;
        MWResourcePolicy policy = mw_resource_policy(settings, active, hidden, preview);
        assert(policy.fps == (active ? 120 : hidden && !preview ? 5 : 30));
        assert(policy.mute == (!active && settings.mute));
    }
    assert(mw_resource_policy(load("1 0 30 5 1"), true, false, false).fps == 0);
    MWResourcePolicy disabled = mw_resource_policy(load("0 60 30 5 1"), false, true, false);
    assert(!disabled.fps && !disabled.mute);
    assert(!load("1 0 30 5").inactive);
    assert(!load("1 0 30 0 1").mute);
    assert(!mw_read_resource_settings(NULL).hidden);

    MWFrameClock clock = {1, 5, 1000000000};
    assert(mw_frame_wait(clock, 1, 5, 1050000000) == 150000000);
    assert(!mw_frame_wait(clock, 1, 5, 1200000000));
    assert(!mw_frame_wait(clock, 1, 5, 1300000000));
    assert(!mw_frame_wait(clock, 1, 0, 1010000000));
    assert(!mw_frame_wait(clock, 1, 30, 1010000000));
    assert(!mw_frame_wait(clock, 2, 5, 1010000000));
    return 0;
}
