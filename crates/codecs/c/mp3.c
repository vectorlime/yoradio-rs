// Interface of minimp3 for Rust; `src/raw.rs` declares the same functions.

#include <stdint.h>
#include <stdlib.h>

#define MINIMP3_IMPLEMENTATION
#define MINIMP3_ONLY_MP3
// The computer runs the same code as the board.
#define MINIMP3_NO_SIMD
#include "minimp3/minimp3.h"

// Null when there is not enough memory.
mp3dec_t* yoradio_mp3_new(void) {
    mp3dec_t* mp3 = calloc(1, sizeof(mp3dec_t));
    if (mp3) mp3dec_init(mp3);
    return mp3;
}

void yoradio_mp3_free(mp3dec_t* mp3) { free(mp3); }

// `data` is a whole frame; `out` holds 2 * 1152 values. Mono becomes stereo. Returns the samples of
// one channel, 0 when the frame is damaged or needs an earlier one that is missing.
uint32_t yoradio_mp3_decode(mp3dec_t* mp3, const uint8_t* data, uint32_t length, int16_t* out, uint32_t* rate) {
    mp3dec_frame_info_t info = {0};
    const int samples = mp3dec_decode_frame(mp3, data, (int)length, out, &info);
    if (samples <= 0) return 0;
    if (info.channels == 1) {
        for (int i = samples; i-- > 0;) out[2 * i] = out[2 * i + 1] = out[i];
    }
    *rate = (uint32_t)info.hz;
    return (uint32_t)samples;
}
