"""Verify the actual signed package, including the microphone regression."""
import pathlib
import plistlib
import subprocess
import sys

root = pathlib.Path(__file__).resolve().parent.parent
bundle = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else root / 'target/release/bundle/macos/Local Assistant.app'
subprocess.run(['codesign', '--verify', '--deep', '--strict', str(bundle)], check=True)
for binary in [bundle / 'Contents/MacOS/local-assistant-desktop', bundle / 'Contents/Resources/native/assistant-bridge']:
    signed = subprocess.run(['codesign', '-d', '--entitlements', '-', '--xml', str(binary)], capture_output=True, check=True)
    entitlements = plistlib.loads(signed.stdout)
    assert entitlements.get('com.apple.security.automation.apple-events') is True, f'{binary.name} lacks Apple Events entitlement'
    assert entitlements.get('com.apple.security.device.audio-input') is True, f'{binary.name} lacks audio-input entitlement'
    assert entitlements.get('com.apple.security.get-task-allow') is not True
    assert entitlements.get('com.apple.security.cs.disable-library-validation') is not True
    signature = subprocess.run(['codesign', '-dv', str(binary)], capture_output=True, text=True, check=True)
    assert 'runtime' in signature.stderr, f'{binary.name}: hardened runtime disabled'
    print(f'{binary.name}: microphone entitlement present; hardened runtime enabled')
info = plistlib.loads((bundle / 'Contents/Info.plist').read_bytes())
assert info['NSMicrophoneUsageDescription'] and info['NSSpeechRecognitionUsageDescription']
print('Bundle signature and audio permission declarations verified.')
