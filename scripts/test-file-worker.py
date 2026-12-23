"""Exercise the signed desktop executable's isolated file mode without starting UI."""
import json, subprocess, tempfile, time
from pathlib import Path
root=Path(__file__).resolve().parents[1]
binary=root/'target/release/local-assistant-desktop'
checks=[]
with tempfile.TemporaryDirectory(prefix='assistant-file-worker-') as temporary:
    folder=Path(temporary);db=folder/'tools.sqlite3';grant=folder/'granted';grant.mkdir()
    (grant/'example.txt').write_text('Fixture: isolated file access works.\n')
    def work(request):
        start=time.perf_counter()
        p=subprocess.run([str(binary),'--file-worker',str(db)],input=json.dumps(request),capture_output=True,text=True,timeout=10,check=True)
        out=json.loads(p.stdout);checks.append({'operation':request['operation'],'tool':request.get('call',{}).get('tool_id'),'status':out['status'],'elapsed_ms':round((time.perf_counter()-start)*1000,2)})
        return out
    def run(tool,args):return work({'operation':'run','id':f'fixture-{len(checks)}','call':{'tool_id':tool,'arguments':args}})
    roots=work({'operation':'grant','path':str(grant)});assert roots['status']=='completed',roots
    ident=roots['data']['roots'][0]['id']
    result=run('file.search',{'query':'example'});assert result['status']=='completed',result
    handle=result['data']['files'][0]['id']
    result=run('file.read',{'file_handle':handle});assert result['detail']=='Fixture: isolated file access works.',result
    created=run('file.create',{'root_id':ident,'name':'new.txt','text':'Created through the worker.'});assert created['status']=='completed',created
    assert (grant/'new.txt').read_text()=='Created through the worker.'
    assert run('clipboard.read',{})['status']=='failed'
    assert work({'operation':'revoke','id':ident})['status']=='completed'
    assert run('file.read',{'file_handle':handle})['status']=='failed'
report={'isolated_database':True,'desktop_executable_worker_mode':True,'grant_search_read_create_revoke':True,'non_file_operation_refused':True,'checks':checks,'ui_started':False}
(root/'research/daily-tools-file-worker-acceptance.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(report,indent=2))
