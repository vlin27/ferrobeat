import sys,random,os,time
sys.path.insert(0,'/tmp');sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from fb import FB,json
f=FB(os.environ.get('FBEXE','/root/studio/target/release/ferrobeat'))
class Song:
    def __init__(s,name,bpm,swing=0):
        s.name=name;s.calls=[];s.pats=[];s.clips=[];s.start=time.time()
        f('clear_song');f('set_song',bpm=bpm,swing=swing);s.ch={};s.ins={}
    def kit(s,k):
        r=f('add_kit',kit=k);g=f('get_song')
        for c in g['channels']: s.ch[c['name']]=c['channel'];s.ins[c['name']]=c['insert']
        return r
    def add(s,name,preset,**k):
        fx=k.pop('fx',None);m={x:k.pop(x) for x in('sends','output') if x in k};iv=k.pop('level',None)
        r=f('add_channel',name=name,preset=preset,**k);g=f('get_song')['channels'][-1]
        s.ch[name]=g['channel'];s.ins[name]=g['insert']
        if fx or m or iv is not None:
            if iv is not None:m['volume']=iv
            f('set_mixer',insert=g['insert'],**({'fx':fx} if fx else {}),**m)
    def mix(s,ins_,**k):
        i=ins_ if isinstance(ins_,int) else s.ins[ins_];fx=k.pop('fx',None)
        f('set_mixer',insert=i,**k,**({'fx':fx} if fx else {}))
    def set(s,name,**k): f('set_channel',channel=s.ch[name],**k)
    def balance(s,bar,bars,**t):
        for _ in range(2):
            r=f("listen",bar=bar,bars=bars);out=[]
            for c in r["inserts_after_effects"]:
                n=c["name"]
                if n not in t or c["loudness"] is None: continue
                d=t[n]-c["loudness"];g=f("get_song");v=[m for m in g["mixer"] if m["name"]==n][0]["volume"]
                w=v*10**(d/40);fx={}
                if w>1.25: out.append((n,round(d-40*__import__("math").log10(1.25/v),1)))
                f("set_mixer",insert=c["insert"],volume=max(0.02,min(1.25,w)))
        if out: print("CAPPED",out)
    def pat(s,name,steps,**parts):
        if s.pats: f('add_pattern',name=name,steps=steps)
        else: f('set_pattern',pattern=0,name=name,steps=steps)
        i=len(s.pats);s.pats.append(name);calls=[]
        for c,v in parts.items():
            c=c.replace('_',' ')
            a=dict(pattern=i,channel=s.ch[c])
            if isinstance(v,str): a['hits']=v
            else: a['notes']=[dict(step=n[0],key=n[1],length=n[2],velocity=n[3] if len(n)>3 else .8,**(n[4] if len(n)>4 else {})) for n in v]
            calls.append(dict(tool='write_notes',args=a))
        if calls: f('batch',calls=calls)
        return i
    def change(s,p,c,how,**k): f('change_notes',pattern=p,channel=s.ch[c],change=how,**k)
    def put(s,p,lane,bars,n=None):
        d=dict(pattern=p,lane=lane,bar=bars)
        if n:d['bars']=n
        s.clips.append(d)
    def auto(s,name,setting,pts,lane=None,ins=True):
        a={'insert' if ins else 'channel':(name if isinstance(name,int) else (s.ins if ins else s.ch)[name])}
        if lane is not None:a['lane']=lane
        f('write_automation',setting=setting,points=[dict(bar=b,value=v) for b,v in pts],**a)
    def done(s,save=True):
        f('write_clips',clips=s.clips,replace=True)
        r=f('listen')
        print('==',s.name,'LUFS',r['loudness_lufs'],'peak',r['peak_db'],'limit',r['limiter_reduction_db'],'width',r['stereo_width'],'secs',r['seconds'])
        print({k.split()[0]:v for k,v in r['bands_db_below_whole'].items()}); print(r['strongest_notes'][:7])
        print([(c['name'],c['loudness'],c['peak_db']) for c in r['inserts_after_effects']]);print('bars',[x[1] for x in r['level_by_bar_db']]);print('WARN',r['warnings'])
        if save:
            d=os.environ.get('FBOUT','/tmp/beats/out');os.makedirs(d,exist_ok=True)
            for e in('fbeat','wav'):
                p=f'{d}/{s.name}.{e}'
                if os.path.exists(p):os.remove(p)
                f('export',path=p)
        print('took %.1fs'%(time.time()-s.start))
def ch(step,keys,ln,v=.7): return [(step,k,ln,v) for k in keys]
sl={'slide':True}
