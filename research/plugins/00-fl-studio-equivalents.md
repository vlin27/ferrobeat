# Ferrobeat plugins: every setting, with FL Studio equivalents

Part 2 of the Ferrobeat files. Part 1 explains the song file. Names here are exact: Ferrobeat silently ignores a misspelled name, so copy them.

How to read a line: `name | range | value when left out | what it does`. "log" after a range matters only for automation curves (part 1). A range of `word` means one of the words in the description, spelled exactly so. dB, Hz, seconds, semitones and steps are real units. 16 steps are one bar.

"FL Studio" lines name the nearest FL Studio plugin, so that a recipe you know from FL Studio can be translated. They are near matches, not copies: use the same idea and the same Hz, ms and dB, not the same knob position. FL Studio plugins themselves cannot be put in the file. Names in brackets are from newer FL Studio versions.

## Which plugin for which FL Studio plugin

| FL Studio | Ferrobeat | How near |
|---|---|---|
| 3x Osc, MiniSynth, SimSynth, Wasp, PoiZone, GMS | Synth | Near for subs, simple basses, leads, pads, plucks |
| Sytrus, Harmor, Harmless, Sawer, Morphine, Toxic Biohazard, (FLEX), (Kepler), also Sylenth1, Nexus, Serum | SuperSynth | Near in sound type. Presets do not carry over |
| Transistor Bass, BooBass, 808s from 3x Osc or a Sampler, Reese and wobble patches from Harmor or Sytrus | Bass | Near |
| Fruity DX10, Sytrus used as FM | Fm | Near |
| Plucked! | Pluck | Near |
| FL Keys, DirectWave with pianos, guitars and mallets | Struck | Same role. Ferrobeat's are worked out from measurements, not recordings |
| DirectWave, Soundfont Player with strings, brass, woodwind, choir | Held | Same role |
| Sytrus: Hammond | Organ | Near |
| FL Slayer, Sakura, FL Keys | StringsKeys | Near. Guitars with amplifier, bowed and plucked strings |
| BassDrum, Fruit Kick, Drumaxx, Drumpad, Fruity DrumSynth Live | Drum (one drum per channel) or Drums (a whole kit) | Near |
| FPC | Several Drum or Struck channels, or Drums | Same role |
| Slicex, Fruity Slicer, Fruity Granulizer, Wave Traveller, Sampler channel | SuperSampler | Only with Ferrobeat's own built-in recordings, because the file cannot carry sound |
| Fruity Parametric EQ 2, Fruity 7 Band EQ | Bands, or EqFilter | Near |
| EQUO, Fruity Love Philter | EqFilter | Near |
| Fruity Filter, Fruity Free Filter, Fruity Fast LP | Filter | Near |
| Fruity Compressor | Comp | Near |
| Fruity Limiter (limiter) | Limiter | Near |
| Fruity Limiter (sidechain), Fruity Peak Controller for ducking | Duck | Same result, simpler |
| Maximus, Fruity Multiband Compressor, Soundgoodizer | Multi, or Loudness | Near |
| Transient Processor | Shaper | Near |
| Fruity Soft Clipper | Clipper | Near |
| Fruity Fast Dist, Fruity Blood Overdrive | Drive | Near |
| Fruity WaveShaper, Hardcore, (Distructor) | Distortion | Near |
| Fruity Squeeze | Crush | Near |
| Fruity Reeverb 2, Fruity Reeverb, (LuxeVerb) | Reverb, or EchoRoom | Near |
| Fruity Convolver | EchoRoom, its space | Partly: only built-in spaces |
| Fruity Delay 2, Fruity Delay 3 | Delay | Near |
| Fruity Delay Bank | EchoRoom, its echoes | Near |
| Fruity Chorus, (Vintage Chorus) | Chorus | Near |
| Fruity Phaser | Phaser | Near |
| Fruity Flanger, Fruity Flangus, Gross Beat, Effector | Movement | Near |
| Fruity PanOMatic | Tremolo with trem_pan | Near |
| Fruity Stereo Enhancer, Fruity Stereo Shaper | Width, or Stereo | Near |
| Fruity Send, mixer sends | `sends` of an insert | Same |
| Automation Clip | `curves` in the song | Same |
| Pitcher, Newtone, Vocodex, Fruity Vocoder | Voice | Not needed: these songs are instrumental |

Prefer the plain plugins (Synth, Fm, Drum, Struck, Held, Eq, Comp, Reverb and so on). They take few settings and are hard to get wrong. Use the large ones (Bass, SuperSynth, StringsKeys, SuperSampler, Drums, EqFilter, Loudness, Distortion, Movement, EchoRoom, Stereo) when a sound needs them, best by copying a ready-made sound from section E of part 5 and changing a few values.
