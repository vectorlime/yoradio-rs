// C interface of FAAD for Rust; `src/raw.rs` declares the same functions.

#include <new>

#include "aac_decoder/libfaad/neaacdec.h"

namespace {

struct Aac {
    NeaacDecoder   faad;
    NeAACDecHandle handle = nullptr;
    // What the headers of its frames have in common; negative before the first one.
    int32_t format = -1;

    ~Aac() { close(); }

    void close() {
        if (handle) faad.NeAACDecClose(handle);
        handle = nullptr;
        format = -1;
    }

    // Whether FAAD has run out of memory. Its state is half changed then, so the next frame begins
    // with a new decoder.
    bool exhausted() {
        if (!faad.outOfMemory()) return false;
        close();
        return true;
    }

    // False when there is not enough memory.
    bool open() {
        close();
        handle = faad.NeAACDecOpen();
        if (!handle) return false;
        auto* config = faad.NeAACDecGetCurrentConfiguration(handle);
        config->outputFormat = FAAD_FMT_16BIT;
        config->downMatrix = 1;
        faad.NeAACDecSetConfiguration(handle, config);
        return true;
    }
};

}  // namespace

extern "C" {

enum yoradio_result : uint32_t { YORADIO_GOOD, YORADIO_DAMAGED, YORADIO_UNSUPPORTED, YORADIO_NO_MEMORY };

// Samples of one channel in a frame, its rate and whether the frame could be decoded.
struct yoradio_frame {
    uint32_t       samples;
    uint32_t       rate;
    yoradio_result result;
};

// Null when there is not enough memory.
void* yoradio_aac_new() {
    auto* aac = new (std::nothrow) Aac;
    if (aac && !aac->open()) {
        delete aac;
        return nullptr;
    }
    return aac;
}

void yoradio_aac_free(void* decoder) { delete static_cast<Aac*>(decoder); }

// `data` is an ADTS frame with a complete header; `out` holds 2 * 2048 values. Mono becomes stereo.
yoradio_frame yoradio_aac_decode(void* decoder, uint8_t* data, uint32_t length, int16_t* out) {
    auto* aac = static_cast<Aac*>(decoder);
    // Profile, sample rate and channels. FAAD takes them from the first frame only.
    const int32_t format = (data[2] & 0xFD) << 8 | (data[3] & 0xC0);
    if (aac->format != format) {
        if ((aac->format >= 0 || !aac->handle) && !aac->open()) return {0, 0, YORADIO_NO_MEMORY};
        uint32_t rate = 0;
        uint8_t  channels = 0;
        const int32_t header = aac->faad.NeAACDecInit(aac->handle, data, length, &rate, &channels);
        if (aac->exhausted()) return {0, 0, YORADIO_NO_MEMORY};
        if (header < 0) return {0, 0, YORADIO_UNSUPPORTED};
        aac->format = format;
    }
    NeAACDecFrameInfo info = {};
    void*             pcm = out;
    aac->faad.NeAACDecDecode2(aac->handle, &info, data, length, &pcm, 2 * 2048 * sizeof(int16_t));
    if (aac->exhausted()) return {0, 0, YORADIO_NO_MEMORY};
    if (info.error != 0 || info.channels == 0 || info.channels > 2) return {0, 0, YORADIO_DAMAGED};
    const uint32_t samples = info.samples / info.channels;
    if (info.channels == 1) {
        for (uint32_t i = samples; i-- > 0;) out[2 * i] = out[2 * i + 1] = out[i];
    }
    return {samples, info.samplerate, YORADIO_GOOD};
}

}
