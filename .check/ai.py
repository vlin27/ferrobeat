# Slicing, undo, plugins and every export, through MCP on Windows.
from lib import *
d=os.environ['FBOUT'];j=lambda n:os.path.join(d,n)
s=Song('x',120);s.kit('Boom bap');s.pat('L',32,Kick="X--x----X-------X-x-----X-------",Snare="----X--o-X--X-------X-----o-X---",Hat="x-x-x-x-x-x-x-x-")
f('write_clips',clips=[dict(pattern=0,lane=0,bar=0)])
print(f('export',path=j('loop.flac'),tracks=True),sorted(os.listdir(d)))
for e in('mid','fbeat'): print(f('export',path=j('loop.'+e)))
try: f('export',path=j('loop.flac'));print('OVERWROTE')
except Exception as x: print('refused:',x)
f('clear_song');f('add_channel',name='loop',kind='sample',path=j('loop.flac'))
print(f('slice_sample',channel=0,into_pattern=0,file_bpm=120),f('listen',pattern=0)['loudness_lufs'])
p=f('get_plugins')
while 'instruments' not in p: time.sleep(3);p=f('get_plugins')
print(len(p['instruments']),'instruments',len(p['effects']),'effects')
i=f('add_plugin',plugin='ZamComp',insert=1)['id'];g=lambda:f('get_plugins',id=i,find='thres')['settings']
print(g());f('set_plugin',id=i,settings={'Threshold':.2});print(g());f('undo');time.sleep(1);print('undo',g());f('redo');time.sleep(1);print('redo',g())
