//! MIDI file import and export.

use crate::auto::{Curve, Point, Target, Tempo, setting};
use crate::engine::Song;
use crate::model::*;
use midly::num::{u4, u7, u15, u24, u28};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};
use std::collections::BTreeMap;

const DRUMS: u8 = 9; // channel 10, counting from 1

fn drum_of(key: u8) -> DrumKind {
    use DrumKind::*;
    match key {
        35 | 36 => Kick,
        38 | 40 => Snare,
        37 => Rim,
        39 => Clap,
        41 | 43 | 45 | 47 | 48 | 50 => Tom,
        46 => OpenHat,
        49 | 52 | 55 | 57 => Crash,
        51 | 53 | 59 => Ride,
        56 => Cowbell,
        60..=66 => Conga,
        54 | 69 | 70 | 82 => Shaker,
        _ => Hat,
    }
}
fn drum_key(k: DrumKind) -> u8 {
    use DrumKind::*;
    match k {
        Kick => 36,
        Snare => 38,
        Clap | Snap => 39,
        Hat | Vinyl => 42,
        OpenHat => 46,
        Ride => 51,
        Crash => 49,
        Tom => 47,
        Conga => 63,
        Rim => 37,
        Cowbell => 56,
        Shaker => 70,
    }
}

/// Adds a file's notes to the song: new channels, and patterns of up to 16 bars on one free lane.
/// Returns how many channels it added.
pub fn import(p: &mut Project, bytes: &[u8]) -> Result<usize, String> {
    let smf = Smf::parse(bytes).map_err(|e| format!("Not a valid MIDI file: {e}"))?;
    let Timing::Metrical(ppq) = smf.header.timing else {
        return Err("This MIDI file counts in film frames, which is not supported.".into());
    };
    let scale = |t: u64| (t as f64 * PPQ as f64 / (ppq.as_int().max(1)) as f64).round().min(MAX_TICK as f64) as u32;
    let mut tempos: Vec<(u32, f32)> = vec![];
    let mut meter = None;
    // One part for each track and MIDI channel, and for each kind of drum.
    let mut parts: BTreeMap<(usize, u8, u8), (String, Option<DrumKind>, Vec<Note>)> = BTreeMap::new();
    for (ti, track) in smf.tracks.iter().enumerate() {
        let mut now = 0u64;
        let mut title = String::new();
        let mut held: BTreeMap<(u8, u8), Vec<(u64, u8)>> = BTreeMap::new();
        let mut add = |title: &str, (ch, key): (u8, u8), from: u64, vel: u8, to: u64| {
            let kind = (ch == DRUMS).then(|| drum_of(key));
            let slot = kind.map_or(0, |k| k as u8 + 1);
            let part = parts.entry((ti, ch, slot)).or_insert_with(|| {
                let name = match (kind, title.is_empty()) {
                    (Some(k), _) => format!("{k:?}"),
                    (None, true) => format!("Track {}", ti + 1),
                    (None, false) => title.into(),
                };
                (name, kind, vec![])
            });
            let (start, vel) = (scale(from), vel as f32 / 127.0);
            part.2.push(match kind {
                Some(_) => Note::new(start, STEP, STEP_KEY, vel),
                None => Note::new(start, scale(to).saturating_sub(start).max(1), key, vel),
            });
        };
        for e in track {
            now += e.delta.as_int() as u64;
            match e.kind {
                TrackEventKind::Meta(MetaMessage::TrackName(n)) => title = String::from_utf8_lossy(n).trim().into(),
                TrackEventKind::Meta(MetaMessage::Tempo(us)) if us.as_int() > 0 => {
                    tempos.push((scale(now), (60e6 / us.as_int() as f32).clamp(20.0, 400.0)));
                }
                TrackEventKind::Midi { channel, message } => {
                    let ch = channel.as_int();
                    let (key, vel) = match message {
                        MidiMessage::NoteOn { key, vel } => (key.as_int(), vel.as_int()),
                        MidiMessage::NoteOff { key, .. } => (key.as_int(), 0),
                        _ => continue,
                    };
                    let on = held.entry((ch, key)).or_default();
                    if vel > 0 {
                        on.push((now, vel));
                    } else if !on.is_empty() {
                        let (from, vel) = on.remove(0);
                        add(&title, (ch, key), from, vel, now);
                    }
                }
                TrackEventKind::Meta(MetaMessage::TimeSignature(n, d, ..)) => {
                    // Only the first counts, since a song here has one.
                    if let (None, Some(m)) = (meter, 1u32.checked_shl(d as u32).and_then(|d| Meter::new(n as u32, d))) {
                        meter = Some(m);
                    }
                }
                _ => {}
            }
        }
        // Notes that are never let go last to the end of their track.
        for (at, on) in held {
            on.into_iter().for_each(|(from, vel)| add(&title, at, from, vel, now));
        }
    }
    if parts.is_empty() {
        return Err("This MIDI file has no notes.".into());
    }
    if p.channels.len() + parts.len() > MAX_CHANNELS {
        return Err(format!("That would go over the limit of {MAX_CHANNELS} channels."));
    }
    if let Some(m) = meter {
        p.set_meter(m);
    }
    tempos.sort_by_key(|t| t.0);
    if let Some(&(_, b)) = tempos.first() {
        p.bpm = b;
        p.curves.retain(|c| c.target != Target::Tempo);
    }
    tempos.dedup_by_key(|t| t.1);
    let climb = (tempos.len() > 1).then(|| {
        let s = setting(p, &Target::Tempo);
        let height = |v: f32| s.as_ref().map_or(0.0, |s| s.range.height(v));
        tempos.iter().map(|&(tick, v)| Point { tick, value: height(v), hold: true }).collect::<Vec<_>>()
    });
    let bar = p.meter.bar();
    let most = (PATTERN_STEPS / p.meter.steps()).min(16) * bar;
    let count = parts.len();
    let end = parts.values().flat_map(|x| &x.2).map(|n| n.start + 1).max().unwrap_or(1);
    let lane = p.free_lane(0, end.div_ceil(bar) * bar);
    let mut channels = vec![];
    for (name, kind, notes) in parts.into_values() {
        let ins = kind.map_or_else(|| Instrument::Synth(Synth::default()), |k| Instrument::Drum(Drum::new(k)));
        channels.push((p.add_channel(&name, ins), notes));
    }
    for (i, from) in (0..end).step_by(most as usize).enumerate() {
        let bars = (end - from).min(most).div_ceil(bar);
        let at = p.add_pattern();
        let pat = &mut p.patterns[at];
        pat.name = format!("MIDI {}", i + 1);
        pat.steps = bars * bar / STEP;
        for (ch, notes) in &channels {
            let here = notes.iter().filter(|n| (from..from + most).contains(&n.start));
            pat.notes[*ch] = here.map(|n| Note { start: n.start - from, ..*n }).collect();
        }
        if pat.notes.iter().any(|n| !n.is_empty()) {
            p.clips.push(Clip::new(at, lane, from, bars * bar));
        } else {
            p.remove_pattern(at);
        }
    }
    if let Some(points) = climb {
        let i = p.add_curve(Target::Tempo, 0.0);
        let c = &mut p.curves[i];
        // The last tempo lasts after the curve ends.
        let len = points.last().map_or(0, |q| q.tick).max(STEP);
        *c = Curve { points, len, ..c.clone() };
    }
    Ok(count)
}

