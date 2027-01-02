//! Everything the window does with VST3 plugins, and the recovery copy that covers a plugin crash.

use super::widgets::*;
use super::*;
use crate::auto::Target;
use crate::plugins::{self, Found, Live, Nodes};

#[derive(Clone, Copy, PartialEq)]
pub enum Pick {
    Instrument,
    Effect(usize),
}

#[derive(Default)]
pub struct State {
    /// What is loaded, by the plugin's id in the project.
    pub live: HashMap<u64, Result<Live, String>>,
    /// Removed from the song, waiting for the engine to let go.
    leaving: Vec<Live>,
    /// Last settings of removed plugins, so undo brings them back as they were.
    parked: HashMap<u64, Blob>,
    pub found: Vec<Found>,
    pub problems: Vec<String>,
    pub scanning: bool,
    scanned: bool,
    pub pick: Option<Pick>,
    search: String,
    param_search: String,
    /// Something changed inside a plugin since the last save.
    pub touched: bool,
    last_backup: f64,
}

fn list_file() -> Option<PathBuf> {
    Some(files::cache_dir()?.join("plugins.json"))
}
pub fn recovery_file() -> Option<PathBuf> {
    Some(files::cache_dir()?.join(format!("recovery.{}", files::EXT)))
}

impl App {
    pub fn nodes(&self) -> Nodes {
        self.plug.live.iter().filter_map(|(id, l)| Some((*id, l.as_ref().ok()?.node.clone()))).collect()
    }
    fn plugin_rate(&self) -> f64 {
        self.audio.as_ref().map_or(48000.0, |a| a.rate as f64)
    }
    pub fn plugin_windows_open(&self) -> bool {
        self.plug.live.values().flatten().any(Live::window_open)
    }
    pub fn dirty(&self) -> bool {
        self.project != self.saved || self.plug.touched
    }

