#include "mock.inc"
#include <stdio.h>
#include <unistd.h>

static void verify_mock(void) {
    MWAudioLibrary library = mock_library();
    MWAudioDevice first = {.supported = true, .connected = true};
    MWAudioDevice second = {.supported = true, .connected = true};
    MWAudioDevice unsupported = {.connected = true};
    MWAudioContext firstContext = {&first};
    MWAudioContext replacementContext = {&first};
    MWAudioContext secondContext = {&second};
    MWAudioContext unsupportedContext = {&unsupported};

    assert(mw_audio_matches_library("/foo/libopenal.1.dylib"));
    assert(mw_audio_matches_library("/foo/openal.dylib"));
    assert(!mw_audio_matches_library("/foo/someopenal.dylib"));
    mw_audio_update_library(&library, true);
    mockCurrent = &unsupportedContext;
    mw_audio_update_library(&library, true);
    assert(!unsupported.paused);
    mockCurrent = &firstContext;
    mw_audio_update_library(&library, false);
    assert(first.resumes == 0);
    mw_audio_update_library(&library, true);
    mw_audio_update_library(&library, true);
    assert(first.paused && first.pauses == 1);
    mockCurrent = &replacementContext;
    mw_audio_update_library(&library, true);
    assert(first.paused && first.pauses == 2);
    mockCurrent = NULL;
    mw_audio_update_library(&library, false);
    assert(first.paused && first.resumes == 0);

    mockCurrent = &secondContext;
    mw_audio_update_library(&library, true);
    assert(second.paused && second.pauses == 1);
    second.connected = false;
    mw_audio_update_library(&library, false);
    assert(first.paused && second.paused);
    second.connected = true;
    mw_audio_update_library(&library, false);
    mw_audio_update_library(&library, false);
    assert(!second.paused && second.resumes == 1);
    mockCurrent = &replacementContext;
    mw_audio_update_library(&library, false);
    assert(!first.paused && first.resumes == 1);
    assert(!library.paused);
}

static int64_t device_clock(void (*getClock)(MWAudioDevice *, int, int, int64_t *), MWAudioDevice *device) {
    int64_t current = -1;
    getClock(device, 0x1600, 1, &current);
    assert(current >= 0);
    return current;
}

static void verify_openal(const char *path) {
    assert(setenv("ALSOFT_DRIVERS", "null", 1) == 0);
    mw_resource_audio_update(true);
    void *library = dlopen(path, RTLD_LAZY | RTLD_FIRST);
    if (!library) fprintf(stderr, "%s\n", dlerror());
    assert(library);
    MWAudioDevice *(*openDevice)(const char *) = dlsym(library, "alcOpenDevice");
    MWAudioContext *(*createContext)(MWAudioDevice *, const int *) = dlsym(library, "alcCreateContext");
    char (*makeCurrent)(MWAudioContext *) = dlsym(library, "alcMakeContextCurrent");
    void (*destroyContext)(MWAudioContext *) = dlsym(library, "alcDestroyContext");
    char (*closeDevice)(MWAudioDevice *) = dlsym(library, "alcCloseDevice");
    void *(*getProc)(MWAudioDevice *, const char *) = dlsym(library, "alcGetProcAddress");
    void (*setListener)(int, float) = dlsym(library, "alListenerf");
    void (*getListener)(int, float *) = dlsym(library, "alGetListenerf");
    assert(openDevice && createContext && makeCurrent && destroyContext && closeDevice && getProc &&
        setListener && getListener);

    MWAudioDevice *device = openDevice(NULL);
    assert(device);
    MWAudioContext *context = createContext(device, NULL);
    assert(context && makeCurrent(context));
    void (*getClock)(MWAudioDevice *, int, int, int64_t *) = getProc(device, "alcGetInteger64vSOFT");
    assert(getClock);

    const int alGain = 0x100a;
    setListener(alGain, 0.625f);
    mw_resource_audio_update(true);
    int64_t paused = device_clock(getClock, device);
    usleep(200000);
    assert(device_clock(getClock, device) == paused);
    float gain = 0.0f;
    getListener(alGain, &gain);
    assert(gain == 0.625f);
    setListener(alGain, 0.375f);
    mw_resource_audio_update(false);
    usleep(200000);
    assert(device_clock(getClock, device) > paused);
    getListener(alGain, &gain);
    assert(gain == 0.375f);

    assert(makeCurrent(NULL));
    destroyContext(context);
    assert(closeDevice(device));
    dlclose(library);
}

int main(int argc, char **argv) {
    assert(argc <= 2);
    verify_mock();
    puts("OpenAL pause/resume state checks passed");
    if (argc == 2) {
        verify_openal(argv[1]);
        puts("OpenAL null playback and gain checks passed");
    }
    return 0;
}
