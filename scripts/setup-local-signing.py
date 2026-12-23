"""Create one local code-signing identity; private key stays in login Keychain.

No privacy database edits, global certificate trust changes, or Apple account needed.
This is a local development identity, not a distribution/notarization certificate.
"""
import json
import os
import pathlib
import secrets
import re
import subprocess
import tempfile

root = pathlib.Path.home() / '.local/share/local-assistant'
config = root / 'signing.json'
if config.exists():
    saved = json.loads(config.read_text())
    print(f"Local signing already configured: {saved['name']} ({saved['identity']})")
    raise SystemExit(0)

keychain = pathlib.Path.home() / 'Library/Keychains/login.keychain-db'
name = 'Local Assistant Local Development'
existing = subprocess.run(['security', 'find-identity', '-p', 'codesigning', str(keychain)],
                          capture_output=True, text=True, check=True)
matching = re.findall(r'([A-Fa-f0-9]{40}) "' + re.escape(name) + r'"', existing.stdout)
matching = list(dict.fromkeys(matching))
if len(matching) > 1:
    raise SystemExit('Multiple local signing certificates exist. Select one explicitly before setup.')
with tempfile.TemporaryDirectory(prefix='local-assistant-signing-') as temporary:
    directory = pathlib.Path(temporary)
    os.chmod(directory, 0o700)
    key, cert, archive = [directory / s for s in ('key.pem', 'cert.pem', 'identity.p12')]
    password = secrets.token_urlsafe(32)
    env = {**os.environ, 'LOCAL_ASSISTANT_P12_PASSWORD': password}
    def run(*args, **kwargs):
        return subprocess.run(args, check=True, env=env, **kwargs)
    if matching:
        fingerprint = matching[0]
    else:
        run('openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-sha256',
            '-days', '3650', '-subj', f'/CN={name}/O=Local Assistant Development',
            '-addext', 'basicConstraints=critical,CA:FALSE',
            '-addext', 'keyUsage=critical,digitalSignature',
            '-addext', 'extendedKeyUsage=critical,codeSigning',
            '-keyout', str(key), '-out', str(cert), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        os.chmod(key, 0o600)
        run('openssl', 'pkcs12', '-export', '-inkey', str(key), '-in', str(cert),
            '-name', name, '-out', str(archive), '-passout', 'env:LOCAL_ASSISTANT_P12_PASSWORD',
            '-keypbe', 'PBE-SHA1-3DES', '-certpbe', 'PBE-SHA1-3DES', '-macalg', 'sha1')
        fingerprint = run('openssl', 'x509', '-in', str(cert), '-noout', '-fingerprint', '-sha1',
                          capture_output=True, text=True).stdout.strip().split('=')[1].replace(':', '')
        # Only the system codesign tool is preauthorized; do not use import -A.
        run('security', 'import', str(archive), '-k', str(keychain), '-P', password,
            '-x', '-T', '/usr/bin/codesign')
    # Verify that codesign can use this identity before changing build configuration.
    probe = directory / 'probe'
    probe.write_bytes(pathlib.Path('/usr/bin/true').read_bytes())
    os.chmod(probe, 0o700)
    run('codesign', '--force', '--sign', fingerprint, '--timestamp=none',
        '--identifier', 'com.yiome.local-assistant.signing-probe', str(probe))
    run('codesign', '--verify', '--strict', str(probe))
    root.mkdir(parents=True, exist_ok=True)
    config.write_text(json.dumps({'name':name, 'identity':fingerprint, 'keychain':str(keychain)}, indent=2)+'\n')
    print(f'Configured persistent local identity: {fingerprint}')
    print('Private key imported non-extractably; temporary key material removed on exit.')
