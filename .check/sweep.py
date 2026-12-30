import sys,time,json
import os;sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from fb import FB
f=FB(os.environ['FBEXE'])
ss=[s['name'] for s in f('get_style')['styles']]
if len(sys.argv)>1: ss=[s for s in ss if sys.argv[1].lower() in s.lower()]
for s in ss:
  for seed in ((int(sys.argv[2]),) if len(sys.argv)>2 else (1,)):
    t=time.time();r=f('start_song',style=s,brief='just make it',seed=seed);d=time.time()-t;m=r['mix']
    print(f"{s} #{seed} {r['bpm']} {r['key']} {r['minutes']}min {d:.0f}s LUFS {m['loudness_lufs']}/{m['wanted_lufs']} lim {m['limiter_reduction_db']} off:",[(x['name'],x['loudness'],x['wanted'],x['volume']) for x in m['tracks'] if 'wanted' in x],m.get('silent_there_so_unchanged',''))
    if 1:
      a=m['measured_bars'];l=f('listen',bar=a[0],bars=8);print('   width',l['stereo_width'],list(l['bands_db_below_whole'].values()),l['warnings'])
