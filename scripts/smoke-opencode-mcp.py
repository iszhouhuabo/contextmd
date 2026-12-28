#!/usr/bin/env python3
"""Real OpenCode v2 CLI + deterministic localhost model fixture + actual MCP files.
No model inference, account credentials, or personal documents."""
from pathlib import Path
import http.server, json, os, re, secrets, socket, subprocess, sys, tempfile, threading, time, urllib.request
oc,mcp=map(lambda s:str(Path(s).resolve()),sys.argv[1:3])
steps=['list_workspaces','write','read','patch','read','append','search','list_documents']
results=[]
class Fixture(http.server.BaseHTTPRequestHandler):
    def log_message(self,*args): pass
    def do_GET(self):
        raw=json.dumps({'object':'list','data':[{'id':'fixture-model','object':'model'}]}).encode()
        self.send_response(200);self.send_header('Content-Type','application/json');self.end_headers();self.wfile.write(raw)
    def do_POST(self):
        obj=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        if not self.path.endswith('/chat/completions'):
            self.send_error(404);return
        tools=[x.get('function',{}).get('name','') for x in obj.get('tools',[])]
        messages=obj.get('messages',[])
        # Only requests exposing ContextMD tools participate in the sequence.
        available={name:next((t for t in tools if t.endswith(name) and 'contextmd' in t.lower()),None) for name in steps}
        step=len(results)
        if step and any(available.values()):
            last=[m for m in messages if m.get('role')=='tool']
            if last: print('RESULT_STEP',step,json.dumps(last[-1],ensure_ascii=False)[:1000],flush=True)
        call=None
        if step<len(steps) and available.get(steps[step]):
            name=steps[step]
            args={'workspace':'demo','path':'示例.md'}
            if name=='list_workspaces':args={}
            if name=='write':args['content']='# 测试记录\n订单状态'
            if name in ('patch','append'):
                revs=re.findall(r'\b[a-f0-9]{64}\b',json.dumps(messages[-8:],ensure_ascii=False))
                assert revs, 'missing read revision'
                args['expected_revision']=revs[-1]
                if name=='patch':args.update(old='订单状态',new='订单状态已更新')
                else:args['content']='\nEnglish marker'
            if name=='search':args={'workspace':'demo','query':'English marker','phrase':True}
            if name=='list_documents':args={'workspace':'demo'}
            call={'id':f'call_{step}','type':'function','function':{'name':available[name],'arguments':json.dumps(args,ensure_ascii=False)}}
            results.append(name);print('REQUEST_TOOL',name,flush=True)
        else:
            if any(available.values()) and len(results)<len(steps):
                print('MISSING_TOOL',steps[step],tools,flush=True)
        message={'role':'assistant','content':None if call else ('CONTEXTMD_NATIVE_TRANSPORT_OK' if len(results)==len(steps) else 'fixture response')}
        if call:message['tool_calls']=[call]
        if not obj.get('stream'):
            payload={'id':'chatcmpl-contextmd-fixture','object':'chat.completion','created':int(time.time()),'model':'fixture-model','choices':[{'index':0,'message':message,'finish_reason':'tool_calls' if call else 'stop'}],'usage':{'prompt_tokens':100,'completion_tokens':40,'total_tokens':140}}
            raw=json.dumps(payload).encode();self.send_response(200);self.send_header('Content-Type','application/json');self.end_headers();self.wfile.write(raw);return
        self.send_response(200);self.send_header('Content-Type','text/event-stream');self.send_header('Cache-Control','no-cache');self.end_headers()
        def event(delta, finish=None):
            payload={'id':'chatcmpl-contextmd-fixture','object':'chat.completion.chunk','created':int(time.time()),'model':'fixture-model','choices':[{'index':0,'delta':delta,'finish_reason':finish}]}
            self.wfile.write(('data: '+json.dumps(payload,ensure_ascii=False)+'\n\n').encode());self.wfile.flush()
        event({'role':'assistant'})
        if call:event({'tool_calls':[{'index':0,**call}]})
        else:event({'content':message['content']})
        event({},'tool_calls' if call else 'stop')
        self.wfile.write(b'data: [DONE]\n\n');self.wfile.flush()

