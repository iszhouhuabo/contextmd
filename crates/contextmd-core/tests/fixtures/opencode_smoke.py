"""Local deterministic model fixture; real OpenCode server/CLI, not real inference."""
import argparse, atexit, base64,http.server,json,os,pathlib,secrets,socket,subprocess,tempfile,threading,time,urllib.request,urllib.error,urllib.parse
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument("--opencode",required=True,type=pathlib.Path,help="Path to genuine OpenCode v2 CLI")
parser.add_argument("--mcp",required=True,type=pathlib.Path,help="Path to built contextmd-mcp")
args=parser.parse_args()
opencode=args.opencode.resolve();mcp=args.mcp.resolve()
fixture=tempfile.TemporaryDirectory(prefix="contextmd-opencode-smoke-")
atexit.register(fixture.cleanup)
f=pathlib.Path(fixture.name)
for name in ["home","config/opencode","data","cache","state","project","contextmd-state"]:(f/name).mkdir(parents=True,exist_ok=True)
env={k:v for k,v in os.environ.items() if k in ("PATH","SYSTEMROOT","WINDIR","COMSPEC","PATHEXT","TMP","TEMP","TMPDIR","LANG","LC_ALL")}

for k,v in [('HOME','home'),('XDG_CONFIG_HOME','config'),('XDG_DATA_HOME','data'),('XDG_CACHE_HOME','cache'),('XDG_STATE_HOME','state')]:env[k]=str(f/v)
env['NO_PROXY']='127.0.0.1,localhost';env['no_proxy']=env['NO_PROXY']
password=secrets.token_urlsafe(24);env['OPENCODE_PASSWORD']=password
auth="Basic "+base64.b64encode(("opencode:"+password).encode()).decode()
seen=[]
space=f/("agent-full-space-"+secrets.token_hex(4));space.mkdir()
(space/"项目决策.md").write_text("# 需求\n保留 JSON 配置\n")
fresh_config=f/("agent-full-"+secrets.token_hex(4)+".json")
fresh_config.write_text(json.dumps({"state_dir":str(f/"contextmd-state"),"workspaces":[{"id":"demo","root":str(space)}]},ensure_ascii=False))
def extract_revision(value):
 if isinstance(value,str):
  try:return extract_revision(json.loads(value))
  except (ValueError,TypeError):return None
 if isinstance(value,dict):
  if isinstance(value.get("revision"),str) and len(value["revision"])==64:return value["revision"]
  for item in value.values():
   result=extract_revision(item)
   if result:return result
 if isinstance(value,list):
  for item in value:
   result=extract_revision(item)
   if result:return result
 return None

class Model(http.server.BaseHTTPRequestHandler):
 def log_message(self,*args):pass
 def do_POST(self):
  raw=self.rfile.read(int(self.headers['Content-Length']))
  req=json.loads(raw);tools=[t.get('function',{}).get('name','') for t in req.get('tools',[])]
  msgs=req.get('messages',[]);result_msgs=[m for m in msgs if m.get('role')=='tool']
  phase=len(result_msgs)
  if phase==0 and 'contextmd_search' in tools:
   function='contextmd_search';arguments={'workspace':'demo','query':'JSON','phrase':False,'limit':3}
  elif phase==1 and 'contextmd_read' in tools and '项目决策.md' in json.dumps(result_msgs,ensure_ascii=False):
   function='contextmd_read';arguments={'workspace':'demo','path':'项目决策.md','section':'需求','max_chars':200}
  elif phase==2 and '保留 JSON 配置' in json.dumps(result_msgs,ensure_ascii=False):
   function='contextmd_write';arguments={'workspace':'demo','path':'集成测试.md','content':'# 记录\n旧内容\n'}
  elif phase==3 and extract_revision(result_msgs[-1]):
   function='contextmd_patch';arguments={'workspace':'demo','path':'集成测试.md','section':'记录','expected_revision':extract_revision(result_msgs[-1]),'old':'旧内容','new':'修订内容'}
  elif phase==4 and extract_revision(result_msgs[-1]):
   function='contextmd_append';arguments={'workspace':'demo','path':'集成测试.md','expected_revision':extract_revision(result_msgs[-1]),'content':'本地验证独特标记\n'}
  elif phase==5:
   function='contextmd_list_documents';arguments={'workspace':'demo'}
  elif phase==6:
   function='contextmd_list_workspaces';arguments={}
  elif phase==7:
   function='contextmd_search';arguments={'workspace':'demo','query':'独特标记','phrase':True}
  else:function=None;arguments=None
  valid=phase>=8 and '独特标记' in json.dumps(result_msgs[-1],ensure_ascii=False) and '集成测试.md' in json.dumps(result_msgs[-1],ensure_ascii=False)
  seen.append({'phase':phase,'contextmd_tools':[t for t in tools if t.startswith('contextmd_')],'result_contains_expected':valid,'requested_tool':function})
  self.send_response(200);self.send_header('Content-Type','text/event-stream');self.send_header('Connection','close');self.end_headers()
  def send(delta,reason=None):
   x={'id':'fixture-chat','object':'chat.completion.chunk','created':1,'model':'coder','choices':[{'index':0,'delta':delta,'finish_reason':reason}]}
   self.wfile.write(('data: '+json.dumps(x,ensure_ascii=False)+'\n\n').encode());self.wfile.flush()
  send({'role':'assistant'})
  if function:
   send({'tool_calls':[{'index':0,'id':'call_fixture_'+str(phase),'type':'function','function':{'name':function,'arguments':json.dumps(arguments,ensure_ascii=False)}}]})
   send({},'tool_calls')
  else:
   send({'content':'CONTEXTMD_TOOL_FIXTURE_OK' if valid else 'CONTEXTMD_TOOL_FIXTURE_MISSING'})
   send({},'stop')
  self.wfile.write(b'data: [DONE]\n\n');self.wfile.flush()
