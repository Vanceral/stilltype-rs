mod audio;
mod book;
mod pdf;
mod ui;
mod views;
use audio::Audio;
use book::Book;
use eframe::egui::{self, text::{CCursor, LayoutJob}, Align2, Color32, FontId, Key, Modifiers, TextFormat};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet, HashMap}, sync::mpsc, time::Instant};

const PAGE: usize = 48;
const PRESETS: [(&str, f32); 6] = [("Slow", 0.65), ("Gentle", 0.85), ("Natural", 1.0), ("Quick", 1.2), ("Fast", 1.6), ("Very fast", 2.0)];
/// name, background, text, dim, accent
const THEMES: [(&str, u32, u32, u32, u32); 8] = [
    ("Warm", 0x2a2420, 0xf1e6d6, 0x7d7064, 0xe0a875),
    ("Midnight", 0x111312, 0xe8e8e0, 0x666a65, 0xa7c49a),
    ("AMOLED", 0x000000, 0xf0f0f0, 0x555555, 0x8fd18f),
    ("Dusk", 0x1d1a2b, 0xe6e0f2, 0x6d6786, 0xc3a6ff),
    ("Forest", 0x10201a, 0xdcebe0, 0x5c7567, 0x7fd1a0),
    ("Sepia", 0xe9dcc3, 0x3b2f22, 0x948369, 0xa0522d),
    ("Paper", 0xf3ecdc, 0x2b2620, 0x9c927f, 0x8a5a2b),
    ("Daylight", 0xffffff, 0x151515, 0x999999, 0x2f6fde),
];
const SOUNDS: [&str; 14] = ["Off", "Thock", "Clack", "Soft linear", "Typewriter", "Bubble pop", "Cherry MX Blue (clicky)", "Cherry MX Brown (tactile)", "Topre (creamy)", "Buckling spring", "Wooden", "Glass", "Laptop", "My own sound (.wav)"];
const CARETS: [&str; 5] = ["Line", "Block", "Outline", "Underline", "Hidden"];

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Prefs {
    theme: usize, custom_sound: String, font: usize, custom_font: String, size: f32, caret: usize, sound: usize, sound_volume: f32,
    voice: String, rate: f32, speech_volume: f32,
    speak: bool, match_pace: bool, smooth: bool, space_skips: bool, auto_next: bool, lowercase: bool, keyboard: bool, reactive: bool, eta: bool, hints: bool, highlight: bool, onboarded: bool, master: f32, dict: String, days: BTreeMap<u64, (usize, f32, f32)>,
    words: usize, seconds: f32, chars: usize, correct: usize, best: f32,
}
impl Default for Prefs {
    fn default() -> Self {
        Prefs { theme: 1, custom_sound: String::new(), font: 0, custom_font: String::new(), size: 30.0, caret: 0, sound: 0, sound_volume: 0.6, voice: String::new(), rate: 1.0, speech_volume: 1.0,
            speak: false, match_pace: true, smooth: true, space_skips: false, auto_next: false, lowercase: false, keyboard: true, reactive: false, eta: true, hints: true, highlight: true, onboarded: false, master: 1.0, dict: "auto".into(), days: BTreeMap::new(),
            words: 0, seconds: 0.0, chars: 0, correct: 0, best: 0.0 }
    }
}
type Toggle = (&'static str, fn(&mut Prefs) -> &mut bool);
const TOGGLES: [Toggle; 11] = [
    ("Highlight current word", |p| &mut p.highlight),
    ("Shortcut hints", |p| &mut p.hints),
    ("Speak each word", |p| &mut p.speak), ("Match voice to typing speed", |p| &mut p.match_pace),
    ("Smooth caret", |p| &mut p.smooth), ("Space skips unfinished words", |p| &mut p.space_skips),
    ("Space turns the page", |p| &mut p.auto_next), ("Easy lowercase", |p| &mut p.lowercase),
    ("On-screen keyboard", |p| &mut p.keyboard), ("Keys react to presses", |p| &mut p.reactive), ("Time left", |p| &mut p.eta),
];

#[derive(Clone, Copy)]
enum Act { Library, Settings, Stats, Find, Define, Bookmark, Marks, Read, Tape, Repeat, Prev, Next, Add, Quit, Theme(usize), Toggle(usize), Sound(usize), Caret(usize), Font(usize), GetVoice(usize), GetDict(usize), About, Reset, ConfirmReset, Select, DeleteBooks, ConfirmDelete, Voices, Dicts, Jump(usize), Close }

#[derive(PartialEq)]
enum Popup { None, Commands, Find, Define(String), Quit, Voices, Dicts, DeleteBooks, About, Reset }
enum Done { Catalog(Vec<String>), Message(String), Voices(String) }
fn today() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86400) }
fn run_curl(url: &str, dest: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
    let tmp = dest.with_extension("part");
    let ok = std::process::Command::new("curl").args(["-fsSL", "--retry", "2", "-o"]).arg(&tmp).arg(url).status().is_ok_and(|s| s.success());
    if !ok { return Err(format!("Download failed: {url}")); }
    std::fs::rename(tmp, dest).map_err(|e| e.to_string())
}

