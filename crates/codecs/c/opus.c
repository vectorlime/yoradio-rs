// Interface of libopus for Rust; `src/opus.rs` declares the same functions.

#include <stddef.h>

#include "opus.h"

// Always stereo at 48 kHz. `gain` in 1/256 dB. Null when there is not enough memory.
OpusDecoder* yoradio_opus_new(int gain) {
    int          error;
    OpusDecoder* decoder = opus_decoder_create(48000, 2, &error);
    if (error != OPUS_OK) return NULL;
    if (opus_decoder_ctl(decoder, OPUS_SET_GAIN(gain)) != OPUS_OK) {
        opus_decoder_destroy(decoder);
        return NULL;
    }
    return decoder;
}

void yoradio_opus_free(OpusDecoder* decoder) { opus_decoder_destroy(decoder); }

// Returns the samples of one channel or a negative error; `out` holds twice `capacity` values.
int yoradio_opus_decode(OpusDecoder* decoder, const unsigned char* data, int length, opus_int16* out, int capacity) {
    return opus_decode(decoder, data, length, out, capacity, 0);
}
