import os,sys
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from fb import FB
f=FB(os.environ['FBEXE'])
r=f('start_song',style='dark liquid',brief='dark and sparse',seed=5);print(r['bpm'],r['key'],r['mix']['loudness_lufs'],[s['name'] for s in r['sections']])
r=f('resample',name='Chop',channel=5,keys=['C4','D#4','G4'],length=16);print(r)
print(f('slice_sample',channel=r['channel'],parts=4))
q=os.path.join(os.environ['FBOUT'],'join.fbeat');print(f('save_song',path=q)['done'])
a=f('listen')['loudness_lufs'];f('open_song',path=q);print(a,f('listen')['loudness_lufs'])