with tempfile.TemporaryDirectory(prefix='contextmd-opencode-mcp-') as tmp:
    base=Path(tmp);home=base/'home';home.mkdir();project=base/'project';project.mkdir();root=base/'docs';root.mkdir()
    config=base/'registry.json';config.write_text(json.dumps({'state_dir':str(base/'state'),'workspaces':[{'id':'demo','root':str(root)}]}))
    server=http.server.ThreadingHTTPServer(('127.0.0.1',0),Fixture)
    threading.Thread(target=server.serve_forever,daemon=True).start()
    port=server.server_address[1]
    (project/'opencode.json').write_text(json.dumps({
      'model':'contextmdfixture/fixture-model',
      'providers':{'contextmdfixture':{'name':'Local test fixture','package':'@opencode/ai/providers/openai-compatible','settings':{'baseURL':f'http://127.0.0.1:{port}/v1','apiKey':'synthetic-no-secret'},'models':{'fixture-model':{'name':'Fixture','limit':{'context':65536,'output':8192},'tools':True}}}},
      'mcp':{'servers':{'contextmd':{'type':'local','protocol':'legacy','codemode':False,'command':[mcp,'--config',str(config)]}}}
    }))
    env={'PATH':os.environ.get('PATH',''),'HOME':str(home),'TMPDIR':str(base),'LANG':'C.UTF-8',
         'XDG_CONFIG_HOME':str(home/'config'),'XDG_DATA_HOME':str(home/'data'),'XDG_CACHE_HOME':str(home/'cache'),'XDG_STATE_HOME':str(home/'state'),'OPENCODE_DISABLE_AUTOUPDATE':'1','OPENCODE_DISABLE_TELEMETRY':'1'}
    print(subprocess.run([oc,'--version'],env=env,cwd=project,text=True,capture_output=True,timeout=20).stdout,flush=True)
    # V2 catalogs are asynchronous. Wait for the real server's MCP status
    # before submitting a prompt, rather than interpreting an empty tool list.
    with socket.socket() as sock:
        sock.bind(('127.0.0.1',0)); oc_port=sock.getsockname()[1]
    oc_url=f'http://127.0.0.1:{oc_port}'
    # Local V2 API requires its own ephemeral server password, not a model or account credential.
    password=secrets.token_hex(24)
    env.update(OPENCODE_SERVER_USERNAME='opencode',OPENCODE_SERVER_PASSWORD=password,OPENCODE_USERNAME='opencode',OPENCODE_PASSWORD=password)
    with (base/'opencode-server.log').open('w+') as logs:
        service=subprocess.Popen([oc,'serve','--hostname','127.0.0.1','--port',str(oc_port)],cwd=project,env=env,stdout=logs,stderr=logs)
        try:
            deadline=time.monotonic()+50; status=""
            connected=False
            while time.monotonic()<deadline:
                try:
                    check=subprocess.run([oc,'mcp','list','--server',oc_url],cwd=project,env=env,text=True,capture_output=True,timeout=10)
                    status=check.stdout+check.stderr
                    plain=re.sub(r"\x1b\[[0-9;]*[mK]","",status)
                    connected=any('contextmd' in line.lower() and re.search(r'\bconnected\b',line,re.I) for line in plain.splitlines())
                    if connected: break
                except subprocess.TimeoutExpired: pass
                time.sleep(.4)
            print('MCP_STATUS',status,flush=True)
            assert connected,status
            native=subprocess.run([oc,'run','--server',oc_url,'--model','contextmdfixture/fixture-model','--format','json','Run the synthetic ContextMD MCP tool integration test.'],cwd=project,env=env,text=True,capture_output=True,timeout=160)
        finally:
            service.terminate()
            try:service.wait(timeout=5)
            except subprocess.TimeoutExpired:service.kill();service.wait()
            logs.seek(0); print('SERVER_LOG',logs.read()[-1800:],flush=True)
    print('CLIENT_EXIT',native.returncode,flush=True)
    print(native.stdout[-18000:],native.stderr[-3000:],flush=True)
    assert native.returncode==0 and results==steps,results
    assert (root/'示例.md').read_text()=='# 测试记录\n订单状态已更新\nEnglish marker'
    print('PASS: actual OpenCode tool transport and exact on-disk bytes, deterministic fixture, not LLM inference',flush=True)
    server.shutdown()
