#pragma once

#include "../../launcher/minecraft-workspace/src/resource_audio.h"
#include <assert.h>

struct ALCdevice_struct {
    bool supported;
    bool connected;
    bool paused;
    unsigned pauses;
    unsigned resumes;
};

struct ALCcontext_struct {
    MWAudioDevice *device;
};

static MWAudioContext *mockCurrent;

static MWAudioContext *mock_context(void) {
    return mockCurrent;
}

static MWAudioDevice *mock_device(MWAudioContext *context) {
    assert(context == mockCurrent);
    return context->device;
}

static char mock_has_extension(MWAudioDevice *device, const char *extension) {
    assert(mockCurrent && device == mockCurrent->device);
    return strcmp(extension, "ALC_EXT_disconnect") == 0 ||
        (device->supported && strcmp(extension, "ALC_SOFT_pause_device") == 0);
}

static void mock_pause(MWAudioDevice *device) {
    assert(mockCurrent && device == mockCurrent->device);
    device->paused = true;
    ++device->pauses;
}

static void mock_resume(MWAudioDevice *device) {
    assert(mockCurrent && device == mockCurrent->device);
    assert(device->connected);
    device->paused = false;
    ++device->resumes;
}

static void *mock_get_proc(MWAudioDevice *device, const char *name) {
    assert(mockCurrent && device == mockCurrent->device);
    if (strcmp(name, "alcDevicePauseSOFT") == 0) return (void *)mock_pause;
    if (strcmp(name, "alcDeviceResumeSOFT") == 0) return (void *)mock_resume;
    return NULL;
}

static void mock_get_integer(MWAudioDevice *device, int param, int size, int *value) {
    assert(mockCurrent && device == mockCurrent->device);
    assert(param == 0x313 && size == 1);
    *value = device->connected;
}

static MWAudioLibrary mock_library(void) {
    return (MWAudioLibrary){
        .currentContext = mock_context,
        .contextDevice = mock_device,
        .hasExtension = mock_has_extension,
        .getProc = mock_get_proc,
        .getInteger = mock_get_integer,
    };
}