/// The notes of the whole song, one track for each channel.
pub fn export(p: &Project) -> Result<Vec<u8>, String> {
    let song = Song::compile(p, vec![None; p.channels.len()], 0);
    if song.song.0.is_empty() {
        return Err("There are no notes on the playlist to export.".into());
    }
    let mut smf = Smf::new(Header::new(Format::Parallel, Timing::Metrical(u15::new(PPQ as u16))));
    let meta = |m| TrackEvent { delta: u28::new(0), kind: TrackEventKind::Meta(m) };
    // The format has no gliding tempo, so follow a curve in small steps.
    let tempo = Tempo::new(p);
    let (mut first, mut at, mut last) = (vec![], 0, 0);
    // The third number is how often a metronome clicks, in 24ths of a beat of 4/4.
    let click = (p.meter.beat() * 24 / PPQ) as u8;
    first.push(meta(MetaMessage::TimeSignature(p.meter.beats() as u8, p.meter.unit().ilog2() as u8, click, 8)));
    for t in (0..=if tempo.changes() { p.song_len() } else { 0 }).step_by(STEP as usize / 2) {
        let us = (60e6 / tempo.bpm(t as f64)).round() as u32;
        if us != last {
            first.push(TrackEvent {
                delta: u28::new(t - at),
                kind: TrackEventKind::Meta(MetaMessage::Tempo(u24::new(us))),
            });
            (at, last) = (t, us);
        }
    }
    first.push(meta(MetaMessage::EndOfTrack));
    smf.tracks.push(first);
    let mut next = 0;
    for (ci, c) in p.channels.iter().enumerate() {
        let drum = if let Instrument::Drum(d) = &c.instrument { Some(d.kind) } else { None };
        let channel = if drum.is_some() {
            DRUMS
        } else {
            // Fifteen melodic channels to share out, skipping the one for drums.
            let ch = [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15][next % 15];
            next += 1;
            ch
        };
        // Note-offs sort before note-ons at the same moment, so repeated notes stay separate.
        let mut list = vec![];
        for e in song.song.0.iter().filter(|e| e.channel == ci && !e.slide) {
            let key = u7::new(drum.map_or(e.key, drum_key));
            let from = e.tick.round() as u32;
            let to = ((e.tick + e.len).round() as u32).max(from + 1);
            let vel = u7::new((e.vel * 127.0).round().clamp(1.0, 127.0) as u8);
            list.push((from, 1, MidiMessage::NoteOn { key, vel }));
            list.push((to, 0, MidiMessage::NoteOff { key, vel: u7::new(64) }));
        }
        if list.is_empty() {
            continue;
        }
        list.sort_by_key(|x| (x.0, x.1));
        let mut track = vec![meta(MetaMessage::TrackName(c.name.as_bytes()))];
        let mut at = 0;
        for (t, _, message) in list {
            let kind = TrackEventKind::Midi { channel: u4::new(channel), message };
            track.push(TrackEvent { delta: u28::new(t - at), kind });
            at = t;
        }
        track.push(meta(MetaMessage::EndOfTrack));
        smf.tracks.push(track);
    }
    let mut out = vec![];
    smf.write_std(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_survives_the_trip_through_midi() {
        let mut p = Project::demo();
        p.swing = 0.0;
        let c = p.add_curve(Target::Tempo, 0.25);
        p.curves[c].points[1].value = 0.5;
        let file = export(&p).unwrap();
        let mut q = Project::empty();
        q.channels.clear();
        q.sanitize();
        assert_eq!(import(&mut q, &file).unwrap(), 6); // the demo never uses its snare
        q.sanitize();
        let (a, b) = (Tempo::new(&p), Tempo::new(&q));
        for bar in 0..12 {
            let t = (bar * BAR) as f64;
            assert!((a.secs(t) - b.secs(t)).abs() < 0.05, "{} {}", a.secs(t), b.secs(t));
        }
        let events = |p: &Project| {
            let s = Song::compile(p, vec![None; p.channels.len()], 0);
            let mut v: Vec<_> = (s.song.0.iter())
                .map(|e| {
                    (
                        e.tick as u32,
                        p.channels[e.channel].name.clone(),
                        e.key,
                        e.len as u32,
                        (e.vel * 100.0).round() as u32,
                    )
                })
                .collect();
            v.sort();
            v
        };
        assert_eq!(events(&p), events(&q));
    }

    #[test]
    fn notes_without_an_end_are_kept() {
        let key = u7::new(60);
        let midi = |delta, message| TrackEvent { delta: u28::new(delta), kind: TrackEventKind::Midi { channel: u4::new(0), message } };
        let mut smf = Smf::new(Header::new(Format::SingleTrack, Timing::Metrical(u15::new(PPQ as u16))));
        smf.tracks.push(vec![
            midi(0, MidiMessage::NoteOn { key, vel: u7::new(100) }),
            TrackEvent { delta: u28::new(PPQ * 2), kind: TrackEventKind::Meta(MetaMessage::EndOfTrack) },
        ]);
        let mut file = vec![];
        smf.write_std(&mut file).unwrap();
        let mut p = Project::empty();
        import(&mut p, &file).unwrap();
        let n = p.patterns[1].notes.iter().flatten().next().expect("the note is there");
        assert_eq!((n.start, n.len, n.key), (0, PPQ * 2, 60));
    }

    #[test]
    fn long_files_split_and_bad_ones_are_refused() {
        let mut p = Project::empty();
        p.set_meter(Meter::new(7, 8).unwrap());
        p.patterns[0].notes[0].push(Note::new(13 * STEP, STEP, STEP_KEY, 0.8));
        p.clips.extend([0, 20].map(|b| Clip::new(0, 0, b * p.meter.bar(), p.meter.bar())));
        let mut q = Project::empty();
        import(&mut q, &export(&p).unwrap()).unwrap();
        assert_eq!(q.meter, p.meter);
        // Each part is whole bars of seven eighths.
        assert!(q.clips.len() == 2 && q.clips.iter().all(|c| c.start % q.meter.bar() == 0 && c.len % q.meter.bar() == 0));

        let mut p = Project::empty();
        p.patterns[0].notes[0].push(Note::new(0, STEP, STEP_KEY, 0.8));
        for bar in [0, 40] {
            p.clips.push(Clip::new(0, 0, bar * BAR, BAR));
        }
        let file = export(&p).unwrap();
        let mut q = Project::empty();
        import(&mut q, &file).unwrap();
        assert_eq!(q.clips.iter().map(|c| c.start / BAR).collect::<Vec<_>>(), [0, 32]);
        let before = q.clone();
        for bad in [&b"nope"[..], &file[..20], &[]] {
            assert!(import(&mut q, bad).is_err());
        }
        assert_eq!(q, before);
    }
}
