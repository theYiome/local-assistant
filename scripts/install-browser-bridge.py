#!/usr/bin/env python3
"""Register this app's native messaging host; extension loading remains an explicit browser action."""
import argparse,json,os,shutil,subprocess,sys
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--browser',choices=['firefox','chromium'],default='firefox');p.add_argument('--extension-id');args=p.parse_args()
if sys.platform!='darwin':p.error('Browser registration currently targets macOS. Windows/Linux host registration is not implemented yet.')
root=Path(__file__).resolve().parents[1]
subprocess.run([str(Path.home()/'.cargo/bin/cargo'),'build','--release','-p','assistant-tools','--bin','browser-host'],cwd=root,check=True)
folder=Path.home()/'Library/Application Support/Local Assistant/Browser'
folder.mkdir(parents=True,exist_ok=True)
host=folder/'browser-host';shutil.copy2(root/'target/release/browser-host',host);host.chmod(0o700)
source=root/'integrations/browser';extension=folder/args.browser;extension.mkdir(exist_ok=True)
shutil.copy2(source/'background.js',extension/'background.js');shutil.copy2(source/f'manifest.{args.browser}.json',extension/'manifest.json')
manifest={'name':'com.yiome.local_assistant','description':'Local Assistant browser bridge','path':str(host),'type':'stdio'}
if args.browser=='firefox':
    manifest['allowed_extensions']=['local-assistant@yiome.local'];dest=Path.home()/'Library/Application Support/Mozilla/NativeMessagingHosts'
else:
    if not args.extension_id:p.error('--extension-id is required for Chromium; use the ID assigned to the unpacked extension')
    if len(args.extension_id)!=32 or not all('a'<=c<='p' for c in args.extension_id):p.error('Invalid Chromium extension ID')
    manifest['allowed_origins']=[f'chrome-extension://{args.extension_id}/'];dest=Path.home()/'Library/Application Support/Google/Chrome/NativeMessagingHosts'
dest.mkdir(parents=True,exist_ok=True);(dest/'com.yiome.local_assistant.json').write_text(json.dumps(manifest,indent=2))
print(f'Extension directory: {extension}')
print('Load manifest.json through Firefox about:debugging (temporary development add-on), or load the directory as an unpacked Chromium extension. Then click its toolbar action on a page to connect and authorize that page.')
