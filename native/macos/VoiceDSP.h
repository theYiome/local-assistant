// Platform-neutral C boundary. Only la_ring_write runs on the audio callback.
#pragma once
#include <stdint.h>
typedef struct LARing LARing;
typedef struct LADSP LADSP;
typedef struct { const float *samples; int32_t count; int32_t flags; } LAChunk;
LARing *la_ring_create(void);
void la_ring_destroy(LARing *ring);
void la_ring_write(LARing *ring, const float *left, const float *right, int32_t stride, int32_t frames);
int32_t la_ring_read(LARing *ring, float *output, int32_t capacity);
uint64_t la_ring_dropped(LARing *ring);
LADSP *la_dsp_create(const char *directory, const char *keywords, float threshold, int32_t sample_rate);
void la_dsp_destroy(LADSP *dsp);
void la_dsp_reset(LADSP *dsp);
void la_dsp_seed_vad(LADSP *dsp, const float *samples, int32_t count);
LAChunk la_dsp_process(LADSP *dsp, const float *samples, int32_t count, int32_t detect_wake, int32_t detect_speech);
const char *la_runtime_version(void);
