//! The sample browser: folders of sounds, click to hear one, drag it into the song.

use super::widgets::*;
use super::*;
use std::collections::HashSet;

/// What is dragged out of the browser.
pub struct Dragged(pub PathBuf);

#[derive(Default, Clone, Copy, PartialEq)]
pub enum Tab {
    #[default]
    Sounds,
    Files,
    Plugins,
}

#[derive(Default)]
pub struct State {
    pub tab: Tab,
    /// What to look for among the ready-made sounds, and the plugin and its family that are open.
    pub sound: String,
    pub maker: String,
    pub family: String,
    pub open: bool,
    expanded: HashSet<PathBuf>,
    /// Folder contents: subfolders, then sounds.
    listed: HashMap<PathBuf, (Vec<PathBuf>, Vec<PathBuf>)>,
    search: String,
    /// The sound being previewed. Kept here so the audio thread never frees it.
    keep: Vec<Arc<Sample>>,
}

fn name(p: &Path) -> String {
    p.file_name().map_or_else(|| p.to_string_lossy(), |n| n.to_string_lossy()).into_owned()
}

fn list(dir: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut dirs, mut sounds) = (vec![], vec![]);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if name(&p).starts_with('.') {
            continue;
        }
        if p.is_dir() {
            dirs.push(p);
        } else if files::is_audio(&p) {
            sounds.push(p);
        }
    }
    dirs.sort_by_key(|p| name(p).to_lowercase());
    sounds.sort_by_key(|p| name(p).to_lowercase());
    (dirs, sounds)
}

impl State {
    pub fn new() -> State {
        State { open: true, ..Default::default() }
    }
}

impl App {
    pub fn browser(&mut self, ui: &mut Ui) {
        let folders = self.settings.sample_folders.clone();
        ui.horizontal(|ui| {
            if ui.button("Add folder...").clicked() {
                self.dialog(ui.ctx(), |d| d.pick_folder().map(Job::Folder));
            }
            if ui.button("Refresh").clicked() {
                self.browser.listed.clear();
            }
        });
        ui.add(
            TextEdit::singleline(&mut self.browser.search)
                .hint_text("Search open folders")
                .desired_width(f32::INFINITY),
        );
        ui.separator();
        if folders.is_empty() {
            ui.label("Add a folder of samples to browse it here.");
            ui.label(RichText::new("WAV, FLAC, MP3 and OGG files work.").color(DIM));
        }
        let mut play = None;
        let mut remove = None;
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for f in &folders {
                self.folder(ui, f, 0, &mut play, &mut remove);
            }
        });
        if let Some(r) = remove {
            self.settings.sample_folders.retain(|f| *f != r);
        }
        if let Some(p) = play {
            self.preview(&p);
        }
    }

    fn folder(
        &mut self,
        ui: &mut Ui,
        dir: &Path,
        depth: usize,
        play: &mut Option<PathBuf>,
        remove: &mut Option<PathBuf>,
    ) {
        let open = self.browser.expanded.contains(dir);
        let pad = depth as f32 * 12.0;
        ui.horizontal(|ui| {
            ui.add_space(pad);
            let text = format!("{} {}", if open { "-" } else { "+" }, name(dir));
            let r = ui.add(Button::new(text).frame(false).truncate());
            if r.clicked() {
                if open {
                    self.browser.expanded.remove(dir);
                } else {
                    self.browser.expanded.insert(dir.into());
                }
            }
            if depth == 0 {
                r.context_menu(|ui| {
                    if ui.button("Remove from this list").clicked() {
                        *remove = Some(dir.into());
                    }
                });
            }
        });
        if !open || depth > 20 {
            return;
        }
        let (dirs, sounds) = self.browser.listed.entry(dir.into()).or_insert_with(|| list(dir)).clone();
        for d in &dirs {
            self.folder(ui, d, depth + 1, play, remove);
        }
        let q = self.browser.search.to_lowercase();
        for s in sounds.iter().filter(|s| name(s).to_lowercase().contains(&q)) {
            ui.horizontal(|ui| {
                ui.add_space(pad + 14.0);
                let b = Button::new(RichText::new(name(s)).color(DIM))
                    .frame(false)
                    .truncate()
                    .sense(Sense::click_and_drag());
                let r = ui
                    .add(b)
                    .on_hover_text("Click to listen. Drag it to the timeline, or double-click to play it with notes");
                r.dnd_set_drag_payload(Dragged(s.clone()));
                if r.clicked() {
                    *play = Some(s.clone());
                }
                if r.double_clicked() {
                    self.add_samples(vec![s.clone()]);
                }
            });
        }
    }

    pub fn add_folder(&mut self, p: PathBuf) {
        if !self.settings.sample_folders.contains(&p) {
            self.settings.sample_folders.push(p.clone());
        }
        self.browser.expanded.insert(p);
    }

    fn preview(&mut self, p: &Path) {
        self.browser.keep.retain(|s| Arc::strong_count(s) > 1);
        match files::load_audio(p) {
            Ok(s) => {
                let s = Arc::new(s);
                self.browser.keep.push(s.clone());
                self.send(Cmd::Preview(Some(s)));
                self.say(name(p));
            }
            Err(e) => self.fail(e),
        }
    }
    pub fn stop_preview(&mut self) {
        if !self.browser.keep.is_empty() {
            self.send(Cmd::Preview(None));
        }
    }

    /// Places a sound on the playlist at its own length.
    pub fn add_audio(&mut self, path: &Path, lane: Option<usize>, start: u32) {
        let key = path.to_string_lossy().into_owned();
        let s = match files::load_audio(path) {
            Ok(s) => Arc::new(s),
            Err(e) => return self.fail(e),
        };
        let secs = s.frames.len() as f64 / s.rate as f64;
        self.samples.insert(key.clone(), Ok(s));
        let end = auto::Tempo::new(&self.project).after(start as f64, secs);
        let len = ((end - start as f64 - 1e-6).ceil() as u32).clamp(STEP, MAX_TICK);
        let lane = lane.unwrap_or_else(|| self.project.free_lane(start, len));
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        self.project.audio.push(AudioClip::new(key, name, lane, start, len));
        self.playlist.chosen = Some(self.project.audio.len() - 1);
    }
}
