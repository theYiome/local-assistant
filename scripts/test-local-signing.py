"""Verify stable cryptographic identity across changed binaries, not TCC consent."""
import json
import pathlib
import re
import subprocess
import tempfile

root = pathlib.Path(__file__).resolve().parent.parent
config = json.loads((pathlib.Path.home()/'.local/share/local-assistant/signing.json').read_text())
identity = config['identity']

def run(*args):
    return subprocess.run(args, check=True, capture_output=True, text=True)

with tempfile.TemporaryDirectory(prefix='local-assistant-signing-test-') as temporary:
    directory = pathlib.Path(temporary)
    requirements, hashes = [], []
    for index in range(2):
        source = directory/f'probe{index}.c'
        binary = directory/f'probe{index}'
        source.write_text(f'int main(void) {{ return {index}; }}\n')
        run('xcrun','clang',str(source),'-o',str(binary))
        run('codesign','--force','--sign',identity,'--timestamp=none','--options','runtime',
            '--identifier','com.yiome.local-assistant.signing-probe',str(binary))
        run('codesign','--verify','--strict',str(binary))
        requirement = run('codesign','-d','-r-',str(binary))
        requirements.append((requirement.stdout+requirement.stderr).split('designated => ')[1].splitlines()[0].strip())
        detail = run('codesign','-dvvv',str(binary)).stderr
        hashes.append(re.search(r'^CDHash=(.+)$',detail,re.MULTILINE)[1])
    assert hashes[0] != hashes[1], 'Probe code did not change'
    assert requirements[0] == requirements[1], f'Rebuild changed designated requirement: {requirements}'
    assert 'cdhash' not in requirements[0].lower(), 'Requirement still depends on binary hash'
    assert identity.lower() in requirements[0].lower(), 'Requirement is not pinned to our certificate'
    for index in range(2):
        run('codesign','--verify','--strict','-R='+requirements[0],str(directory/f'probe{index}'))
    report = {'date':'2026-10-21','identity':identity,'changed_binary_hashes':hashes,
              'designated_requirement':requirements[0],'checks':['different code hashes','identical certificate-bound requirement','both revisions satisfy original requirement'],
              'note':'No TCC database modification. Real permission retention needs a granted app upgrade trial.'}
    (root/'research/stable-signing-regression.json').write_text(json.dumps(report,indent=2)+'\n')
    print(json.dumps(report,indent=2))