    /// Loads plugins the song has gained and retires those it has lost.
    pub fn plugin_upkeep(&mut self, ctx: &Context) {
        let wanted: Vec<PluginRef> = self.project.plugins().cloned().collect();
        let gone: Vec<u64> = self
            .plug
            .live
            .iter()
            .filter(|(id, l)| !wanted.iter().any(|w| w.id == **id && l.as_ref().map_or(true, |l| l.matches(w))))
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            if let Some(Ok(mut l)) = self.plug.live.remove(&id) {
                l.close_window();
                if let Some(s) = l.state() {
                    self.plug.parked.insert(id, s);
                }
                self.plug.leaving.push(l);
                self.sent = None;
            }
        }
        self.plug.leaving.retain(|l| !l.unused());
        for mut w in wanted {
            if self.plug.live.contains_key(&w.id) {
                continue;
            }
            // A plugin can take the whole app down while loading, so save a copy first.
            self.back_up();
            if let Some(s) = self.plug.parked.remove(&w.id) {
                w.state = s;
            }
            let l = Live::load(&w, self.plugin_rate());
            if let Err(e) = &l {
                self.fail(e.clone());
            }
            self.plug.live.insert(w.id, l);
            self.sent = None;
        }
        for l in self.plug.live.values_mut().flatten() {
            if l.service() {
                self.sent = None;
            }
            self.plug.touched |= l.take_dirty();
        }
        let now = ctx.input(|i| i.time);
        if now - self.plug.last_backup > 60.0 {
            self.plug.last_backup = now;
            if self.dirty() {
                self.pull_states();
                self.back_up();
            }
        }
    }

    /// Matches loaded plugins to a new sample rate.
    pub fn plugins_to_rate(&mut self) {
        let rate = self.plugin_rate();
        let errors: Vec<String> = self.plug.live.values().flatten().filter_map(|l| l.set_rate(rate).err()).collect();
        for e in errors {
            self.fail(e);
        }
    }

    /// Copies each plugin's current settings into the song. Not an undo step.
    pub fn pull_states(&mut self) {
        let states: HashMap<u64, Blob> =
            self.plug.live.iter().filter_map(|(id, l)| Some((*id, l.as_ref().ok()?.state()?))).collect();
        self.commit();
        for p in [&mut self.project, &mut self.base] {
            for r in p.plugins_mut() {
                if let Some(s) = states.get(&r.id).filter(|s| **s != r.state) {
                    r.state = s.clone();
                }
            }
        }
    }

    /// Lets go of every plugin, before another song takes over.
    pub fn retire_plugins(&mut self) {
        for (_, l) in self.plug.live.drain() {
            if let Ok(mut l) = l {
                l.close_window();
                self.plug.leaving.push(l);
            }
        }
        self.plug.parked.clear();
        self.plug.touched = false;
    }

    /// Keeps the song's plugins unloaded until the user asks for each one.
    pub fn hold_plugins(&mut self) {
        for p in self.project.plugins() {
            self.plug.live.insert(p.id, Err(format!("{} is off. Press Load to start it.", p.name)));
        }
    }

    fn back_up(&self) {
        if self.dirty()
            && let Some(p) = recovery_file()
        {
            let _ = files::save(&self.project, &p);
        }
    }
    pub fn forget_backup(&self) {
        if let Some(p) = recovery_file() {
            let _ = std::fs::remove_file(p);
        }
    }

    // ---- for an AI assistant ----

    pub fn ai_plugins(&mut self, tool: &str, a: &serde_json::Value) -> mcp::Reply {
        use serde_json::json;
        let id = || -> Result<u64, String> {
            tools::need::<String>(a, "id")?.parse().map_err(|_| "That is not a plugin's id.".to_string())
        };
        let named = |i: u64| self.project.plugins().any(|p| p.id == i);
        match tool {
            "get_plugins" if a.get("id").is_some() => {
                let id = id()?;
                let Some(Ok(l)) = self.plug.live.get(&id) else { return Err("That plugin is not loaded.".into()) };
                let find = a.get("find").and_then(|f| f.as_str()).unwrap_or("").to_lowercase();
                let list: Vec<_> = (l.params.iter())
                    .filter(|p| p.name.to_lowercase().contains(&find))
                    .take(150)
                    .map(|p| {
                        let v = l.param(p.id);
                        json!([
                            p.name,
                            (v * 1e4).round() / 1e4,
                            format!("{} {}", tidy(&l.param_text(p.id, v)), p.unit).trim()
                        ])
                    })
                    .collect();
                Ok(
                    json!({"name": l.name, "settings": list, "of": l.params.len(), "columns": ["name", "value 0 to 1", "shown as"]}),
                )
            }
            "get_plugins" => {
                self.find_plugins();
                if self.plug.scanning {
                    return Err("Still looking for plugins. Ask again in a few seconds.".into());
                }
                let names = |i: bool| -> Vec<_> {
                    self.plug
                        .found
                        .iter()
                        .filter(|f| f.instrument == i)
                        .map(|f| format!("{} ({})", f.name, f.vendor))
                        .collect()
                };
                Ok(json!({"instruments": names(true), "effects": names(false)}))
            }
            "add_plugin" => {
                self.find_plugins();
                let name: String = tools::need(a, "plugin")?;
                let insert = a.get("insert").map(|_| tools::index(a, "insert", INSERTS)).transpose()?;
                let same = |f: &&Found| {
                    f.instrument == insert.is_none()
                        && (f.name.eq_ignore_ascii_case(&name) || format!("{} ({})", f.name, f.vendor) == name)
                };
                let Some(f) = self.plug.found.iter().find(same).cloned() else {
                    if self.plug.scanning {
                        return Err("Still looking for plugins. Try again in a few seconds.".into());
                    }
                    let what = if insert.is_some() { "effect" } else { "instrument" };
                    return Err(format!("There is no {what} plugin called '{name}'. get_plugins lists them."));
                };
                let r = f.make();
                let id = r.id;
                let channel = match insert {
                    Some(i) => {
                        self.project.inserts[i].plugins.push(PluginSlot { plugin: r, on: true });
                        None
                    }
                    None if self.project.channels.len() >= MAX_CHANNELS => {
                        return Err(format!("The limit is {MAX_CHANNELS} channels."));
                    }
                    None => Some(self.project.add_channel(&f.name, Instrument::Plugin(r))),
                };
                let ctx = self.ctx.clone();
                self.plugin_upkeep(&ctx);
                if let Some(Err(e)) = self.plug.live.get(&id) {
                    let e = e.clone();
                    self.project = self.base.clone();
                    return Err(e);
                }
                Ok(json!({"done": format!("Added {}", f.name), "id": id.to_string(), "channel": channel}))
            }
            _ => {
                let id = id()?;
                if !named(id) {
                    return Err("That plugin is not in the song. get_song shows their ids.".into());
                }
                let (remove, on) = (tools::arg::<bool>(a, "remove")?.unwrap_or(false), tools::arg::<bool>(a, "on")?);
                let plays = |c: &Channel| matches!(&c.instrument, Instrument::Plugin(p) if p.id == id);
                if let Some(c) = self.project.channels.iter().position(plays).filter(|_| remove || on.is_some() || a.get("position").is_some()) {
                    return Err(format!("That plugin is the instrument of channel {c}, and 'remove', 'on' and 'position' are for effects. Use remove_channel, or 'mute' in set_channel."));
                }
                self.pull_states(); // so that undo has something exact to go back to
                if remove {
                    self.project.inserts.iter_mut().for_each(|i| i.plugins.retain(|s| s.plugin.id != id));
                    return Ok(json!({"done": "Removed the plugin"}));
                }
                if let Some(to) = tools::arg::<usize>(a, "position")? {
                    for x in &mut self.project.inserts {
                        if let Some(at) = x.plugins.iter().position(|s| s.plugin.id == id) {
                            let slot = x.plugins.remove(at);
                            x.plugins.insert(to.min(x.plugins.len()), slot);
                        }
                    }
                }
                if let Some(on) = on {
                    let slots = self.project.inserts.iter_mut().flat_map(|i| &mut i.plugins);
                    slots.filter(|s| s.plugin.id == id).for_each(|s| s.on = on);
                }
                let Some(Ok(l)) = self.plug.live.get(&id) else { return Err("That plugin is not loaded.".into()) };
                let mut moves = vec![];
                for (k, v) in &tools::arg::<serde_json::Map<String, serde_json::Value>>(a, "settings")?.unwrap_or_default() {
                    let p = l.params.iter().find(|p| p.name.eq_ignore_ascii_case(k));
                    let p = p.ok_or_else(|| format!("{} has no setting '{k}'.", l.name))?;
                    let v = v.as_f64().filter(|v| (0.0..=1.0).contains(v));
                    moves.push((p.id, v.ok_or_else(|| format!("'{k}' must be from 0 to 1"))?));
                }
                moves.iter().for_each(|(p, v)| l.set_param(*p, *v));
                if !moves.is_empty() {
                    // The plugin takes them in with its next block of sound, so its state follows shortly.
                    let old = l.state();
                    let mut state = None;
                    for _ in 0..10 {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                        state = l.state();
                        if state != old {
                            break;
                        }
                    }
                    if state == old {
                        l.settle();
                        state = l.state();
                    }
                    for p in self.project.plugins_mut().filter(|p| p.id == id) {
                        p.state = state.clone().unwrap_or_default();
                        p.edits += 1;
                    }
                }
                Ok(json!({"done": format!("Turned {} settings of {}", moves.len(), l.name)}))
            }
        }
    }
    /// After undo or redo: loads plugins again whose settings an assistant had changed in between.
    pub fn restore_plugins(&mut self, before: &Project) {
        for p in self.project.plugins() {
            if before.plugins().any(|b| b.id == p.id && b.edits != p.edits)
                && let Some(Ok(mut l)) = self.plug.live.remove(&p.id)
            {
                l.close_window();
                self.plug.leaving.push(l);
                self.sent = None;
            }
        }
    }
    fn find_plugins(&mut self) {
        if self.plug.found.is_empty() && !self.plug.scanned {
            self.plug.scanned = true;
            let saved = list_file().and_then(|p| std::fs::read_to_string(p).ok());
            self.plug.found = saved.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            if self.plug.found.is_empty() {
                let ctx = self.ctx.clone();
                self.scan_plugins(&ctx);
            }
        }
    }

    // ---- finding ----

    pub fn open_picker(&mut self, pick: Pick) {
        self.plug.pick = Some(pick);
        self.plug.search.clear();
        self.find_plugins();
    }
    fn scan_plugins(&mut self, ctx: &Context) {
        self.plug.scanning = true;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let (found, bad) = plugins::scan();
            if let (Some(p), Ok(t)) = (list_file(), serde_json::to_string(&found)) {
                let _ = std::fs::write(p, t);
            }
            let _ = tx.send(Job::Scanned(found, bad));
            ctx.request_repaint();
        });
    }

    pub fn plugin_picker(&mut self, ctx: &Context) {
        let Some(pick) = self.plug.pick else { return };
        let instrument = pick == Pick::Instrument;
        let mut open = true;
        let mut chosen = None;
        let title = if instrument { "Add a VST3 instrument" } else { "Add a VST3 effect" };
        Window::new(title)
            .id(Id::unique("picker"))
            .default_pos([510.0, 130.0])
            .open(&mut open)
            .collapsible(false)
            .default_size([420.0, 420.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add(TextEdit::singleline(&mut self.plug.search).hint_text("Search").desired_width(220.0));
                    if self.plug.scanning {
                        ui.spinner();
                        ui.label("Looking for plugins...");
                    } else if ui.button("Scan again").clicked() {
                        self.scan_plugins(ctx);
                    }
                });
                ui.separator();
                let q = self.plug.search.to_lowercase();
                let hits: Vec<&Found> = self
                    .plug
                    .found
                    .iter()
                    .filter(|f| f.instrument == instrument)
                    .filter(|f| f.name.to_lowercase().contains(&q) || f.vendor.to_lowercase().contains(&q))
                    .collect();
                ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
                    for f in &hits {
                        let r = ui.add(
                            Button::new((RichText::new(&f.name), RichText::new(&f.vendor).color(DIM))).frame(false),
                        );
                        if r.on_hover_text(&f.path).clicked() {
                            chosen = Some((*f).clone());
                        }
                    }
                    if hits.is_empty() && !self.plug.scanning {
                        ui.label("Nothing found. Ferrobeat looks in the standard VST3 folders:");
                        let at = if cfg!(windows) {
                            "C:\\Program Files\\Common Files\\VST3"
                        } else if cfg!(target_os = "macos") {
                            "/Library/Audio/Plug-Ins/VST3 and the same folder inside your home folder"
                        } else {
                            "~/.vst3, /usr/lib/vst3 and /usr/local/lib/vst3"
                        };
                        ui.label(RichText::new(at).monospace());
                        ui.label("Older VST2 plugins (.dll, .so or .vst files) do not work.");
                    }
                });
                if !self.plug.problems.is_empty() {
                    ui.collapsing(format!("{} files could not be used", self.plug.problems.len()), |ui| {
                        for p in &self.plug.problems {
                            ui.label(RichText::new(p).color(DIM));
                        }
                    });
                }
            });
        if let Some(f) = chosen {
            let r = f.make();
            let id = r.id;
            match pick {
                Pick::Instrument if self.project.channels.len() < MAX_CHANNELS => {
                    self.new_track(&f.name, Instrument::Plugin(r));
                }
                Pick::Instrument => self.fail(format!("The limit is {MAX_CHANNELS} channels.")),
                Pick::Effect(i) => self.project.inserts[i].plugins.push(PluginSlot { plugin: r, on: true }),
            }
            self.plugin_upkeep(ctx);
            self.toggle_plugin_window(id);
            open = false;
        }
        if !open {
            self.plug.pick = None;
        }
    }

    pub fn param_text(&self, t: &Target, v: f32) -> String {
        match t {
            Target::Plugin { id, param, .. } => match self.plug.live.get(id) {
                Some(Ok(l)) => tidy(&l.param_text(*param, v as f64)),
                _ => pct(v),
            },
            _ => pct(v),
        }
    }

    /// Opens the plugin's own window, or leaves it open. False if it has none.
    pub fn show_plugin_window(&mut self, id: u64) -> bool {
        let Some(Ok(l)) = self.plug.live.get(&id) else { return false };
        let (has, open) = (l.has_window, l.window_open());
        if has && !open {
            self.toggle_plugin_window(id);
        }
        has
    }
    pub fn toggle_plugin_window(&mut self, id: u64) {
        let r = match self.plug.live.get_mut(&id) {
            Some(Ok(l)) if l.has_window => {
                self.plug.touched = true;
                l.toggle_window()
            }
            Some(Err(e)) => Err(e.clone()),
            _ => Ok(()),
        };
        if let Err(e) = r {
            self.fail(e);
        }
    }

    // ---- panels ----

    pub fn plugin_panel(&mut self, ui: &mut Ui, id: u64) {
        let live = match self.plug.live.get(&id) {
            Some(Ok(l)) => l,
            Some(Err(e)) => {
                ui.colored_label(RED, e);
                if ui.button("Load").clicked() {
                    self.plug.live.remove(&id);
                }
                return;
            }
            None => return,
        };
        let mut toggle = false;
        ui.horizontal(|ui| {
            if live.has_window {
                toggle =
                    ui.button(if live.window_open() { "Close plugin window" } else { "Open plugin window" }).clicked();
            }
            ui.add(TextEdit::singleline(&mut self.plug.param_search).hint_text("Find a setting").desired_width(140.0));
        });
        let q = self.plug.param_search.to_lowercase();
        let list: Vec<_> = live.params.iter().filter(|p| p.name.to_lowercase().contains(&q)).collect();
        let mut moved = false;
        ScrollArea::vertical().id_salt(("params", id)).auto_shrink([false, true]).max_height(170.0).show_rows(
            ui,
            22.0,
            list.len(),
            |ui, rows| {
                for p in &list[rows] {
                    ui.horizontal(|ui| {
                        ui.add_sized([150.0, 20.0], Label::new(&p.name).truncate());
                        let mut v = live.param(p.id);
                        let steps = p.step_count.max(0) as f64;
                        // A few choices read better as a list than as a slider with stops.
                        if (1.0..=64.0).contains(&steps) {
                            let now = (v * steps).round();
                            let text = |k: f64| tidy(&live.param_text(p.id, k / steps));
                            ComboBox::from_id_salt(p.id).width(150.0).selected_text(text(now)).show_ui(ui, |ui| {
                                for k in 0..=steps as u32 {
                                    if ui.selectable_label(k as f64 == now, text(k as f64)).clicked() {
                                        live.set_param(p.id, k as f64 / steps);
                                        moved = true;
                                    }
                                }
                            });
                            return;
                        }
                        let s = Slider::new(&mut v, 0.0..=1.0).show_value(false);
                        let r = ui.add(s);
                        automate_menu(&r.interact(Sense::click_and_drag()), || {
                            (Target::Plugin { id, param: p.id, name: p.name.clone() }, Some(live.param(p.id) as f32))
                        });
                        if r.changed() {
                            live.set_param(p.id, v);
                            moved = true;
                        }
                        ui.label(RichText::new(format!("{} {}", tidy(&live.param_text(p.id, v)), p.unit)).color(DIM));
                    });
                }
            },
        );
        self.plug.touched |= moved;
        if toggle {
            self.toggle_plugin_window(id);
        }
    }

    /// The effect plugins of an insert, as a row of buttons.
    pub fn plugin_row(&mut self, ui: &mut Ui, insert: usize) {
        let mut click = None;
        let mut change = None;
        ui.horizontal(|ui| {
            ui.label("Plugins");
            let slots = &mut self.project.inserts[insert].plugins;
            let n = slots.len();
            for (i, s) in slots.iter_mut().enumerate() {
                ui.push_id(s.plugin.id, |ui| {
                    ui.checkbox(&mut s.on, "").on_hover_text("On or bypassed");
                    let bad = matches!(self.plug.live.get(&s.plugin.id), Some(Err(_)));
                    let b = ui.button(RichText::new(&s.plugin.name).color(if bad { RED } else { TEXT }));
                    if b.clicked() {
                        click = Some(s.plugin.id);
                    }
                    b.on_hover_text("Click for its window, right-click for more").context_menu(|ui| {
                        slot_menu(ui, i, n, &mut change);
                    });
                });
            }
            if ui.button("+ VST3 effect").clicked() {
                change = Some(Change::Add);
            }
        });
        let slots = &mut self.project.inserts[insert].plugins;
        match change {
            Some(Change::Add) => self.open_picker(Pick::Effect(insert)),
            Some(Change::Remove(i)) => {
                slots.remove(i);
            }
            Some(Change::Swap(a, b)) => slots.swap(a, b),
            Some(Change::Settings(i)) => self.fx_panel = Some(slots[i].plugin.id),
            None => {}
        }
        if let Some(id) = click {
            if !matches!(self.plug.live.get(&id), Some(Ok(l)) if l.has_window) {
                self.fx_panel = Some(id);
            } else {
                self.toggle_plugin_window(id);
            }
        }
    }

    pub fn fx_window(&mut self, ctx: &Context) {
        let Some(id) = self.fx_panel else { return };
        let Some(name) = self.project.plugins().find(|p| p.id == id).map(|p| p.name.clone()) else {
            self.fx_panel = None;
            return;
        };
        let mut open = true;
        Window::new(name)
            .id(Id::unique("fx panel"))
            .default_pos([510.0, 330.0])
            .open(&mut open)
            .collapsible(false)
            .default_width(440.0)
            .show(ctx, |ui| self.plugin_panel(ui, id));
        if !open {
            self.fx_panel = None;
        }
    }
}

/// Many plugins write numbers as 25.000000.
fn tidy(text: &str) -> String {
    match text.trim().parse::<f64>() {
        Ok(v) => format!("{}", (v * 100.0).round() / 100.0),
        Err(_) => text.trim().into(),
    }
}

enum Change {
    Add,
    Remove(usize),
    Swap(usize, usize),
    Settings(usize),
}

fn slot_menu(ui: &mut Ui, i: usize, n: usize, change: &mut Option<Change>) {
    if ui.button("Settings").clicked() {
        *change = Some(Change::Settings(i));
    }
    if ui.add_enabled(i > 0, Button::new("Move earlier")).clicked() {
        *change = Some(Change::Swap(i, i - 1));
    }
    if ui.add_enabled(i + 1 < n, Button::new("Move later")).clicked() {
        *change = Some(Change::Swap(i, i + 1));
    }
    if ui.button("Remove").clicked() {
        *change = Some(Change::Remove(i));
    }
}

impl State {
    pub fn close_all(&mut self) {
        for l in self.live.values_mut().flatten() {
            l.close_window();
        }
        self.live.clear();
        self.leaving.clear();
    }
}
