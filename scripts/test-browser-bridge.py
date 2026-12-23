"""Exercise the native messaging protocol with a synthetic extension and isolated database."""
import json,os,selectors,sqlite3,struct,subprocess,tempfile,time
from pathlib import Path
root=Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory() as folder:
 db=Path(folder)/'tools.sqlite3'
 env={**os.environ,'LOCAL_ASSISTANT_TOOLS_DB':str(db)}
 p=subprocess.Popen([str(root/'target/debug/browser-host')],env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
 selector=selectors.DefaultSelector();selector.register(p.stdout,selectors.EVENT_READ)
 def read():
  assert selector.select(5),'Host response timed out'
  header=p.stdout.read(4);assert len(header)==4
  return json.loads(p.stdout.read(struct.unpack('<I',header)[0]))
 def send(v):
  body=json.dumps(v).encode();p.stdin.write(struct.pack('<I',len(body))+body);p.stdin.flush()
 try:
  assert read()=={'type':'ready'}
  send({'type':'hello','browser':'synthetic acceptance fixture'})
  conn=sqlite3.connect(db,timeout=3)
  deadline=time.monotonic()+3
  while not conn.execute("SELECT 1 FROM cache WHERE key='browser:connected'").fetchone():
   assert time.monotonic()<deadline;time.sleep(.02)
  now=int(time.time()*1000)
  conn.execute('INSERT INTO browser_jobs(id,body,expires) VALUES(?,?,?)',('read-1',json.dumps({'tool_id':'browser.tabs.list','arguments':{}}),now+5000));conn.commit()
  request=read();assert request['id']=='read-1' and request['call']['tool_id']=='browser.tabs.list'
  send({'id':'read-1','ok':True,'data':{'tabs':[{'tab_handle':'1:https%3A%2F%2Fexample.com','title':'Example'}]}})
  deadline=time.monotonic()+3
  while True:
   row=conn.execute("SELECT state,result FROM browser_jobs WHERE id='read-1'").fetchone()
   if row[0]=='done':break
   assert time.monotonic()<deadline;time.sleep(.02)
  assert json.loads(row[1])['data']['tabs'][0]['title']=='Example'
  for ident,state,expires in [('expired','pending',now-1),('cancelled','cancelled',now+5000)]:
   conn.execute('INSERT INTO browser_jobs(id,body,expires,state) VALUES(?,?,?,?)',(ident,'{}',expires,state))
  conn.commit();assert not selector.select(.3),'Expired/cancelled job was dispatched'
  report={'native_messaging_framing':True,'isolated_database':True,'request_response_roundtrip':True,'expired_and_cancelled_jobs_not_dispatched':True,'real_browser_permissions_tested':False}
  (root/'research/daily-tools-browser-acceptance.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
 finally:p.terminate();p.wait(timeout=3)
