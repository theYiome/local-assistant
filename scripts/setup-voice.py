"""Fetch pinned native wake/VAD assets. No microphone access or Python runtime in the app."""
import hashlib, io, json, pathlib, shutil, tarfile, urllib.request
ROOT = pathlib.Path(__file__).resolve().parent.parent
CACHE = ROOT / 'target/voice-deps'
DEST = ROOT / 'native/macos/bin'
CACHE.mkdir(parents=True, exist_ok=True)
DEST.mkdir(parents=True, exist_ok=True)
ASSETS = [
 ('static.tar.bz2', 'https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-osx-arm64-static-no-tts-lib.tar.bz2', '3d7f9b8a496694af13d9802c33b8133231e397bdef302f543d19468765e83136'),
 ('kws.tar.bz2', 'https://github.com/k2-fsa/sherpa-onnx/releases/download/kws-models/sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01.tar.bz2', 'f170013b4716e41b62b9bfd809687c207cef798ef9bc6534d524e17af9b6561a'),
 ('silero_vad.onnx', 'https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx', '9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6'),
 ('c-api.h', 'https://raw.githubusercontent.com/k2-fsa/sherpa-onnx/v1.13.8/sherpa-onnx/c-api/c-api.h', '2a1b95084be8fd1deb3228fcad2fd3f7f0258b64582f7402281ec174c7b7f4ce'),
]
for name, url, expected in ASSETS:
 path = CACHE / name
 if not path.exists():
  print('Downloading', name, flush=True)
  data = urllib.request.urlopen(url, timeout=90).read()
 else: data = path.read_bytes()
 if hashlib.sha256(data).hexdigest() != expected: raise SystemExit('Checksum mismatch: ' + name)
 if not path.exists(): path.write_bytes(data)
 if name.endswith('.bz2'):
  with tarfile.open(fileobj=io.BytesIO(data), mode='r:bz2') as archive:
   archive.extractall(CACHE, filter='data')
assets = DEST / 'voice-assets'
assets.mkdir(exist_ok=True)
model = CACHE / 'sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01'
for kind in ('encoder', 'decoder', 'joiner'):
 shutil.copyfile(model / f'{kind}-epoch-12-avg-2-chunk-16-left-64.int8.onnx', assets / f'{kind}.onnx')
for name in ('tokens.txt', 'README.md'):
 shutil.copyfile(model / name, assets / name)
shutil.copyfile(CACHE / 'silero_vad.onnx', assets / 'silero_vad.onnx')
shutil.copyfile(CACHE / 'c-api.h', CACHE / 'sherpa-onnx-c-api.h')
# Old development outputs must not become unused executable bundle resources.
for name in ('libsherpa-onnx-c-api.dylib', 'libonnxruntime.dylib'):
 (DEST / name).unlink(missing_ok=True)
for name, url in (
 ('SHERPA-LICENSE', 'https://raw.githubusercontent.com/k2-fsa/sherpa-onnx/v1.13.8/LICENSE'),
 ('ONNXRUNTIME-LICENSE', 'https://raw.githubusercontent.com/microsoft/onnxruntime/v1.23.2/LICENSE'),
 ('SILERO-LICENSE', 'https://raw.githubusercontent.com/snakers4/silero-vad/master/LICENSE'),
):
 p = assets / name
 if not p.exists(): p.write_bytes(urllib.request.urlopen(url, timeout=30).read())
(assets / 'sources.json').write_text(json.dumps({'sherpa_version':'1.13.8','artifacts':[{'url':u,'sha256':h} for _,u,h in ASSETS]}, indent=2)+'\n')
print('Voice runtime and models ready:', assets)
