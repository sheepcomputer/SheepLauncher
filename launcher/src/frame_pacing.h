#pragma once

#include <stdint.h>

typedef struct {
    uintptr_t surface;
    int fps;
    uint64_t presented;
} MWFrameClock;

static inline uint64_t mw_frame_wait(MWFrameClock clock, uintptr_t surface, int fps, uint64_t now) {
    if (fps <= 0 || fps != clock.fps || surface != clock.surface || now < clock.presented) return 0;
    uint64_t interval = UINT64_C(1000000000) / (unsigned)fps;
    uint64_t elapsed = now - clock.presented;
    return elapsed < interval ? interval - elapsed : 0;
}
