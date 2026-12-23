#include "VoiceDSP.h"
#include "sherpa-onnx-c-api.h"
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>
#include <math.h>

#define CAPACITY 131072u
struct LARing { float samples[CAPACITY]; _Atomic uint64_t read, write, dropped; };
LARing *la_ring_create(void) { return calloc(1, sizeof(LARing)); }
void la_ring_destroy(LARing *p) { free(p); }
void la_ring_write(LARing *p, const float *left, const float *right, int32_t stride, int32_t frames) {
  if (!p || !left || stride < 1 || frames < 1) return;
  uint64_t w = atomic_load_explicit(&p->write, memory_order_relaxed);
  uint64_t r = atomic_load_explicit(&p->read, memory_order_acquire);
  if ((uint64_t)frames > CAPACITY - (w-r)) { atomic_fetch_add(&p->dropped, frames); return; }
  for (int32_t i=0; i<frames; ++i) {
    float value = right ? 0.5f * (left[i*stride] + right[i*stride]) : left[i*stride];
    p->samples[(w+i)%CAPACITY] = isfinite(value) ? value : 0;
  }
  atomic_store_explicit(&p->write, w+frames, memory_order_release);
}
int32_t la_ring_read(LARing *p, float *output, int32_t capacity) {
  uint64_t r=atomic_load_explicit(&p->read,memory_order_relaxed), w=atomic_load_explicit(&p->write,memory_order_acquire);
  int32_t n=(int32_t)((w-r) < (uint64_t)capacity ? w-r : (uint64_t)capacity);
  for (int32_t i=0;i<n;++i) output[i]=p->samples[(r+i)%CAPACITY];
  atomic_store_explicit(&p->read,r+n,memory_order_release); return n;
}
uint64_t la_ring_dropped(LARing *p) { return atomic_load(&p->dropped); }
struct LADSP {
  const SherpaOnnxKeywordSpotter *kws;
  const SherpaOnnxOnlineStream *stream;
  const SherpaOnnxVoiceActivityDetector *vad;
  const SherpaOnnxLinearResampler *resampler;
  const SherpaOnnxResampleOut *output;
};
const char *la_runtime_version(void) { return SherpaOnnxGetVersionStr(); }
LADSP *la_dsp_create(const char *directory, const char *keywords, float threshold, int32_t sample_rate) {
  if (!directory || !keywords || threshold < 0.01f || threshold > 0.95f || sample_rate < 8000 || sample_rate > 192000) return NULL;
  char encoder[4096],decoder[4096],joiner[4096],tokens[4096],vad[4096];
  snprintf(encoder,sizeof encoder,"%s/encoder.onnx",directory);
  snprintf(decoder,sizeof decoder,"%s/decoder.onnx",directory);
  snprintf(joiner,sizeof joiner,"%s/joiner.onnx",directory);
  snprintf(tokens,sizeof tokens,"%s/tokens.txt",directory);
  snprintf(vad,sizeof vad,"%s/silero_vad.onnx",directory);
  if (!SherpaOnnxFileExists(encoder)||!SherpaOnnxFileExists(decoder)||!SherpaOnnxFileExists(joiner)||!SherpaOnnxFileExists(tokens)||!SherpaOnnxFileExists(vad)) return NULL;
  LADSP *p=calloc(1,sizeof(LADSP)); if (!p) return NULL;
  SherpaOnnxKeywordSpotterConfig c={0};
  c.feat_config.sample_rate=16000; c.feat_config.feature_dim=80;
  c.model_config.transducer.encoder=encoder; c.model_config.transducer.decoder=decoder; c.model_config.transducer.joiner=joiner;
  c.model_config.tokens=tokens; c.model_config.num_threads=1; c.model_config.provider="cpu";
  c.max_active_paths=4; c.num_trailing_blanks=1; c.keywords_score=1.5f; c.keywords_threshold=threshold;
  c.keywords_buf=keywords; c.keywords_buf_size=(int32_t)strlen(keywords);
  p->kws=SherpaOnnxCreateKeywordSpotter(&c);
  if (p->kws) p->stream=SherpaOnnxCreateKeywordStream(p->kws);
  SherpaOnnxVadModelConfig v={0}; v.sample_rate=16000; v.num_threads=1; v.provider="cpu";
  v.silero_vad.model=vad; v.silero_vad.threshold=0.5f; v.silero_vad.window_size=512;
  v.silero_vad.min_speech_duration=0.10f; v.silero_vad.min_silence_duration=0.35f; v.silero_vad.max_speech_duration=12;
  p->vad=SherpaOnnxCreateVoiceActivityDetector(&v,15);
  p->resampler=SherpaOnnxCreateLinearResampler(sample_rate,16000,0,0);
  if (!p->kws || !p->stream || !p->vad || !p->resampler) { la_dsp_destroy(p); return NULL; }
  return p;
}
void la_dsp_destroy(LADSP *p) {
  if (!p) return;
  if (p->output) SherpaOnnxLinearResamplerResampleFree(p->output);
  if (p->stream) SherpaOnnxDestroyOnlineStream(p->stream);
  if (p->kws) SherpaOnnxDestroyKeywordSpotter(p->kws);
  if (p->vad) SherpaOnnxDestroyVoiceActivityDetector(p->vad);
  if (p->resampler) SherpaOnnxDestroyLinearResampler(p->resampler);
  free(p);
}
void la_dsp_reset(LADSP *p) {
  SherpaOnnxResetKeywordStream(p->kws,p->stream);
  SherpaOnnxVoiceActivityDetectorReset(p->vad);
}
void la_dsp_seed_vad(LADSP *p, const float *samples, int32_t count) {
  SherpaOnnxVoiceActivityDetectorAcceptWaveform(p->vad,samples,count);
}
LAChunk la_dsp_process(LADSP *p, const float *input, int32_t n, int32_t wake, int32_t speech) {
  LAChunk result={0};
  if (p->output) SherpaOnnxLinearResamplerResampleFree(p->output);
  p->output=SherpaOnnxLinearResamplerResample(p->resampler,input,n,0);
  if (!p->output) return result;
  result.samples=p->output->samples; result.count=p->output->n;
  if (speech) {
    SherpaOnnxVoiceActivityDetectorAcceptWaveform(p->vad,result.samples,result.count);
    if (SherpaOnnxVoiceActivityDetectorDetected(p->vad)) result.flags|=2;
    if (!SherpaOnnxVoiceActivityDetectorEmpty(p->vad)) {
      result.flags|=4;
      while (!SherpaOnnxVoiceActivityDetectorEmpty(p->vad)) SherpaOnnxVoiceActivityDetectorPop(p->vad);
    }
  }
  if (wake) {
    SherpaOnnxOnlineStreamAcceptWaveform(p->stream,16000,result.samples,result.count);
    while (SherpaOnnxIsKeywordStreamReady(p->kws,p->stream)) {
      SherpaOnnxDecodeKeywordStream(p->kws,p->stream);
      const SherpaOnnxKeywordResult *r=SherpaOnnxGetKeywordResult(p->kws,p->stream);
      if (r && r->keyword && r->keyword[0]) result.flags|=1;
      SherpaOnnxDestroyKeywordResult(r);
      if (result.flags&1) { SherpaOnnxResetKeywordStream(p->kws,p->stream); break; }
    }
  }
  return result;
}
