import subprocess,json,os
class FB:
    def __init__(s,exe):
        env=dict(os.environ)
        if 0: env['XDG_RUNTIME_DIR']='/tmp/xdg'
        s.p=subprocess.Popen([exe,'--mcp'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,encoding='utf-8',env=env);s.n=0
        s.rpc('initialize',{'protocolVersion':'2025-06-18','capabilities':{},'clientInfo':{'name':'t','version':'1'}})
        s.p.stdin.write(json.dumps({'jsonrpc':'2.0','method':'notifications/initialized'})+'\n');s.p.stdin.flush()
    def rpc(s,m,p):
        s.n+=1;s.p.stdin.write(json.dumps({'jsonrpc':'2.0','id':s.n,'method':m,'params':p})+'\n');s.p.stdin.flush()
        while 1:
            r=json.loads(s.p.stdout.readline())
            if r.get('id')==s.n:
                if 'error' in r: raise Exception(r['error'])
                return r['result']
    def __call__(s,tool,**a):
        r=s.rpc('tools/call',{'name':tool,'arguments':a});t=r['content'][0]['text']
        if r.get('isError'): raise Exception(f'{tool}: {t}')
        return json.loads(t)

if __name__=='__main__':
    import sys
    f=FB(sys.argv[1]); print('RESULT mcp',str(f('get_app'))[:300])
