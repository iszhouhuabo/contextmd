#!/usr/bin/env python3
"""Measure the actual native CLI/MCP boundary using only synthetic Markdown."""
import concurrent.futures as cf
import json, os, pathlib, queue, resource, statistics, subprocess, sys, tempfile, threading, time

CLI, MCP = (pathlib.Path(x).resolve() for x in sys.argv[1:3])
SIZES = [int(x) for x in sys.argv[3:]] or [1000, 10000]
def now(): return time.perf_counter()
def elapsed(start): return round((now()-start)*1000,3)
def process_status(pid):
    data=pathlib.Path(f'/proc/{pid}/status').read_text()
    fields={line.split(':')[0]:line.split(':')[1].strip() for line in data.splitlines() if ':' in line}
    stat=pathlib.Path(f'/proc/{pid}/stat').read_text().rsplit(')',1)[1].split()
    return {'rss_kib':int(fields['VmRSS'].split()[0]),'peak_rss_kib':int(fields['VmHWM'].split()[0]),'cpu_s':(int(stat[11])+int(stat[12]))/os.sysconf('SC_CLK_TCK')}
def percentile(values):
    values=sorted(values)
    return {'p50_ms':round(statistics.median(values),3),'p95_ms':round(values[(95*len(values)+99)//100-1],3)}

class Peer:
    def __init__(self, config):
        self.p=subprocess.Popen([str(MCP),'--config',str(config)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
        self.q=queue.Queue(); self.seq=0
        threading.Thread(target=lambda:[self.q.put(x) for x in self.p.stdout],daemon=True).start()
        self.request('initialize',{'protocolVersion':'2025-11-25','capabilities':{},'clientInfo':{'name':'contextmd-benchmark','version':'1'}})
        self.send({'jsonrpc':'2.0','method':'notifications/initialized'})
        assert len(self.request('tools/list',{})['tools'])==7
    def send(self,value):
        self.p.stdin.write(json.dumps(value,ensure_ascii=False)+'\n'); self.p.stdin.flush()
    def request(self,method,params):
        self.seq+=1
        self.send({'jsonrpc':'2.0','id':self.seq,'method':method,'params':params})
        reply=json.loads(self.q.get(timeout=90)); assert reply.get('id')==self.seq and 'error' not in reply,reply
        return reply['result']
    def tool(self,name,args,allow_error=False):
        result=self.request('tools/call',{'name':name,'arguments':args})
        if allow_error:return result
        assert not result.get('isError'),result
        return result.get('structuredContent') or json.loads(result['content'][0]['text'])
    def close(self):
        self.p.stdin.close()
        try:self.p.wait(timeout=10)
        except subprocess.TimeoutExpired:self.p.kill();self.p.wait()
        assert self.p.returncode==0,self.p.stderr.read()
def search(peer,q):
    return peer.tool('search',{'workspace':'fixture','query':q,'phrase':True,'limit':50})
def usage():
    u=resource.getrusage(resource.RUSAGE_CHILDREN)
    return u.ru_utime+u.ru_stime
for n in SIZES:
    with tempfile.TemporaryDirectory(prefix='contextmd-mcp-bench-') as tmp:
        base=pathlib.Path(tmp);root=base/'docs';root.mkdir();state=base/'state';config=base/'registry.json'
        for i in range(n):
            folder=root/f'project-{i//100:03}'
            folder.mkdir(exist_ok=True)
            marker='中文订单状态 English target marker' if i%1000==0 else '常规技术文档 routine documentation'
            (folder/f'doc-{i:05}.md').write_text(f'---\ntags: [test, synthetic]\n---\n# Document {i}\n{marker}\n## Notes\nSynthetic data only.\n')
        config.write_text(json.dumps({'state_dir':str(state),'workspaces':[{'id':'fixture','root':str(root)}]}))
        t=now();cpu0=usage()
        build=subprocess.run([str(CLI),'--config',str(config),'rebuild','fixture'],capture_output=True,text=True,timeout=150,check=True)
        initial_ms=elapsed(t);initial_cpu=round(usage()-cpu0,3)
        init=json.loads(build.stdout);assert init['indexed']==n,init
        peer=Peer(config); other=None
        try:
            t=now();cold=search(peer,'中文订单状态');cold_ms=elapsed(t)
            assert cold['indexed_documents']==n and len(cold['hits'])==n//1000,cold
            warm={}
            for query in ['中文订单状态','English target marker']:
                dur=[]; cpu_before=process_status(peer.p.pid)['cpu_s'];t=now()
                for _ in range(20):
                    start=now();result=search(peer,query);dur.append(elapsed(start))
                    assert len(result['hits'])==n//1000
                wall=now()-t;cpu=process_status(peer.p.pid)['cpu_s']-cpu_before
                warm[query]={**percentile(dur),'batch_cpu_percent':round(cpu/max(.001,wall)*100,1),'hits':len(result['hits'])}
            target='project-000/doc-00001.md';doc=peer.tool('read',{'workspace':'fixture','path':target})
            t=now();peer.tool('patch',{'workspace':'fixture','path':target,'expected_revision':doc['revision'],'old':'routine documentation','new':'incremental unique'})
            write_ms=elapsed(t)
            assert search(peer,'incremental unique')['hits'][0]['path']==target
            (root/target).write_text('# 外部更新\nexternal change marker\n')
            t=now()
            while True:
                hit=search(peer,'external change marker')
                if any(h['path']==target for h in hit['hits']):break
                assert now()-t<12,'incremental watcher timed out';time.sleep(.05)
            external_ms=elapsed(t)
            other=Peer(config)
            with cf.ThreadPoolExecutor(max_workers=2) as ex:
                t=now()
                jobs=[ex.submit(lambda p:[len(search(p,'English target marker')['hits']) for _ in range(10)],p) for p in [peer,other]]
                assert all(j.result()==[n//1000]*10 for j in jobs)
                concurrent_ms=elapsed(t)
                doc=peer.tool('read',{'workspace':'fixture','path':target})
                t=now();jobs=[ex.submit(p.tool,'append',{'workspace':'fixture','path':target,'expected_revision':doc['revision'],'content':f' agent {i}'},True) for i,p in enumerate([peer,other])]
                answers=[j.result() for j in jobs]
                race_ms=elapsed(t)
                assert sum(not r.get('isError',False) for r in answers)==1
                assert sum(r.get('isError',False) for r in answers)==1
            print(json.dumps({'documents':n,'initial_index_ms':initial_ms,'initial_index_cpu_s':initial_cpu,'initial_index_avg_cpu_percent':round(initial_cpu/(initial_ms/1000)*100,1),'cold_mcp_query_ms':cold_ms,'warm_mcp':warm,'mcp_patch_ms':write_ms,'external_update_to_search_ms':external_ms,'concurrent_20_queries_ms':concurrent_ms,'concurrent_write_race_ms':race_ms,'concurrent_write_success':1,'concurrent_write_conflict':1,'mcp_process':process_status(peer.p.pid),'second_mcp_process':process_status(other.p.pid),'index_state_bytes':sum(x.stat().st_size for x in state.rglob('*') if x.is_file())},ensure_ascii=False),flush=True)
        finally:
            if other:other.close()
            peer.close()
