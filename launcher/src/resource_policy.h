#pragma once

#include <stdbool.h>
#include <stdio.h>

typedef struct {
    int fps;
    bool mute;
} MWResourcePolicy;

typedef struct {
    int active, inactive, hidden;
    bool mute;
} MWResourceSettings;

static inline MWResourceSettings mw_read_resource_settings(const char *path) {
    MWResourceSettings result = {0};
    FILE *file = path ? fopen(path, "r") : NULL;
    if (!file) return result;
    int enabled, active, inactive, hidden, mute;
    int fields = fscanf(file, "%1d %4d %4d %4d %1d", &enabled, &active, &inactive, &hidden, &mute);
    fclose(file);
    if (fields == 5 && enabled == 1 && active >= 0 && active <= 1000 &&
        inactive >= 1 && inactive <= 1000 && hidden >= 1 && hidden <= 1000) {
        result = (MWResourceSettings){active, inactive, hidden, mute == 1};
    }
    return result;
}

static inline MWResourcePolicy mw_resource_policy(MWResourceSettings settings, bool controlled, bool hidden, bool preview) {
    if (controlled) return (MWResourcePolicy){settings.active, false};
    return (MWResourcePolicy){hidden && !preview ? settings.hidden : settings.inactive, settings.mute};
}