struct App {
    books: Vec<Book>, open: Option<usize>, typed: Vec<String>, prefs: Prefs, audio: Audio,
    popup: Popup, query: String, choice: usize, settings: bool, stats: bool, tape: bool, marks: bool,
    selected: BTreeSet<usize>, deleting: bool, message: String,
    step: usize, catalog: Vec<String>, jobs: (mpsc::Sender<Done>, mpsc::Receiver<Done>), webster: Option<HashMap<String, String>>, lib_cursor: usize, cols: usize,
    covers: std::collections::HashMap<String, Option<egui::TextureHandle>>, picking: bool, focus: bool, page_at: f64, session: (usize, f32, f32), clock: f64,
    started: Option<Instant>, last_key: (char, f64), last_wpm: Option<f32>, spaces: Vec<Instant>,
}

fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
fn plain(c: char) -> char {
    match c { '‘' | '’' => '\'', '“' | '”' => '"', '—' | '–' => '-', '…' => '.', _ => c }
}

impl App {
    fn book(&self) -> &Book { &self.books[self.open.expect("a book is open")] }
    fn book_mut(&mut self) -> &mut Book { &mut self.books[self.open.expect("a book is open")] }
    fn page(&self) -> &[String] {
        let b = self.book();
        &b.words[b.pos..(b.pos + PAGE).min(b.words.len())]
    }
    fn same(&self, a: char, b: char) -> bool {
        let (a, b) = (plain(a), plain(b));
        a == b || (self.prefs.lowercase && a.to_lowercase().eq(b.to_lowercase()))
    }
    fn save(&mut self) {
        if let Err(e) = self.book().save() { self.message = format!("Could not save: {e}"); }
    }
    fn go(&mut self, pos: usize) {
        let b = self.book_mut();
        b.pos = pos.min(b.words.len() - 1);
        self.typed = vec![String::new()];
        self.started = None;
        self.page_at = self.clock;
        self.save();
        self.prepare();
    }
    fn rate(&self) -> f32 {
        let t = &self.spaces;
        if !self.prefs.match_pace || t.len() < 4 { return self.prefs.rate; }
        let wpm = (t.len() - 1) as f32 * 60.0 / (t[t.len() - 1] - t[0]).as_secs_f32().max(0.1);
        ((wpm / 80.0).clamp(1.0, 2.4) * 5.0).round() / 5.0
    }
    /// Say the current word (if `now`) and synthesise the next few ahead of time.
    fn say(&mut self, now: bool) {
        let i = self.typed.len() - 1;
        let words: Vec<String> = self.page().iter().skip(i).take(5).cloned().collect();
        let rate = self.rate();
        for (n, w) in words.iter().enumerate() {
            self.audio.speak(w, &self.prefs.voice, rate, self.prefs.speech_volume, now && n == 0);
        }
    }
    fn prepare(&mut self) {
        if self.prefs.speak { self.say(false); }
    }
    fn complete(&self) -> bool {
        let page = self.page();
        self.typed.len() == page.len() && self.typed.last().unwrap().chars().count() >= page.last().unwrap().chars().count()
    }
    /// (correct, typed) characters on this page.
    fn score(&self) -> (usize, usize) {
        let mut s = (0, 0);
        for (typed, word) in self.typed.iter().zip(self.page()) {
            s.0 += typed.chars().zip(word.chars()).filter(|&(a, b)| self.same(a, b)).count();
            s.1 += typed.chars().count();
        }
        s
    }
    fn wpm(&self) -> f32 {
        self.started.map_or(0.0, |s| self.score().0 as f32 / 5.0 / (s.elapsed().as_secs_f32().max(2.0) / 60.0))
    }
    fn advance(&mut self) {
        let (n, score, wpm) = (self.page().len(), self.score(), self.wpm());
        self.prefs.words += n;
        self.prefs.correct += score.0;
        self.prefs.chars += score.1;
        self.prefs.seconds += self.started.map_or(0.0, |s| s.elapsed().as_secs_f32().min(900.0));
        self.prefs.best = self.prefs.best.max(wpm);
        let day = self.prefs.days.entry(today()).or_default();
        day.0 += n;
        day.1 += self.started.map_or(0.0, |s| s.elapsed().as_secs_f32().min(900.0));
        day.2 = day.2.max(wpm);
        self.last_wpm = Some(wpm);
        self.session = (self.session.0 + n, self.session.1 + self.started.map_or(0.0, |s| s.elapsed().as_secs_f32().min(900.0)), self.session.2.max(wpm));
        let pos = self.book().pos;
        self.book_mut().read.insert(pos);
        if pos + n < self.book().words.len() { self.go(pos + n); } else { self.save(); self.message = "You finished the book.".into(); }
        if self.prefs.speak { self.say(true); }
    }
    fn type_char(&mut self, c: char, now: f64) {
        self.last_key = (c.to_ascii_lowercase(), now);
        self.focus = true;
        if self.prefs.sound > 0 { self.audio.click(self.prefs.sound, self.prefs.sound_volume, (now * 1000.0) as u32, &self.prefs.custom_sound.clone()); }
        let (i, len) = (self.typed.len() - 1, self.page().len());
        let target = self.page()[i].chars().count();
        let have = self.typed[i].chars().count();
        if c != ' ' {
            if have < target + 8 {
                self.typed[i].push(c);
                self.started.get_or_insert_with(Instant::now);
            }
        } else if have >= target || (self.prefs.space_skips && have > 0) {
            if i + 1 < len {
                self.typed.push(String::new());
                self.spaces.push(Instant::now());
                if self.spaces.len() > 7 || self.spaces[self.spaces.len() - 1].duration_since(self.spaces[0]).as_secs() > 10 { self.spaces.remove(0); }
                if self.prefs.speak { self.say(true); }
            } else if self.prefs.auto_next {
                self.advance();
            }
        }
    }
    fn add(&mut self) {
        for path in rfd::FileDialog::new().add_filter("Books", &["epub", "pdf", "txt", "md"]).pick_files().unwrap_or_default() {
            match book::import(&path) {
                Ok(mut b) => {
                    // Importing again refreshes the text and keeps your place.
                    if let Some(i) = self.books.iter().position(|x| x.title == b.title) {
                        let old = self.books.remove(i);
                        b.pos = old.pos.min(b.words.len() - 1);
                    }
                    if let Err(e) = b.save() { self.message = e; }
                    book::save_cover(&path, &b);
                    self.covers.remove(&b.title);
                    self.books.push(b);
                    self.open = None;
                }
                Err(e) => self.message = format!("{}: {e}", path.display()),
            }
        }
    }
    fn show(&mut self, popup: Popup) {
        self.settings = false;
        self.stats = false;
        self.popup = popup;
        self.query.clear();
        self.choice = 0;
    }
    fn lookup(&mut self, word: &str) -> String {
        let webster = book::dir().join("dicts/webster.json");
        let mode = match self.prefs.dict.as_str() { "auto" if webster.exists() => "webster", "auto" => "wordnet", m => m }.to_owned();
        let try_one = |this: &mut Self, w: &str| -> String {
            let w = w.to_lowercase();
            match mode.as_str() {
                "webster" => {
                    if this.webster.is_none() {
                        let data: HashMap<String, String> = std::fs::read(&webster).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
                        this.webster = Some(data);
                    }
                    let d = this.webster.as_ref().unwrap();
                    [w.clone(), w.trim_end_matches('s').into(), w.trim_end_matches("es").into(), w.trim_end_matches("ed").into(), w.trim_end_matches("ing").into()].iter().find_map(|f| d.get(f).cloned()).unwrap_or_default()
                }
                "online" => std::process::Command::new("curl").args(["-fsSL", &format!("https://api.dictionaryapi.dev/api/v2/entries/en/{w}")]).output().ok()
                    .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok())
                    .map(|v| v[0]["meanings"].as_array().into_iter().flatten().flat_map(|m| m["definitions"].as_array().into_iter().flatten().take(3).map(move |d| format!("{}: {}", m["partOfSpeech"].as_str().unwrap_or(""), d["definition"].as_str().unwrap_or("")))).collect::<Vec<_>>().join("\n")).unwrap_or_default(),
                _ => std::process::Command::new("wn").args([w.as_str(), "-over"]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned()).unwrap_or_else(|_| "WordNet is not installed. Use Esc, then Dictionaries to download one.".into()),
            }
        };
        let mut text = try_one(self, word);
        if text.is_empty() && word.contains('-') { text = word.split('-').map(|p| try_one(self, p)).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n"); }
        text
    }
    fn define(&mut self, word: &str) {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric()).to_owned();
        let text = self.lookup(&word);
        self.show(Popup::Define(format!("{word}\n\n{}", if text.is_empty() { "No entry in this dictionary. Esc, then Dictionaries, to get another." } else { &text })));
    }
    fn reset(&mut self) {
        let _ = std::fs::remove_dir_all(book::dir());
        self.audio.reset();
        self.books.clear();
        self.webster = None;
        self.open = None;
        self.prefs = Prefs::default();
        self.step = 0;
        self.message = "Everything was deleted. You are a new user again.".into();
    }
    fn spawn_job(&self, work: impl FnOnce() -> Done + Send + 'static) {
        let tx = self.jobs.0.clone();
        std::thread::spawn(move || { let _ = tx.send(work()); });
    }
    fn get_voice(&self, name: String) {
        self.spawn_job(move || {
            let result = (|| {
                if audio::engine_dir().is_none() {
                    let tgz = book::dir().join("piper.tgz");
                    run_curl("https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_linux_x86_64.tar.gz", &tgz)?;
                    let ok = std::process::Command::new("tar").arg("xzf").arg(&tgz).arg("-C").arg(book::dir()).status().is_ok_and(|s| s.success());
                    let _ = std::fs::remove_file(tgz);
                    if !ok { return Err("Could not unpack the speech engine".to_owned()); }
                }
                let parts: Vec<&str> = name.split('-').collect();
                let lang = parts[0];
                let base = format!("https://huggingface.co/rhasspy/piper-voices/resolve/main/{}/{lang}/{}/{}/{name}", lang.split('_').next().unwrap_or("en"), parts[1], parts[2]);
                for ext in ["onnx", "onnx.json"] { run_curl(&format!("{base}.{ext}"), &audio::voices_dir().join(format!("{name}.{ext}")))?; }
                Ok(())
            })();
            match result { Ok(()) => Done::Voices(name.clone()), Err(e) => Done::Message(e) }
        });
        // shown while it downloads
    }
    fn poll_jobs(&mut self, ctx: &egui::Context) {
        while let Ok(job) = self.jobs.1.try_recv() {
            match job {
                Done::Catalog(list) => { self.catalog = list; self.show(Popup::Voices); }
                Done::Message(m) => self.message = m,
                Done::Voices(n) => {
                    self.audio.refresh_voices();
                    self.prefs.voice = audio::voices_dir().join(format!("{n}.onnx")).display().to_string();
                    if !self.prefs.onboarded { self.prefs.speak = true; }
                    self.message = "Voice ready and selected.".into();
                }
            }
            ctx.request_repaint();
        }
    }
    fn run(&mut self, act: Act, ctx: &egui::Context) {
        self.popup = Popup::None;
        let open = self.open.is_some();
        let (was_settings, was_stats) = (self.settings, self.stats);
        if matches!(act, Act::Settings | Act::Stats | Act::Find | Act::Define | Act::Voices | Act::Dicts | Act::Quit | Act::About | Act::Reset | Act::DeleteBooks) {
            self.settings = false;
            self.stats = false;
        }
        match act {
            Act::Library => self.open = None,
            Act::Settings => self.settings = !was_settings,
            Act::Stats => self.stats = !was_stats,
            Act::About => self.show(Popup::About),
            Act::Reset => self.show(Popup::Reset),
            Act::ConfirmReset => self.reset(),
            Act::Find if open => self.show(Popup::Find),
            Act::Define if open => { let w = self.page()[self.typed.len() - 1].clone(); self.define(&w); }
            Act::Bookmark if open => { let b = self.book_mut(); if !b.bookmarks.remove(&b.pos) { b.bookmarks.insert(b.pos); } self.save(); }
            Act::Read if open => { let b = self.book_mut(); if !b.read.remove(&b.pos) { b.read.insert(b.pos); } self.save(); }
            Act::Marks => self.marks = !self.marks,
            Act::Tape => self.tape = !self.tape,
            Act::Repeat if open => self.say(true),
            Act::Prev if open => self.go(self.book().pos.saturating_sub(PAGE)),
            Act::Next if open && self.book().pos + PAGE < self.book().words.len() => self.go(self.book().pos + PAGE),
            Act::Add => self.add(),
            Act::Select => { self.picking = !self.picking; self.selected.clear(); }
            Act::DeleteBooks if !self.selected.is_empty() => self.show(Popup::DeleteBooks),
            Act::ConfirmDelete => {
                for i in std::mem::take(&mut self.selected).into_iter().rev() { self.books.remove(i).delete(); }
                self.picking = false;
                self.lib_cursor = 0;
            }
            Act::Voices => {
                self.message = "Fetching the voice list…".into();
                self.spawn_job(|| {
                    let out = std::process::Command::new("curl").args(["-fsSL", "https://huggingface.co/rhasspy/piper-voices/resolve/main/voices.json"]).output();
                    let json = out.ok().and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok());
                    match json.and_then(|v| v.as_object().map(|m| m.keys().filter(|k| !k.ends_with("x_low")).cloned().collect::<Vec<_>>())) {
                        Some(mut list) => { list.sort(); Done::Catalog(list) }
                        None => Done::Message("Could not fetch the voice list. Are you online?".into()),
                    }
                });
            }
            Act::GetVoice(i) => { if let Some(n) = self.catalog.get(i).cloned() { self.message = format!("Downloading {n}… (the first voice also fetches the speech engine, 26 MB)"); self.get_voice(n); } }
            Act::Dicts => self.show(Popup::Dicts),
            Act::GetDict(0) => {
                self.message = "Downloading Webster 1913…".into();
                self.spawn_job(|| match run_curl("https://raw.githubusercontent.com/matthewreagan/WebstersEnglishDictionary/master/dictionary_compact.json", &book::dir().join("dicts/webster.json")) {
                    Ok(()) => Done::Message("Webster 1913 is ready and in use.".into()), Err(e) => Done::Message(e) });
                self.prefs.dict = "webster".into();
                self.webster = None;
            }
            Act::GetDict(1) => self.prefs.dict = "wordnet".into(),
            Act::GetDict(_) => self.prefs.dict = "online".into(),
            Act::Quit => self.show(Popup::Quit),
            Act::Theme(i) => self.prefs.theme = i,
            Act::Toggle(i) => { let f = (TOGGLES[i].1)(&mut self.prefs); *f = !*f; }
            Act::Font(i) => self.prefs.font = i,
            Act::Sound(i) => self.prefs.sound = i,
            Act::Caret(i) => self.prefs.caret = i,
            Act::Jump(p) if open => self.go(p),
            Act::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            _ => {}
        }
    }
    fn keys(&mut self, ctx: &egui::Context) {
        let press = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
        if press(Modifiers::NONE, Key::Escape) {
            if self.popup != Popup::None || self.settings || self.stats { self.popup = Popup::None; self.settings = false; self.stats = false; }
            else { self.show(Popup::Commands); }
        }
        if self.popup != Popup::None { return; }
        let shift = Modifiers::CTRL | Modifiers::SHIFT;
        if press(shift, Key::P) { self.run(Act::Prev, ctx); }
        if press(shift, Key::N) { self.run(Act::Next, ctx); }
        for (key, act) in [(Key::L, Act::Library), (Key::P, Act::Settings), (Key::S, Act::Stats), (Key::F, Act::Find), (Key::K, Act::Define),
            (Key::D, Act::Bookmark), (Key::B, Act::Marks), (Key::U, Act::Read), (Key::T, Act::Tape), (Key::W, Act::Repeat), (Key::Q, Act::Quit)] {
            if press(Modifiers::CTRL, key) { self.run(act, ctx); }
        }
        if press(Modifiers::CTRL, Key::Plus) || press(Modifiers::CTRL, Key::Equals) { self.prefs.size = (self.prefs.size + 2.0).min(56.0); }
        if press(Modifiers::CTRL, Key::Minus) { self.prefs.size = (self.prefs.size - 2.0).max(16.0); }
        if press(Modifiers::CTRL, Key::Num0) { self.prefs.size = 30.0; }
        if self.open.is_none() {
            if press(Modifiers::SHIFT, Key::Enter) { self.add(); }
            if press(Modifiers::SHIFT, Key::S) { self.run(Act::Select, ctx); }
            if press(Modifiers::SHIFT, Key::Delete) { self.run(Act::DeleteBooks, ctx); }
            let (n, cols) = (self.books.len(), self.cols.max(1));
            for (key, delta) in [(Key::ArrowRight, 1isize), (Key::ArrowLeft, -1), (Key::ArrowDown, cols as isize), (Key::ArrowUp, -(cols as isize))] {
                if press(Modifiers::NONE, key) && n > 0 { self.lib_cursor = (self.lib_cursor as isize + delta).clamp(0, n as isize - 1) as usize; }
            }
            if press(Modifiers::NONE, Key::Space) && self.picking && self.lib_cursor < n && !self.selected.remove(&self.lib_cursor) { self.selected.insert(self.lib_cursor); }
            if press(Modifiers::NONE, Key::Enter) && self.lib_cursor < n && !self.stats {
                if self.picking { if !self.selected.remove(&self.lib_cursor) { self.selected.insert(self.lib_cursor); } }
                else { self.open = Some(self.lib_cursor); self.go(self.books[self.lib_cursor].pos); }
            }
            return;
        }
        if self.settings || self.stats || self.popup != Popup::None { return; }
        let now = ctx.input(|i| i.time);
        for event in ctx.input(|i| i.events.clone()) {
            match event {
                egui::Event::Text(t) => t.chars().for_each(|c| self.type_char(c, now)),
                egui::Event::Key { key: Key::Backspace, pressed: true, modifiers, .. } => {
                    self.last_key = ('\u{8}', now);
                    if modifiers.ctrl { self.typed.last_mut().unwrap().clear(); }
                    else if self.typed.last_mut().unwrap().pop().is_none() && self.typed.len() > 1 { self.typed.pop(); }
                }
                egui::Event::Key { key: Key::Enter, pressed: true, repeat: false, modifiers, .. } if (modifiers.is_none() || modifiers.shift_only()) && self.complete() => self.advance(),
                egui::Event::Key { key: Key::Tab, pressed: true, modifiers, .. } if modifiers.is_none() => self.typed = vec![String::new()],
                _ => {}
            }
        }
    }
    fn popup_ui(&mut self, ctx: &egui::Context) {
        if self.popup == Popup::None { return; }
        let mut chosen = None;
        let shown = egui::Window::new("popup").title_bar(false).resizable(false).anchor(Align2::CENTER_TOP, [0.0, 90.0]).fixed_size([560.0, 400.0]).show(ctx, |ui| {
            match &self.popup {
                Popup::Define(text) => {
                    egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| ui.label(text));
                    ui.weak("Click anywhere or press Esc to close");
                }
                Popup::About => {
                    ui.heading(format!("Stilltype {}", env!("CARGO_PKG_VERSION")));
                    ui.label("Read books by typing them.\nA quiet, native reading room for Linux.");
                    ui.separator();
                    ui.label("Built with egui, Piper voices, espeak-ng, Webster 1913, WordNet,\nPoppler and the Noto Serif, Newsreader, Lora, Inter, DM Sans and DM Mono fonts.");
                    ui.weak(format!("Your data lives in {}", book::dir().display()));
                    ui.horizontal(|ui| {
                        if ui.button("Open data folder").clicked() { let _ = std::process::Command::new("xdg-open").arg(book::dir()).spawn(); }
                        if ui.button("Close").clicked() { self.popup = Popup::None; }
                    });
                }
                Popup::Reset => {
                    ui.heading("Delete everything and start fresh?");
                    ui.label("This removes your library, progress, bookmarks, statistics, preferences,\ndownloaded voices, dictionaries and the speech engine.\nYour original book files are not touched.");
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() { self.popup = Popup::None; }
                        if ui.button("Delete everything").clicked() { chosen = Some(Act::ConfirmReset); }
                    });
                }
                Popup::DeleteBooks => {
                    ui.heading(format!("Delete {} book(s) from the library?", self.selected.len()));
                    ui.label("Progress and bookmarks are removed. The files on your computer are kept.");
                    ui.horizontal(|ui| {
                        if ui.button("Keep them").clicked() { self.popup = Popup::None; }
                        if ui.button("Delete").clicked() { chosen = Some(Act::ConfirmDelete); }
                    });
                }
                Popup::Quit => {
                    ui.heading("Are you sure you want to quit?");
                    if ui.button("Keep reading").clicked() { self.popup = Popup::None; }
                    if ui.button("Quit").clicked() { chosen = Some(Act::Close); }
                }
                _ => {
                    let (down, up, enter) = ui.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::ArrowDown), i.consume_key(Modifiers::NONE, Key::ArrowUp), i.consume_key(Modifiers::NONE, Key::Enter)));
                    let edit = ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Search…").desired_width(f32::INFINITY));
                    edit.request_focus();
                    if edit.changed() { self.choice = 0; }
                    let items = self.items();
                    if down { self.choice += 1; }
                    if up { self.choice = self.choice.saturating_sub(1); }
                    self.choice = self.choice.min(items.len().saturating_sub(1));
                    egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                        for (n, (label, act)) in items.iter().enumerate() {
                            let row = ui.selectable_label(n == self.choice, label);
                            if n == self.choice && (up || down) { row.scroll_to_me(None); }
                            if row.clicked() || (enter && n == self.choice) { chosen = Some(*act); }
                        }
                    });
                }
            }
        });
        if matches!(self.popup, Popup::Define(_)) && ctx.input(|i| i.pointer.any_pressed()) { self.popup = Popup::None; }
        if let (Some(r), Some(pos)) = (&shown, ctx.input(|i| if i.pointer.any_pressed() { i.pointer.interact_pos() } else { None })) {
            if !r.response.rect.contains(pos) && pos.y > 70.0 && ctx.layer_id_at(pos).is_none_or(|l| l.order == egui::Order::Background) { self.popup = Popup::None; }
        }
        if let Some(act) = chosen { let keep = matches!(act, Act::GetVoice(_)); self.run(act, ctx); if keep { self.popup = Popup::None; } }
    }
    fn items(&mut self) -> Vec<(String, Act)> {
        let q = self.query.to_lowercase();
        let filter = |list: Vec<(String, Act)>| -> Vec<(String, Act)> { list.into_iter().filter(|(l, _)| q.split_whitespace().all(|p| l.to_lowercase().contains(p))).collect() };
        if self.popup == Popup::Voices {
            return filter(self.catalog.iter().enumerate().map(|(i, n)| { let p: Vec<&str> = n.split('-').collect(); (format!("{} · {} · {}", p.get(1).unwrap_or(&"").replace('_', " "), p[0], p.get(2).unwrap_or(&"")), Act::GetVoice(i)) }).collect());
        }
        if self.popup == Popup::Dicts {
            return vec![("Download Webster 1913 (offline, 25 MB)".to_owned(), Act::GetDict(0)), ("Use WordNet (offline, needs the wordnet package)".into(), Act::GetDict(1)), ("Use Wiktionary (online)".into(), Act::GetDict(2))];
        }
        if self.popup == Popup::Find {
            if q.chars().count() < 2 { return vec![]; }
            let b = self.book();
            let n = q.split_whitespace().count().max(1);
            return (0..b.words.len()).filter_map(|i| {
                let span = b.words[i..(i + n).min(b.words.len())].join(" ").to_lowercase().chars().map(plain).collect::<String>();
                span.contains(q.trim()).then(|| (format!("…{}…", b.words[i.saturating_sub(4)..(i + 8).min(b.words.len())].join(" ")), Act::Jump(i)))
            }).take(60).collect();
        }
        let mut list: Vec<(String, Act)> = [("Open library  (Ctrl+L)", Act::Library), ("Preferences  (Ctrl+P)", Act::Settings), ("Statistics  (Ctrl+S)", Act::Stats),
            ("Find in book  (Ctrl+F)", Act::Find), ("Dictionary  (Ctrl+K)", Act::Define), ("Bookmark  (Ctrl+D)", Act::Bookmark), ("Bookmark list  (Ctrl+B)", Act::Marks),
            ("Read / unread  (Ctrl+U)", Act::Read), ("Tape mode  (Ctrl+T)", Act::Tape), ("Add books  (Shift+Enter)", Act::Add), ("Download voices…", Act::Voices), ("Dictionaries…", Act::Dicts), ("About Stilltype", Act::About), ("Delete all my data and start fresh", Act::Reset), ("Quit  (Ctrl+Q)", Act::Quit)]
            .into_iter().map(|(a, b)| (a.to_owned(), b)).collect();
        list.extend(THEMES.iter().enumerate().map(|(i, t)| (format!("Theme: {}", t.0), Act::Theme(i))));
        list.extend(TOGGLES.iter().enumerate().map(|(i, t)| (format!("{}: turn {}", t.0, if *(t.1)(&mut self.prefs) { "off" } else { "on" }), Act::Toggle(i))));
        list.extend(SOUNDS.iter().enumerate().map(|(i, s)| (format!("Keyboard sound: {s}"), Act::Sound(i))));
        list.extend(CARETS.iter().enumerate().map(|(i, s)| (format!("Caret: {s}"), Act::Caret(i))));
        list.extend(ui::FONTS.iter().enumerate().map(|(i, f)| (format!("Font: {f}"), Act::Font(i))));
        list.retain(|(label, _)| q.split_whitespace().all(|part| label.to_lowercase().contains(part)));
        list
    }
    fn resize_edges(&self, ctx: &egui::Context) {
        use egui::{CursorIcon as C, ResizeDirection as D};
        if ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)) { return; }
        let (rect, Some(p)) = (ctx.screen_rect(), ctx.input(|i| i.pointer.hover_pos())) else { return };
        let m = 6.0;
        let (l, r, t, b) = (p.x - rect.left() < m, rect.right() - p.x < m, p.y - rect.top() < m, rect.bottom() - p.y < m);
        let hit = match (l, r, t, b) {
            (true, _, true, _) => Some((D::NorthWest, C::ResizeNorthWest)), (_, true, true, _) => Some((D::NorthEast, C::ResizeNorthEast)),
            (true, _, _, true) => Some((D::SouthWest, C::ResizeSouthWest)), (_, true, _, true) => Some((D::SouthEast, C::ResizeSouthEast)),
            (true, ..) => Some((D::West, C::ResizeWest)), (_, true, ..) => Some((D::East, C::ResizeEast)),
            (_, _, true, _) => Some((D::North, C::ResizeNorth)), (.., true) => Some((D::South, C::ResizeSouth)), _ => None,
        };
        if let Some((dir, cursor)) = hit {
            ctx.set_cursor_icon(cursor);
            if ctx.input(|i| i.pointer.primary_pressed()) { ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir)); }
        }
    }
    fn windows(&mut self, ctx: &egui::Context) {
        let mut act = None;
        let mut preview: Option<(usize, String)> = None;
        let voices = self.audio.voices().to_vec();
        if self.prefs.voice.is_empty() { if let Some(v) = voices.first() { self.prefs.voice = v.0.clone(); } }
        let mut open = self.settings;
        let shown = egui::Window::new("Preferences").open(&mut open).anchor(Align2::RIGHT_TOP, [-10.0, 74.0]).resizable(false).collapsible(false).fixed_size([380.0, 700.0]).vscroll(true).show(ctx, |ui| {
            let p = &mut self.prefs;
            egui::ComboBox::from_label("Theme").selected_text(THEMES[p.theme].0).show_ui(ui, |ui| for (i, t) in THEMES.iter().enumerate() { ui.selectable_value(&mut p.theme, i, t.0); });
            egui::ComboBox::from_label("Font").selected_text(ui::FONTS[p.font.min(6)]).show_ui(ui, |ui| for (i, f) in ui::FONTS.iter().enumerate() { ui.selectable_value(&mut p.font, i, *f); });
            if ui.button("Choose my own font file…").clicked() {
                if let Some(f) = rfd::FileDialog::new().add_filter("Fonts", &["ttf", "otf"]).pick_file() {
                    p.custom_font = f.display().to_string();
                    p.font = 6;
                    ui::install_fonts(ui.ctx(), &p.custom_font);
                }
            }
            egui::ComboBox::from_label("Caret").selected_text(CARETS[p.caret]).show_ui(ui, |ui| for (i, t) in CARETS.iter().enumerate() { ui.selectable_value(&mut p.caret, i, *t); });
            egui::ComboBox::from_label("Keyboard sound").selected_text(SOUNDS[p.sound]).show_ui(ui, |ui| for (i, t) in SOUNDS.iter().enumerate() { if ui.selectable_value(&mut p.sound, i, *t).clicked() && i > 0 { let c = p.custom_sound.clone(); preview = Some((i, c)); } });
            if ui.button("Choose my own click sound (.wav)…").clicked() {
                if let Some(f) = rfd::FileDialog::new().add_filter("WAV audio", &["wav"]).pick_file() { p.custom_sound = f.display().to_string(); p.sound = SOUNDS.len() - 1; }
            }
            let current = voices.iter().find(|v| v.0 == p.voice).map_or("None found", |v| v.1.as_str());
            egui::ComboBox::from_label("Voice").selected_text(current).show_ui(ui, |ui| for v in &voices { ui.selectable_value(&mut p.voice, v.0.clone(), &v.1); });
            ui.add(egui::Slider::new(&mut p.size, 16.0..=56.0).text("Text size"));
            let name = ui::pace_name(p.rate);
            ui.add(egui::Slider::new(&mut p.rate, 0.6..=2.4).text(name));
            ui.horizontal_wrapped(|ui| for (name, v) in PRESETS { if ui.selectable_label((p.rate - v).abs() < 0.01, format!("{name} {v}")).clicked() { p.rate = v; p.match_pace = false; } });
            if p.match_pace { ui.weak("Matching your typing: it speeds up with you (up to 2.4)."); }
            ui.add(egui::Slider::new(&mut p.speech_volume, 0.0..=1.0).text("Speech volume"));
            ui.add(egui::Slider::new(&mut p.sound_volume, 0.0..=1.0).text("Keyboard volume"));
            ui.horizontal_wrapped(|ui| {
                if ui.button("Download voices…").clicked() { act = Some(Act::Voices); }
                if ui.button("Dictionaries…").clicked() { act = Some(Act::Dicts); }
                if ui.button("About").clicked() { act = Some(Act::About); }
            });
            ui.weak(format!("Dictionary: {}", p.dict));
            for (name, field) in TOGGLES { ui.checkbox(field(p), name); }
        });
        // Clicking anywhere on the page outside the panel closes it.
        if let (Some(r), Some(pos)) = (&shown, ctx.input(|i| if i.pointer.any_pressed() { i.pointer.interact_pos() } else { None })) {
            if !r.response.rect.contains(pos) && pos.y > 70.0 && ctx.layer_id_at(pos).is_none_or(|l| l.order == egui::Order::Background) { open = false; }
        }
        self.settings = open;
        if let Some((i, c)) = preview { self.audio.click(i, self.prefs.sound_volume, 11, &c); }
        if let Some(a) = act { self.run(a, ctx); }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.clock = ctx.input(|i| i.time);
        self.audio.set_master(self.prefs.master);
        self.poll_jobs(ctx);
        if self.prefs.onboarded { self.keys(ctx); }
        let (_, bg, text, _, accent) = THEMES[self.prefs.theme];
        ui::apply(ctx, rgb(bg), rgb(text), rgb(accent), bg > 0x808080);
        if ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO) { self.focus = false; }
        ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(if bg > 0x808080 { egui::SystemTheme::Light } else { egui::SystemTheme::Dark }));
        let error = self.audio.error();
        if !error.is_empty() { self.message = error; }
        self.top_bar(ctx);
        if self.open.is_some() && self.prefs.onboarded {
            // Rails fade while you type and return when the mouse moves.
            let alpha = 1.0 - 0.8 * ctx.animate_bool_with_time("focus".into(), self.focus, 0.5);
            egui::SidePanel::left("contents").default_width(250.0).show(ctx, |ui| { ui.multiply_opacity(alpha); self.contents(ui) });
            if ctx.screen_rect().width() > 1100.0 {
                egui::SidePanel::right("session").exact_width(210.0).resizable(false).show_separator_line(false).show(ctx, |ui| { ui.multiply_opacity(alpha); self.session(ui) });
            }
        }
        egui::CentralPanel::default().show(ctx, |ui| if !self.prefs.onboarded { self.onboarding(ui) } else if self.stats { self.stats_view(ui) } else if self.open.is_some() {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.reader(ui));
        } else { self.library(ui) });
        self.windows(ctx);
        self.resize_edges(ctx);
        let dim = rgb(THEMES[self.prefs.theme].3);
        ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, "border".into())).rect_stroke(ctx.screen_rect(), 0.0, (1.0_f32, dim.gamma_multiply(0.5)), egui::StrokeKind::Inside);
        self.popup_ui(ctx);
        // Buttons must not swallow Space or Enter while typing.
        if self.popup == Popup::None && !self.settings {
            ctx.memory_mut(|m| if let Some(id) = m.focused() { m.surrender_focus(id) });
        }
    }
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("prefs", serde_json::to_string(&self.prefs).unwrap_or_default());
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1200.0, 850.0]).with_app_id("io.stilltype.Stilltype").with_decorations(false).with_min_inner_size([700.0, 500.0]),
        ..Default::default()
    };
    eframe::run_native("Stilltype", options, Box::new(|cc| {
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let prefs: Prefs = cc.storage.and_then(|s| s.get_string("prefs")).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        ui::install_fonts(&cc.egui_ctx, &prefs.custom_font);
        Ok(Box::new(App {
            covers: Default::default(), picking: false, focus: false, page_at: 0.0, session: (0, 0.0, 0.0), clock: 0.0,
            books: book::library(), open: None, typed: vec![String::new()], prefs, audio: Audio::new(cc.egui_ctx.clone()),
            popup: Popup::None, query: String::new(), choice: 0, settings: false, stats: false, tape: false, marks: false,
            selected: BTreeSet::new(), deleting: false, message: String::new(),
            step: 0, catalog: vec![], jobs: mpsc::channel(), webster: None, lib_cursor: 0, cols: 4,
            started: None, last_key: (' ', 0.0), last_wpm: None, spaces: vec![],
        }))
    }))
}
