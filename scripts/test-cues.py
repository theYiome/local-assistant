"""Explicit audible confirmation playback test. No microphone capture or OS actions."""
import json, os, pathlib, selectors, subprocess, time
root=pathlib.Path(__file__).resolve().parent.parent
p=subprocess.Popen([str(root/'native/macos/bin/assistant-bridge')],stdin=subprocess.PIPE,stdout=subprocess.PIPE)
selector=selectors.DefaultSelector();selector.register(p.stdout,selectors.EVENT_READ)
cues=['wake','accepted','success','failure','attention'];played=[];replies=[];buffer=b''
try:
 for cue in cues:
  p.stdin.write((json.dumps({'id':cue,'method':'feedback','params':{'cue':cue,'preview':True}})+'\n').encode())
 p.stdin.flush(); deadline=time.monotonic()+8
 while time.monotonic()<deadline and (len(played)<5 or len(replies)<5):
  for _,_ in selector.select(timeout=0.5):
   chunk=os.read(p.stdout.fileno(),8192)
   if not chunk: raise RuntimeError('Audio helper stopped')
   buffer+=chunk
   while b'\n' in buffer:
    line,buffer=buffer.split(b'\n',1);event=json.loads(line)
    if 'id' in event:
     assert event['ok'],event
     replies.append(event['id'])
    if event.get('event')=='feedback':played.append(event['cue'])
 assert played==cues,(played,replies)
 report={'date':'2026-10-20','playback_started':played,'requests_accepted':replies,'microphone_used':False,'note':'AVAudioPlayer accepted all five sounds; human audibility and preference are not established by this test.'}
 (root/'research/voice-cue-regression.json').write_text(json.dumps(report,indent=2)+'\n')
 print(json.dumps(report,indent=2))
finally:
 p.terminate();p.wait(timeout=5)
