#!/usr/bin/env python3
"""Actual Claude Code CLI with a local deterministic Anthropic-format fixture.
No vendor inference or real credentials. Isolated config and synthetic content."""
from pathlib import Path
import http.server, json, os, re, subprocess, sys, tempfile, threading, time
claude,mcp=map(lambda x:str(Path(x).resolve()),sys.argv[1:3])
steps=['list_workspaces','write','read','patch','read','append','search','list_documents'];done=[]
class Fixture(http.server.BaseHTTPRequestHandler):
    def log_message(self,*args):pass
    def do_GET(self):
        self.send_response(200);self.send_header('Content-Type','application/json');self.end_headers();self.wfile.write(b'{"data":[]}')
    def do_POST(self):
        request=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        if 'count_tokens' in self.path:
            self.send_response(200);self.send_header('Content-Type','application/json');self.end_headers();self.wfile.write(b'{"input_tokens":100}');return
        if '/messages' not in self.path:
            self.send_error(404);return
        tools=[t.get('name','') for t in request.get('tools',[])]
        step=len(done); block=None
        if step<len(steps):
            name=steps[step]
            tool=next((t for t in tools if 'contextmd' in t and t.endswith(name)),None)
            if tool:
                arguments={'workspace':'demo','path':'示例.md'}
                if name=='list_workspaces':arguments={}
                if name=='write':arguments['content']='# 测试记录\n订单状态'
                if name in ('patch','append'):
                    revs=re.findall(r'\b[a-f0-9]{64}\b',json.dumps(request.get('messages',[])[-6:],ensure_ascii=False))
                    assert revs,'missing read revision'
                    arguments['expected_revision']=revs[-1]
                    if name=='patch':arguments.update(old='订单状态',new='订单状态已更新')
                    else:arguments['content']='\nEnglish marker'
                if name=='search':arguments={'workspace':'demo','query':'English marker','phrase':True}
                if name=='list_documents':arguments={'workspace':'demo'}
                block={'type':'tool_use','id':f'toolu_contextmd_{step:04}','name':tool,'input':arguments};done.append(name);print('REQUEST_TOOL',name,flush=True)
        if block is None:block={'type':'text','text':'CONTEXTMD_NATIVE_TRANSPORT_OK' if len(done)==len(steps) else 'fixture response'}
        stop='tool_use' if block['type']=='tool_use' else 'end_turn'
        message={'id':'msg_contextmd_fixture','type':'message','role':'assistant','model':request.get('model','claude-sonnet-4-6'),'content':[block],'stop_reason':stop,'stop_sequence':None,'usage':{'input_tokens':100,'output_tokens':30,'cache_read_input_tokens':0,'cache_creation_input_tokens':0}}
        self.send_response(200)
        if not request.get('stream'):
            self.send_header('Content-Type','application/json');self.end_headers();self.wfile.write(json.dumps(message,ensure_ascii=False).encode());return
        self.send_header('Content-Type','text/event-stream');self.end_headers()
        def event(kind,**data):
            payload={'type':kind,**data}
            self.wfile.write(('event: '+kind+'\ndata: '+json.dumps(payload,ensure_ascii=False)+'\n\n').encode());self.wfile.flush()
        event('message_start',message={**message,'content':[],'stop_reason':None,'usage':{'input_tokens':100,'output_tokens':0,'cache_read_input_tokens':0,'cache_creation_input_tokens':0}})
        if block['type']=='tool_use':
            event('content_block_start',index=0,content_block={**block,'input':{}})
            event('content_block_delta',index=0,delta={'type':'input_json_delta','partial_json':json.dumps(block['input'],ensure_ascii=False)})
        else:
            event('content_block_start',index=0,content_block={'type':'text','text':''})
            event('content_block_delta',index=0,delta={'type':'text_delta','text':block['text']})
        event('content_block_stop',index=0)
        event('message_delta',delta={'stop_reason':stop,'stop_sequence':None},usage={'output_tokens':30})
        event('message_stop')

with tempfile.TemporaryDirectory(prefix='contextmd-claude-mcp-') as tmp:
    base=Path(tmp);home=base/'home';home.mkdir();project=base/'project';project.mkdir();root=base/'docs';root.mkdir()
    config=base/'registry.json';config.write_text(json.dumps({'state_dir':str(base/'state'),'workspaces':[{'id':'demo','root':str(root)}]}))
    mcp_config=project/'mcp.json';mcp_config.write_text(json.dumps({'mcpServers':{'contextmd':{'type':'stdio','command':mcp,'args':['--config',str(config)]}}}))
    server=http.server.ThreadingHTTPServer(('127.0.0.1',0),Fixture);threading.Thread(target=server.serve_forever,daemon=True).start()
    env={'PATH':os.environ.get('PATH',''),'HOME':str(home),'TMPDIR':str(base),'LANG':'C.UTF-8','CLAUDE_CONFIG_DIR':str(home/'.claude'),'CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC':'1','DISABLE_TELEMETRY':'1','ANTHROPIC_BASE_URL':f'http://127.0.0.1:{server.server_address[1]}','ANTHROPIC_AUTH_TOKEN':'synthetic-local-only'}
    print(subprocess.run([claude,'--version'],env=env,cwd=project,text=True,capture_output=True,timeout=20).stdout,flush=True)
    cmd=[claude,'-p','Run the synthetic ContextMD MCP test.','--model','claude-sonnet-4-6','--strict-mcp-config','--mcp-config',str(mcp_config),'--tools','','--allowedTools',','.join('mcp__contextmd__'+s for s in set(steps)),'--output-format','stream-json','--verbose']
    result=subprocess.run(cmd,env=env,cwd=project,text=True,capture_output=True,timeout=150)
    print('CLIENT_EXIT',result.returncode,flush=True);print(result.stdout[-20000:],result.stderr[-3000:],flush=True)
    assert result.returncode==0 and done==steps,done
    assert (root/'示例.md').read_text()=='# 测试记录\n订单状态已更新\nEnglish marker'
    print('PASS: actual Claude Code MCP transport, exact bytes; deterministic fixture, no vendor inference',flush=True)
    server.shutdown()
