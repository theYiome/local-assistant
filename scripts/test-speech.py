"""Audible native TTS lifecycle regression. No microphone capture or OS actions."""
import json
import os
import pathlib
import selectors
import subprocess
import time

root = pathlib.Path(__file__).resolve().parent.parent
process = subprocess.Popen([str(root / 'native/macos/bin/assistant-bridge')], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
selector = selectors.DefaultSelector()
selector.register(process.stdout, selectors.EVENT_READ)
buffer = b''
counter = 0
speech_events = []


def request(method, params=None):
    global counter, buffer
    counter += 1
    ident = str(counter)
    process.stdin.write((json.dumps({'id': ident, 'method': method, 'params': params or {}}) + '\n').encode())
    process.stdin.flush()
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        while b'\n' in buffer:
            line, buffer = buffer.split(b'\n', 1)
            event = json.loads(line)
            if event.get('event') == 'speech-state':
                assert 'id' not in event, 'Voice identifier collides with RPC response routing'
                speech_events.append(event)
            if event.get('id') == ident:
                assert event['ok'], event
                return event['result']
        if selector.select(timeout=0.2):
            chunk = os.read(process.stdout.fileno(), 8192)
            assert chunk, 'Native helper exited'
            buffer += chunk
    raise TimeoutError(method)


def wait_finished():
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        state = request('voice_status')
        assert not state['capturing'], state
        if not state['speaking']:
            return
        time.sleep(0.1)
    raise AssertionError('TTS never released wake suppression')


try:
    voices = request('speech_voices')
    assert voices and all('quality' in v for v in voices)
    selected = request('speech_configure', {'voice_id':'', 'rate':1.0})
    assert selected['id'] in [v['id'] for v in voices]
    rank = {'standard':1,'enhanced':2,'premium':3}
    assert rank[selected['quality']] == max(rank[v['quality']] for v in voices if v['language']=='en-US')
    request('speak', {'text': 'Local assistant speech test.'})
    assert request('voice_status')['speaking']
    wait_finished()
    long_text = 'This is a long speech test. ' * 12
    request('speak', {'text': long_text})
    time.sleep(0.2)
    request('speak', {'text': 'Replacement speech must finish normally.'})
    assert request('voice_status')['speaking']
    time.sleep(0.2)
    assert request('voice_status')['speaking'], 'Old cancellation cleared replacement speech'
    wait_finished()
    request('speak', {'text': long_text})
    assert request('voice_status')['speaking']
    request('stop_speaking')
    assert not request('voice_status')['speaking']
    assert any(e['speaking'] for e in speech_events)
    assert speech_events[-1]['speaking'] is False
    assert speech_events[-1]['voice_id'] == selected['id']
    report = {'date': '2026-10-20', 'microphone_used': False,
              'selected_voice': selected,
              'last_start_latency_ms': request('speech_status')['start_latency_ms'],
              'checks': ['natural completion releases suppression', 'replacement ignores old cancellation', 'explicit stop releases suppression', 'speech events preserve RPC routing and report start/stop'],
              'note': 'Audible TTS lifecycle integration; human output quality is not assessed.'}
    (root / 'research/voice-speech-regression.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report, indent=2))
finally:
    process.terminate()
    process.wait(timeout=5)