httpd=http.server.ThreadingHTTPServer(('127.0.0.1',0),Model);threading.Thread(target=httpd.serve_forever,daemon=True).start()
c={'model':'fixture/coder','mcp':{'servers':{'contextmd':{'type':'local','protocol':'legacy','codemode':False,'command':[str(mcp),'--config',str(fresh_config)]}}},'providers':{'fixture':{'name':'Test fixture','package':'@opencode/ai/providers/openai-compatible','settings':{'baseURL':f'http://127.0.0.1:{httpd.server_port}/v1','apiKey':'local-fixture-only'},'compatibility':{'streamUsage':False},'models':{'coder':{'name':'Fixture','capabilities':{'tools':True,'input':['text'],'output':['text']},'limit':{'context':32768,'output':4096}}}}}}
(f/'project/opencode.json').write_text(json.dumps(c));(f/'config/opencode/opencode.jsonc').write_text(json.dumps(c))
with socket.socket() as s:s.bind(('127.0.0.1',0));port=s.getsockname()[1]
url=f'http://127.0.0.1:{port}';loc='?'+urllib.parse.urlencode({'location[directory]':str(f/'project')})
client=urllib.request.build_opener(urllib.request.ProxyHandler({}))
def req(path):
 try:
  with client.open(urllib.request.Request(url+path+loc,headers={'Authorization':auth}),timeout=12) as r:return r.status,r.read().decode()
 except urllib.error.HTTPError as e:return e.code,e.read().decode()
with open(f/'agent-fixture-server.log','wb') as log:
 p=subprocess.Popen([str(opencode),'serve','--hostname','127.0.0.1','--port',str(port)],cwd=f/'project',env=env,stdout=log,stderr=log)
 try:
  for n in range(45):
   try:
    status,body=req('/api/mcp');print('mcp status',status,body,flush=True)
    if status==200 and '"status":"connected"' in body:break
   except (OSError,urllib.error.URLError):pass
   time.sleep(.4)
  else:raise RuntimeError('MCP did not connect')
  result=subprocess.run([str(opencode),'run','--server',url,'--model','fixture/coder','--format','json','--auto','--archived','Run the synthetic demo workflow using ContextMD: search, read, create, patch, append, list and verify.'],cwd=f/'project',env=env,capture_output=True,text=True,timeout=65)
  print('cli_exit',result.returncode);print('result',result.stdout);print('stderr',result.stderr[-2000:])
  print('fixture_observations',json.dumps(seen,ensure_ascii=False))
  if 'CONTEXTMD_TOOL_FIXTURE_OK' not in result.stdout or not any(s['result_contains_expected'] for s in seen):raise RuntimeError('tool-result proof not seen')
  assert (space/'集成测试.md').read_text()=='# 记录\n修订内容\n本地验证独特标记\n'
  print('actual_file_verified',True)
 finally:
  p.terminate()
  try:p.wait(timeout=8)
  except subprocess.TimeoutExpired:p.kill();p.wait()
  httpd.shutdown()
