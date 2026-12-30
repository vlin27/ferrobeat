"""Loose and exact requests, and the tools around the song, through the MCP server."""
import sys,os,tempfile,shutil,struct,wave
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from fb import FB
f=FB(sys.argv[1]);T=tempfile.mkdtemp();j=lambda *a:os.path.join(T,*a)
def bad(t,w,**a):
    try: r=f(t,**a)
    except Exception as e:
        assert w in str(e),(w,str(e));return print('ok refused',t,'-',str(e)[:90])
    raise SystemExit(f'{t} should have been refused, said {r}')
g=f('get_app');print({k:g[k] for k in('song_file','unsaved_changes','sound','outputs','buffer')})
print('styles',len(f('get_style')['styles']));q=f('get_style',style='a dark liquid dnb song');print(q['name'],[x['ask'] for x in q['ask_first']['questions']])
bad('start_song','ask them first',style='dnb');bad('start_song','not a style',style='polka',brief='x')
before=f('get_song')
r=f('start_song',style='dark liquid dnb',brief='dark, cold, sparse, 2 minutes, F# minor, piano, room for a voice',key='F# minor',brightness=.2,energy=.6,minutes=2,without=['lead','ride'],sounds={'chords':'Dark pad'},seed=5)
print(r['done'],r['minutes'],r['mix']['loudness_lufs'],r['mix']['limiter_reduction_db']);assert 'lead' not in r['sounds'] and abs(r['mix']['loudness_lufs']-r['mix']['wanted_lufs'])<1
f('undo');a=f('get_song');assert a==before,'one undo brings back the old song';f('redo')
s=f('get_song');ch={c['name']:c for c in s['channels']}
# exact requests
sn=ch['Snare'];v=round(sn['volume']*10**(-2/40),4);f('set_channel',channel=sn['channel'],volume=v)
s2=f('get_song');d=[(x,y) for x,y in zip(s['channels'],s2['channels']) if x!=y];assert len(d)==1 and s['mixer']==s2['mixer'] and s['clips']==s2['clips'],'only the snare changed'
n=len(s2['clips']);f('change_clip',clip=3,bar=100,bars=2);f('change_clip',clip=0,remove=True);assert len(f('get_song')['clips'])==n-1
c=f('copy_channel',channel=sn['channel'],name='Snare layer',notes=True);print(c)
b=f('balance',levels={'Pad':-22},loudness=-12);print({k:b[k] for k in('loudness_lufs','wanted_lufs','limiter_reduction_db')},[t for t in b['tracks'] if t['name']=='Pad'])
assert abs([t for t in b['tracks'] if t['name']=='Pad'][0]['loudness']+22)<1.5
bad('balance','no insert',levels={'Nope':-20})
# files
bad('open_song','unsaved',path=j('x.fbeat'))
if not f('get_app')['song_file']: bad('save_song',"no file yet")
p=j('One – å.fbeat');print(f('save_song',path=p));assert not f('get_app')['unsaved_changes']
f('set_song',bpm=170);k=f('save_song');assert k['old_version'] is None,k
f('start_song',style='house',brief='just make it');bad('save_song','different song')
p2=j('Two.fbeat');f('save_song',path=p2);bad('save_song','Another file',path=p)
f('open_song',path=p);assert f('get_song')['bpm']==170
f('set_song',bpm=171);k=f('save_song');assert os.path.exists(k['old_version']);print('kept',os.path.basename(k['old_version']))
m=j('t.mid');f('export',path=m);i=f('import_midi',path=m);print(i)
# samples
os.makedirs(j('pack','Snares'));w=wave.open(j('pack','Snares','Dusty snare 1.wav'),'wb');w.setnchannels(1);w.setsampwidth(2);w.setframerate(44100);w.writeframes(b''.join(struct.pack('<h',int(9000*(1-i/9000)*(-1)**(i//40))) for i in range(9000)));w.close()
f('set_app',add_sample_folder=j('pack'));x=f('find_samples',find='snare dusty');assert x['found']==1,x;q=f('add_channel',name='Dusty',kind='sample',path=x['files'][0])
bad('set_app','no folder',add_sample_folder=j('nope'))
f('save_sound',channel=0,name='My test sound');bad('save_sound','saved sound with that name',channel=0,name='My test sound');f('add_channel',name='Z',preset='My test sound')
old=f('get_app');assert f('set_app',metronome=True,buffer=1024)['metronome'];print(f('set_app',metronome=False,buffer=old['buffer'] or 0)['sound'])
f('set_app',remove_sample_folder=j('pack'));bad('set_app','There is no output',output='Nope')
print(f('transport',action='silence'));shutil.rmtree(T);print('ALL OK')
