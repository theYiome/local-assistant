"""Original short confirmation tones, generated without external sound assets."""
import math, pathlib, struct, wave
root = pathlib.Path(__file__).resolve().parent.parent / 'native/macos/bin/voice-assets'
root.mkdir(parents=True, exist_ok=True)
for name, notes in {
 'wake':[(660,0.045),(880,0.055)],
 'accepted':[(1175,0.045)],
 'success':[(660,0.065),(990,0.085)],
 'failure':[(440,0.080),(294,0.120)],
 'attention':[(784,0.065),(784,0.065)],
}.items():
 samples=[]
 for frequency,duration in notes:
  count=round(24000*duration)
  for i in range(count):
   envelope=min(1,i/180,(count-1-i)/240)
   samples.append(round(0.28*32767*max(0,envelope)*math.sin(2*math.pi*frequency*i/24000)))
  samples.extend([0]*240)
 with wave.open(str(root/f'{name}.wav'),'wb') as f:
  f.setparams((1,2,24000,0,'NONE','not compressed'))
  f.writeframes(struct.pack('<'+'h'*len(samples),*samples))
