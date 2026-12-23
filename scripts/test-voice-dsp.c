#include "VoiceDSP.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <sys/resource.h>
int main(int argc,char **argv) {
  assert(argc==2);
  LARing *r=la_ring_create(); assert(r);
  float stereo[2560],out[1280];
  for(int i=0;i<1280;i++){stereo[i*2]=0.8f;stereo[i*2+1]=0.2f;}
  for(int pass=0;pass<500;pass++) {
    la_ring_write(r,stereo,stereo+1,2,1280);
    assert(la_ring_read(r,out,1280)==1280);
    for(int i=0;i<1280;i++) assert(fabsf(out[i]-0.5f)<1e-6f);
  }
  assert(la_ring_read(r,out,1280)==0);
  la_ring_write(r,stereo,0,1,131073);
  assert(la_ring_dropped(r)==131073);
  la_ring_destroy(r);
  assert(!la_dsp_create("/missing/voice-assets","▁ME ▁ME @Mimi\n▁ LU LU @Lulu\n",0.25f,48000));
  LADSP *d=la_dsp_create(argv[1],"▁ME ▁ME @Mimi\n▁ LU LU @Lulu\n",0.25f,48000);assert(d);
  float silence[1536]={0};
  long outputs=0;
  clock_t start=clock();
  // 15 minutes of input accelerated offline: exercises streaming buffers and resampling.
  for(int i=0;i<28125;i++) {
    LAChunk chunk=la_dsp_process(d,silence,1536,1,1);
    assert(chunk.flags==0); assert(chunk.count>0 && chunk.count<=512);
    outputs+=chunk.count;
    if(i%1000==0)la_dsp_reset(d);
  }
  assert(labs(outputs-16000L*900)<512);
  la_dsp_destroy(d);
  struct rusage usage;getrusage(RUSAGE_SELF,&usage);
  printf("{\"checks\":\"ring wrap, stereo downmix, overflow, missing assets, 48k to 16k resampling, silence and reset\",\"simulated_seconds\":900,\"cpu_seconds\":%.3f,\"max_rss_bytes\":%ld}\n",(double)(clock()-start)/CLOCKS_PER_SEC,usage.ru_maxrss);
}
