"""Offline acoustic regression: synthesized files, no microphone or action execution."""
import array, json, math, pathlib, random, subprocess, sys, time, wave
ROOT=pathlib.Path(__file__).resolve().parent.parent
DIR=ROOT/'target/voice-fixtures'; DIR.mkdir(parents=True,exist_ok=True)
BRIDGE=ROOT/'native/macos/bin/assistant-bridge'
rows=[]

def fixture(name,text,voice='Samantha',rate=180,noise=0):
    source=DIR/(name+'-speech.wav')
    subprocess.run(['say','-v',voice,'-r',str(rate),'-o',str(source),'--file-format=WAVE','--data-format=LEI16@16000',text],check=True)
    with wave.open(str(source),'rb') as f:
        assert f.getframerate()==16000 and f.getnchannels()==1
        samples=array.array('h',f.readframes(f.getnframes()))
    samples=array.array('h',[0]*8000)+samples+array.array('h',[0]*16000)
    if noise:
        rng=random.Random(44)
        samples=array.array('h',(max(-32768,min(32767,int(x+rng.gauss(0,noise*32767)))) for x in samples))
    path=DIR/(name+'.wav')
    with wave.open(str(path),'wb') as f:
        f.setparams((1,2,16000,0,'NONE','not compressed')); f.writeframes(samples.tobytes())
    return path

def detect(path,phrase,expected):
    p=subprocess.run([str(BRIDGE),'--wake-test',str(path),phrase],capture_output=True,text=True,check=True)
    result=json.loads(p.stdout); result['expected']=expected
    result['passed']=len(result['wake_positions_seconds'])==expected
    # Noise is characterization, not a promised accuracy gate for these short names.
    result['required']=not path.name.startswith('noise-') or '--strict' in sys.argv
    rows.append(result)

for voice in ('Samantha','Daniel'):
    for rate in (150,190,230):
        for phrase in ('Mimi','Lulu'):
            name=f'{voice}-{rate}-{phrase.replace(" ","-")}'
            path=fixture(name,phrase+', system info',voice,rate)
            detect(path,phrase,1)
            detect(path,"Mimi or Lulu",1)
for index,text in enumerate((
    'Please open Calculator and then close the window.',
    'The computer is on the table next to the monitor.',
    'We have a meeting tomorrow at three in the afternoon.',
    'Set the brightness to sixty percent.',
    'Jarvis was a character in the movie we watched.',
    'It is a beautiful day. Let us listen to some music.',
    'Hey Charlie, could you pass me the cup?',
    'The community has a jar of jam in the cupboard.',
    'I commute to work every morning by train.',
    'Hello customer, please enter your account number.',
    'Meet me at the movie theater.',
    'We need a minimum of three people.',
    'The lemon is yellow and a little sour.',
    'Lou will be here soon.',
    'Hey Computer, system info.',
    'Hey Jarvis, open Calculator.',
)):
    path=fixture('negative-'+str(index),text)
    for phrase in ('Mimi','Lulu','Mimi or Lulu'): detect(path,phrase,0)
for phrase in ('Mimi','Lulu'):
    path=fixture('noise-'+phrase.replace(' ','-'),phrase+', open Calculator',noise=0.015)
    detect(path,phrase,1)
    detect(path,'Mimi or Lulu',1)
# A disabled name must not trigger the single-name selection.
for spoken,configured in [('Mimi','Lulu'),('Lulu','Mimi')]:
    detect(DIR/f'Samantha-190-{spoken}.wav',configured,0)
report={'kind':'Sherpa reference-only characterization; Mimi now uses VAD-gated Apple speech in the app, not measured by this test','date':'2026-10-20','threshold':0.25,'passed':sum(r['passed'] for r in rows),'total':len(rows),'required_passed':sum(r['passed'] for r in rows if r['required']),'required_total':sum(r['required'] for r in rows),'keywords_score':1.5,'results':rows}
(ROOT/'research/voice-acoustic-regression.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps({k:v for k,v in report.items() if k!='results'},indent=2))
for row in rows:
 if not row['passed']: print('FAILED' if row['required'] else 'STRESS MISS',row['file'],row['phrase'],row['wake_positions_seconds'])
raise SystemExit(0 if all(r['passed'] for r in rows if r['required']) else 1)
