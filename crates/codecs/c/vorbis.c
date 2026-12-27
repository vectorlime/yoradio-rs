// Interface of Tremor for Rust; `src/vorbis.rs` declares the same functions.

#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

#include "ivorbiscodec.h"
#include "misc.h"

typedef struct {
    vorbis_info      info;
    vorbis_comment   comment;
    vorbis_dsp_state state;
    vorbis_block     block;
    int              started;
} Vorbis;

enum { DAMAGED = -1, NO_MEMORY = -2 };

// Whether Tremor has asked for memory in vain. Its own errors do not tell that from damaged data.
static _Thread_local bool out_of_memory;

// Nothing for an empty block is no failure.
static void* checked(void* block, bool empty) {
    if (!block && !empty) out_of_memory = true;
    return block;
}

void* yoradio_vorbis_malloc(size_t size) { return checked(malloc(size), size == 0); }

void* yoradio_vorbis_calloc(size_t count, size_t size) {
    return checked(calloc(count, size), count == 0 || size == 0);
}

void* yoradio_vorbis_realloc(void* block, size_t size) { return checked(realloc(block, size), size == 0); }

void yoradio_vorbis_free(Vorbis* vorbis) {
    if (vorbis->started) {
        vorbis_block_clear(&vorbis->block);
        vorbis_dsp_clear(&vorbis->state);
    }
    vorbis_comment_clear(&vorbis->comment);
    vorbis_info_clear(&vorbis->info);
    free(vorbis);
}

// Null when there is not enough memory.
Vorbis* yoradio_vorbis_new(void) {
    Vorbis* vorbis = calloc(1, sizeof(Vorbis));
    if (!vorbis) return NULL;
    out_of_memory = false;
    vorbis_info_init(&vorbis->info);
    vorbis_comment_init(&vorbis->comment);
    if (out_of_memory) {
        yoradio_vorbis_free(vorbis);
        return NULL;
    }
    return vorbis;
}

static ogg_packet packet(unsigned char* data, long length, int first) {
    ogg_packet packet = {0};
    packet.packet = data;
    packet.bytes = length;
    packet.b_o_s = first;
    return packet;
}

// One of the three headers, in their order. Returns 0, DAMAGED or NO_MEMORY.
int yoradio_vorbis_header(Vorbis* vorbis, unsigned char* data, uint32_t length, int first) {
    ogg_packet header = packet(data, (long)length, first);
    out_of_memory = false;
    const int result = vorbis_synthesis_headerin(&vorbis->info, &vorbis->comment, &header);
    if (out_of_memory) return NO_MEMORY;
    return result == 0 ? 0 : DAMAGED;
}

// After the headers. Returns the number of channels, DAMAGED or NO_MEMORY.
int yoradio_vorbis_start(Vorbis* vorbis, uint32_t* rate) {
    out_of_memory = false;
    if (vorbis_synthesis_init(&vorbis->state, &vorbis->info) != 0) {
        vorbis_dsp_clear(&vorbis->state);
        return out_of_memory ? NO_MEMORY : DAMAGED;
    }
    vorbis_block_init(&vorbis->state, &vorbis->block);
    vorbis->started = 1;
    *rate = (uint32_t)vorbis->info.rate;
    return vorbis->info.channels;
}

// Returns the samples of one channel or NO_MEMORY; `out` holds twice `capacity` values. Mono becomes
// stereo.
int32_t yoradio_vorbis_decode(Vorbis* vorbis, unsigned char* data, uint32_t length, int16_t* out, uint32_t capacity) {
    ogg_packet    sound = packet(data, (long)length, 0);
    ogg_int32_t** channels;
    out_of_memory = false;
    if (vorbis_synthesis(&vorbis->block, &sound) == 0) vorbis_synthesis_blockin(&vorbis->state, &vorbis->block);
    if (out_of_memory) return NO_MEMORY;
    const int count = vorbis_synthesis_pcmout(&vorbis->state, &channels);
    if (count <= 0) return 0;
    const uint32_t samples = (uint32_t)count < capacity ? (uint32_t)count : capacity;
    const ogg_int32_t* right = vorbis->info.channels > 1 ? channels[1] : channels[0];
    for (uint32_t i = 0; i < samples; i++) {
        out[2 * i] = (int16_t)CLIP_TO_15(channels[0][i] >> 9);
        out[2 * i + 1] = (int16_t)CLIP_TO_15(right[i] >> 9);
    }
    vorbis_synthesis_read(&vorbis->state, count);
    return (int32_t)samples;
}
