"""Read-only integration check for the persistent macOS adapter. No microphone use."""
import json
import os
import pathlib
import selectors
import subprocess
import time

root = pathlib.Path(__file__).resolve().parent.parent
process = subprocess.Popen([str(root / 'native/macos/bin/assistant-bridge')], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
selector = selectors.DefaultSelector()
selector.register(process.stdout, selectors.EVENT_READ)
counter = 0

def request(method, params=None):
    global counter
    counter += 1
    started = time.perf_counter()
    process.stdin.write(json.dumps({'id': str(counter), 'method': method, 'params': params or {}}) + '\n')
    process.stdin.flush()
    while True:
        if not selector.select(timeout=10):
            raise TimeoutError(method)
        value = json.loads(process.stdout.readline())
        if value.get('id') == str(counter):
            return value, round((time.perf_counter() - started) * 1000, 2)

try:
    catalog, cold = request('catalog', {'rescan': True})
    assert catalog['ok'], catalog
    data = catalog['result']
    assert len(data['apps']) > 0
    ids = [app['id'] for app in data['apps']]
    assert len(set(ids)) == len(ids)
    assert all(os.path.isdir(app['path']) for app in data['apps'])
    info, latency = request('execute', {'tool': 'system.info'})
    assert info['ok'] and info['result']['status'] == 'completed', info
    cached, warm = request('catalog')
    assert cached['result']['apps'] == data['apps']
    for action in [{'tool': 'shell.run', 'command': 'unused'}, {'tool': 'audio.volume.set', 'percent': 101}, {'tool': 'app.open', 'app_id': 'not.installed'}]:
        response, _ = request('execute', action)
        assert response['result']['status'] == 'blocked', response
    unknown, _ = request('not_a_method')
    assert unknown['ok'] is False
    permissions, _ = request('permissions')
    assert permissions['ok']
    assert set(permissions['result']) == {'microphone', 'speech', 'accessibility'}
    assert all(status in {'authorized', 'denied', 'restricted', 'not_determined', 'unknown'} for status in permissions['result'].values())
    voice, _ = request('voice_status')
    assert voice['ok'] and voice['result']['phase'] == 'off' and not voice['result']['capturing'], voice
    assert voice['result']['runtime'] == '1.13.8'
    assert voice['result']['wake_engine'] == 'apple_on_device_vad'
    assert voice['result']['wake_checks'] == 0 and voice['result']['wake_matches'] == 0
    devices, _ = request('voice_devices')
    assert devices['ok'] and all('uid' in d and 'name' in d for d in devices['result'])
    config = {'enabled':False, 'wake_phrase':'Mimi or Lulu', 'sensitivity':0.5, 'audio_feedback':True, 'feedback_volume':0.45, 'input_device':''}
    configured, _ = request('voice_configure',config)
    assert configured['ok'] and not configured['result']['capturing'],configured
    bad_config, _ = request('voice_configure',{**config, 'enabled':True, 'wake_phrase':'unsupported'})
    assert not bad_config['ok'],bad_config
    cancelled, _ = request('execute',{'tool':'system.info','voice_turn':'cancelled'})
    assert cancelled['result']['status']=='blocked',cancelled
    bad_cue, _ = request('feedback',{'cue':'unknown'})
    assert not bad_cue['ok'],bad_cue
    stale, _ = request('voice_result',{'turn_id':'stale','status':'completed'})
    assert stale['ok']
    final, _ = request('voice_status')
    assert not final['result']['capturing'] and final['result']['phase']=='off',final
    speech, _ = request('speech_status')
    assert speech['ok'] and not speech['result']['speaking']
    voices, _ = request('speech_voices')
    assert voices['ok'] and voices['result']
    for config in [{'voice_id':'missing-voice','rate':1.0},{'voice_id':'','rate':2.0}]:
        invalid, _ = request('speech_configure', config)
        assert not invalid['ok'], invalid
    empty, _ = request('speak', {'text':'   '})
    assert not empty['ok']
    invalid_privacy_target, _ = request('open_privacy_settings', {'target': 'https://example.com'})
    assert invalid_privacy_target['ok'] is False
    print(json.dumps({'apps': len(ids), 'capabilities': data['capabilities'], 'permissions': permissions['result'], 'system_info': info['result']['detail'], 'latency_ms': {'cold_catalog': cold, 'cached_catalog': warm, 'system_info': latency}, 'checks': 'catalog paths and IDs, persistent RPC, system information, permission states, invalid tool/percentage/app/method/privacy target rejection; voice off/mute, devices, invalid wake/cue rejection and stale-result isolation'}, indent=2))
finally:
    process.terminate()
    process.wait(timeout=5)
