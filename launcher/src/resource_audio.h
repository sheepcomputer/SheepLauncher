#pragma once

#include <dlfcn.h>
#include <mach-o/dyld.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <time.h>

typedef struct ALCcontext_struct MWAudioContext;
typedef struct ALCdevice_struct MWAudioDevice;
typedef void (*MWAudioDeviceAction)(MWAudioDevice *);

typedef struct MWPausedAudio {
    struct MWPausedAudio *next;
    MWAudioDevice *device;
    MWAudioContext *context;
    MWAudioDeviceAction resume;
    bool canCheckConnection;
} MWPausedAudio;

typedef struct MWAudioLibrary {
    struct MWAudioLibrary *next;
    void *handle;
    MWAudioContext *(*currentContext)(void);
    MWAudioDevice *(*contextDevice)(MWAudioContext *);
    char (*hasExtension)(MWAudioDevice *, const char *);
    void *(*getProc)(MWAudioDevice *, const char *);
    void (*getInteger)(MWAudioDevice *, int, int, int *);
    MWPausedAudio *paused;
} MWAudioLibrary;

static MWAudioLibrary *mw_audio_libraries;

static bool mw_audio_matches_library(const char *path) {
    const char *name = strrchr(path, '/');
    name = name ? name + 1 : path;
    if (strcasecmp(name, "OpenAL") == 0) return true;
    if (strncasecmp(name, "libopenal.", 10) == 0) {
        name += 10;
    } else if (strncasecmp(name, "openal.", 7) == 0) {
        name += 7;
    } else {
        return false;
    }
    name += strspn(name, "0123456789.");
    return strcasecmp(name, "dylib") == 0 || strcasecmp(name, "jnilib") == 0;
}

static void mw_audio_find_libraries(uint32_t count) {
    for (uint32_t index = 0; index < count; ++index) {
        const char *path = _dyld_get_image_name(index);
        if (!path || !mw_audio_matches_library(path)) continue;
        void *handle = dlopen(path, RTLD_LAZY | RTLD_NOLOAD | RTLD_FIRST);
        if (!handle) continue;

        MWAudioLibrary *existing = mw_audio_libraries;
        while (existing && existing->handle != handle) existing = existing->next;
        if (existing) {
            dlclose(handle);
            continue;
        }

        MWAudioLibrary library = {
            .handle = handle,
            .currentContext = (MWAudioContext *(*)(void))dlsym(handle, "alcGetCurrentContext"),
            .contextDevice = (MWAudioDevice *(*)(MWAudioContext *))dlsym(handle, "alcGetContextsDevice"),
            .hasExtension = (char (*)(MWAudioDevice *, const char *))dlsym(handle, "alcIsExtensionPresent"),
            .getProc = (void *(*)(MWAudioDevice *, const char *))dlsym(handle, "alcGetProcAddress"),
            .getInteger = (void (*)(MWAudioDevice *, int, int, int *))dlsym(handle, "alcGetIntegerv"),
        };
        MWAudioLibrary *entry = library.currentContext && library.contextDevice && library.hasExtension &&
            library.getProc ? malloc(sizeof(library)) : NULL;
        if (!entry) {
            dlclose(handle);
            continue;
        }
        library.next = mw_audio_libraries;
        *entry = library;
        mw_audio_libraries = entry;
    }
}

static void mw_audio_update_library(MWAudioLibrary *library, bool mute) {
    if (!mute && !library->paused) return;
    MWAudioContext *context = library->currentContext();
    MWAudioDevice *device = context ? library->contextDevice(context) : NULL;
    if (!device) return;

    MWPausedAudio **slot = &library->paused;
    while (*slot && (*slot)->device != device) slot = &(*slot)->next;
    MWPausedAudio *paused = *slot;
    if (!mute) {
        if (!paused) return;
        int connected = 1;
        if (paused->canCheckConnection) {
            const int alcConnected = 0x313;
            library->getInteger(device, alcConnected, 1, &connected);
        }
        if (!connected) return;
        paused->resume(device);
        *slot = paused->next;
        free(paused);
        return;
    }

    if (paused && paused->context == context) return;
    if (!library->hasExtension(device, "ALC_SOFT_pause_device")) return;
    MWAudioDeviceAction pause = (MWAudioDeviceAction)library->getProc(device, "alcDevicePauseSOFT");
    MWAudioDeviceAction resume = (MWAudioDeviceAction)library->getProc(device, "alcDeviceResumeSOFT");
    if (!pause || !resume) return;
    if (!paused) {
        paused = calloc(1, sizeof(*paused));
        if (!paused) return;
        *slot = paused;
    }
    pause(device);
    paused->device = device;
    paused->context = context;
    paused->resume = resume;
    paused->canCheckConnection = library->getInteger && library->hasExtension(device, "ALC_EXT_disconnect");
}

static void mw_resource_audio_update(bool mute) {
    static uint64_t nextDiscovery;
    static uint32_t discoveredCount;
    if (mute) {
        uint32_t count = _dyld_image_count();
        uint64_t now = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        if (count != discoveredCount || now >= nextDiscovery) {
            mw_audio_find_libraries(count);
            discoveredCount = count;
            nextDiscovery = now + 2000000000;
        }
    } else {
        nextDiscovery = 0;
    }
    for (MWAudioLibrary *library = mw_audio_libraries; library; library = library->next) {
        mw_audio_update_library(library, mute);
    }
}
