"""Native daily-tools acceptance; reads plus reversible volume/mute changes restored in finally."""
import json,selectors,subprocess,time
from pathlib import Path
root=Path(__file__).resolve().parents[1]
p=subprocess.Popen([str(root/'native/macos/bin/assistant-bridge')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)
selector=selectors.DefaultSelector();selector.register(p.stdout,selectors.EVENT_READ)
counter=0;checks=[];original=None

def rpc(method,args=None):
    global counter
    counter+=1;ident=str(counter);start=time.perf_counter()
    p.stdin.write(json.dumps({'id':ident,'method':method,'params':args or {}})+'\n');p.stdin.flush()
    while time.perf_counter()-start<12:
        if not selector.select(1):continue
        line=p.stdout.readline()
        if not line:raise RuntimeError('Helper stopped')
        v=json.loads(line)
        if v.get('id')==ident:
            assert v['ok'],v
            return v['result'],round((time.perf_counter()-start)*1000,2)
    raise TimeoutError(method)

def tool(name,args=None):
    result,ms=rpc('tool_execute',{'tool_id':name,'arguments':args or {}})
    checks.append({'tool':name,'status':result['status'],'latency_ms':ms,'verification':result.get('verification')})
    return result

try:
    rpc('catalog',{'rescan':True})
    for name,key in [('app.running.list','apps'),('audio.devices.list','devices'),('media.players.list','players'),('display.list','displays')]:
        result=tool(name);assert result['status']=='completed' and key in result['data'],result
    health=tool('system.health.get');assert health['status']=='completed' and health['data']['memory_bytes']>0
    network=tool('network.status.get');assert network['status']=='completed' and network['data']['internet_connectivity_verified'] is False
    connection,_=rpc('connections_status');assert connection['keep_awake_enabled'] is False
    try:
        for _ in range(2):
            held=tool('system.keep_awake.set',{'enabled':True});assert held['status']=='completed' and held['data']['enabled'] is True
        connection,_=rpc('connections_status');assert connection['keep_awake_enabled'] is True
        assertions=subprocess.run(['/usr/bin/pmset','-g','assertions'],capture_output=True,text=True,check=True).stdout
        assert 'Local Assistant host' in assertions,assertions
    finally:
        released=tool('system.keep_awake.set',{'enabled':False});assert released['status']=='completed' and released['data']['enabled'] is False
    original=tool('audio.volume.get')['data'];volume=original['percent'];muted=original['muted']
    # Test a delta and verify actual state, then restore.
    delta=-1 if volume>0 else 1
    changed=tool('audio.volume.adjust',{'delta_points':delta});assert changed['status']=='completed',changed
    observed=tool('audio.volume.get');assert observed['data']['percent']==volume+delta,observed
    assert tool('audio.mute.set',{'muted':not muted})['status']=='completed'
    assert tool('audio.volume.get')['data']['muted'] is (not muted)
    state=tool('media.state.get');assert state['status'] in {'completed','failed'},state
    calendar=tool('calendar.list');assert calendar['status'] in {'completed','failed'},calendar
    refused=tool('media.pause',{'player_id':'not.a.player'});assert refused['status']=='failed'
    invalid=tool('audio.volume.adjust',{'delta_points':101});assert invalid['status']=='failed'
    unknown=tool('shell.run',{'command':'unused'});assert unknown['status']=='failed'
finally:
    if original is not None:
        rpc('execute',{'tool':'audio.volume.set','percent':original['percent']})
        tool('audio.mute.set',{'muted':original['muted']})
        restored=tool('audio.volume.get')['data'];assert restored['percent']==original['percent'] and restored['muted']==original['muted'],restored
    p.terminate();p.wait(timeout=5)
report={'checks':checks,'volume_and_mute_restored':original is not None,'media_playback_tested':False,'note':'No playback command was sent to a real player; no Automation grant was requested.'}
(root/'research/daily-tools-native-acceptance.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(report,indent=2))
