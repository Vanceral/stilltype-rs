//! Speech (tts_worker.py, a separate process) and key clicks, mixed into one pacat stream.
use std::{collections::HashMap, io::{BufRead, BufReader, Write}, os::fd::AsRawFd, process::*, sync::{Arc, Condvar, Mutex}, thread, time::Duration};

#[derive(Default)]
struct State {
    playing: Vec<(bool, Arc<Vec<i16>>, usize, f32)>, // is speech, samples, position, gain
    cache: HashMap<String, Option<Arc<Vec<i16>>>>,
    wanted: Option<(String, f32)>,
    error: String,
    master: f32,
}
type Shared = Arc<(Mutex<State>, Condvar)>;
struct Engine { child: Child, stdin: ChildStdin, keys: Arc<Mutex<std::collections::VecDeque<String>>> }
pub struct Audio {
    state: Shared,
    engines: Vec<(String, Engine)>,
    voices: Vec<(String, String)>,
    ctx: eframe::egui::Context,
    custom: Option<(String, Arc<Vec<i16>>)>,
}

/// Where Piper's standalone program lives: bundled in an AppImage, or downloaded into the data folder.
pub fn engine_dir() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let here = exe.parent()?;
    [std::env::var("STILLTYPE_PIPER").ok().map(Into::into), Some(here.join("../share/stilltype/piper")), Some(here.join("piper")), Some(crate::book::dir().join("piper"))]
        .into_iter().flatten().find(|d| d.join("piper").exists())
}
pub fn voices_dir() -> std::path::PathBuf { crate::book::dir().join("voices") }
fn has_espeak() -> bool {
    engine_dir().is_some_and(|d| d.join("espeak-ng").exists()) || Command::new("espeak-ng").arg("--version").output().is_ok()
}
fn scan_voices() -> Vec<(String, String)> {
    let mut list: Vec<(String, String)> = [voices_dir()].iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "onnx"))
        .map(|e| {
            let stem = e.path().file_stem().unwrap().to_string_lossy().to_string();
            let mut p = stem.split('-');
            let (region, name, quality) = (p.next().unwrap_or(""), p.next().unwrap_or(&stem), p.next().unwrap_or(""));
            (e.path().display().to_string(), format!("{} ({}) · {quality} · natural", name.replace('_', " "), region.rsplit('_').next().unwrap_or("")))
        }).collect();
    list.sort_by(|a, b| a.1.cmp(&b.1));
    if has_espeak() { list.push(("espeak".into(), "Robotic (espeak-ng)".into())); }
    list
}

fn deliver(shared: &Shared, key: &str, clip: Vec<i16>, ctx: &eframe::egui::Context) {
    let mut s = shared.0.lock().unwrap();
    let clip = Arc::new(clip);
    s.cache.insert(key.into(), Some(clip.clone()));
    if let Some((_, gain)) = s.wanted.take_if(|w| w.0 == key) {
        s.playing.retain(|p| !p.0);
        s.playing.push((true, clip, 0, gain));
        shared.1.notify_one();
    }
    ctx.request_repaint();
}

/// 22 kHz WAV from the worker to 48 kHz samples.
fn decode(wav: &[u8]) -> Vec<i16> {
    let rate = wav.get(24..28).map_or(22050, |b| u32::from_le_bytes(b.try_into().unwrap()));
    let start = wav.windows(4).position(|w| w == b"data").map_or(44, |p| p + 8);
    let s: Vec<i16> = wav.get(start..).unwrap_or(&[]).chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    let step = rate as f32 / 48000.0;
    (0..(s.len().saturating_sub(1) as f32 / step) as usize)
        .map(|n| {
            let at = n as f32 * step;
            let i = at as usize;
            (s[i] as f32 + (s[i + 1] as f32 - s[i] as f32) * (at - i as f32)) as i16
        })
        .collect()
}

fn mixer(state: Arc<(Mutex<State>, Condvar)>) {
    let mut out: Option<Child> = None;
    let mut idle = 0;
    loop {
        let mut mix = [0f32; 480];
        {
            let (lock, wake) = &*state;
            let mut s = lock.lock().unwrap();
            if s.playing.is_empty() && (out.is_none() || idle > 9000) {
                if let Some(mut p) = out.take() {
                    let _ = p.kill();
                    let _ = p.wait();
                }
                s = wake.wait_while(s, |s| s.playing.is_empty()).unwrap();
            }
            idle = if s.playing.is_empty() { idle + 1 } else { 0 };
            let master = s.master;
            for (_, samples, at, gain) in s.playing.iter_mut() {
                for (m, v) in mix.iter_mut().zip(&samples[*at..]) {
                    *m += *v as f32 * *gain * master;
                }
                *at += 480;
            }
            s.playing.retain(|p| p.2 < p.1.len());
        }
        if out.is_none() {
            out = Command::new("pacat")
                .args(["--raw", "--rate=48000", "--channels=1", "--format=s16le", "--latency-msec=30", "--client-name=Stilltype"])
                .stdin(Stdio::piped())
                .spawn()
                .ok();
            // A small pipe keeps latency low.
            if let Some(pipe) = out.as_ref().and_then(|p| p.stdin.as_ref()) {
                unsafe { libc::fcntl(pipe.as_raw_fd(), libc::F_SETPIPE_SZ, 4096) };
            }
        }
        let bytes: Vec<u8> = mix.iter().flat_map(|v| (v.clamp(-32768.0, 32767.0) as i16).to_le_bytes()).collect();
        if !out.as_mut().and_then(|p| p.stdin.as_mut()).is_some_and(|i| i.write_all(&bytes).is_ok()) {
            out = None;
            let mut s = state.0.lock().unwrap();
            s.error = "Audio output failed (is pacat installed?)".into();
            s.playing.clear();
            drop(s);
            thread::sleep(Duration::from_secs(1));
        }
    }
}

impl Audio {
    pub fn new(ctx: eframe::egui::Context) -> Self {
        let state: Shared = Default::default();
        let shared = state.clone();
        thread::spawn(move || mixer(shared));
        Audio { state, engines: vec![], voices: scan_voices(), ctx, custom: None }
    }
    pub fn set_master(&self, v: f32) { self.state.0.lock().unwrap().master = v; }
    pub fn reset(&mut self) {
        for (_, mut e) in self.engines.drain(..) { let _ = e.child.kill(); let _ = e.child.wait(); }
        { let mut s = self.state.0.lock().unwrap(); s.cache.clear(); s.playing.clear(); s.wanted = None; }
        self.voices = scan_voices();
    }
    pub fn refresh_voices(&mut self) { self.voices = scan_voices(); }
    pub fn voices(&self) -> &[(String, String)] { &self.voices }
    pub fn error(&self) -> String { std::mem::take(&mut self.state.0.lock().unwrap().error) }
    fn engine(&mut self, voice: &str, rate: f32) -> Option<&mut Engine> {
        let id = format!("{voice}|{:.0}", rate * 10.0);
        if let Some(i) = self.engines.iter().position(|e| e.0 == id) {
            return Some(&mut self.engines[i].1);
        }
        let dir = engine_dir()?;
        if self.engines.len() >= 3 {
            let (_, mut old) = self.engines.remove(0);
            let _ = old.child.kill();
            let _ = old.child.wait();
        }
        let out = crate::book::dir().join("tmp");
        let _ = std::fs::create_dir_all(&out);
        let mut child = Command::new(dir.join("piper"))
            .args(["--model", voice, "--output_dir"]).arg(&out)
            .args(["--length_scale", &format!("{:.2}", 1.0 / rate), "--sentence_silence", "0", "--espeak_data"]).arg(dir.join("espeak-ng-data"))
            .env("LD_LIBRARY_PATH", &dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let (stdin, stdout) = (child.stdin.take()?, child.stdout.take()?);
        let keys: Arc<Mutex<std::collections::VecDeque<String>>> = Default::default();
        let (queue, shared, ctx) = (keys.clone(), self.state.clone(), self.ctx.clone());
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let path = line.trim().to_owned();
                let Some(key) = queue.lock().unwrap().pop_front() else { continue };
                if let Ok(wav) = std::fs::read(&path) {
                    let _ = std::fs::remove_file(&path);
                    deliver(&shared, &key, decode(&wav), &ctx);
                }
            }
        });
        self.engines.push((id, Engine { child, stdin, keys }));
        self.engines.last_mut().map(|e| &mut e.1)
    }
    fn synthesize(&mut self, key: &str, word: &str, voice: &str, rate: f32) {
        if voice.ends_with(".onnx") {
            match self.engine(voice, rate) {
                Some(e) => {
                    e.keys.lock().unwrap().push_back(key.to_owned());
                    let _ = writeln!(e.stdin, "{word}");
                }
                None => self.state.0.lock().unwrap().error = "Speech engine missing: use Download voices".into(),
            }
            return;
        }
        let (shared, ctx, key, word) = (self.state.clone(), self.ctx.clone(), key.to_owned(), word.to_owned());
        let program = engine_dir().map(|d| d.join("espeak-ng")).filter(|p| p.exists()).unwrap_or("espeak-ng".into());
        let data = engine_dir().map(|d| d.join("espeak-ng-data"));
        thread::spawn(move || {
            let mut c = Command::new(program);
            c.args(["--stdout", "-s", &((175.0 * rate) as i32).to_string(), "-v", "en-us"]);
            if let Some(d) = data { c.arg("--path").arg(d.parent().unwrap_or(&d)); }
            if let Ok(o) = c.arg("--").arg(word).output() { deliver(&shared, &key, decode(&o.stdout), &ctx); }
        });
    }
    /// Says a word, or only prepares it when `now` is false.
    pub fn speak(&mut self, word: &str, voice: &str, rate: f32, gain: f32, now: bool) {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        if word.is_empty() { return; }
        let key = format!("{voice}|{rate}|{word}");
        let known = {
            let mut s = self.state.0.lock().unwrap();
            if s.cache.len() > 500 { s.cache.clear(); }
            let known = s.cache.get(&key).cloned();
            if now {
                match &known {
                    Some(Some(clip)) => {
                        s.playing.retain(|p| !p.0);
                        s.playing.push((true, clip.clone(), 0, gain));
                        self.state.1.notify_one();
                    }
                    _ => s.wanted = Some((key.clone(), gain)),
                }
            }
            if known.is_none() { s.cache.insert(key.clone(), None); }
            known
        };
        if known.is_none() { self.synthesize(&key, word, voice, rate); }
    }
    /// kind 1..=12 is a synthesized switch; anything higher plays the user's own file.
    pub fn click(&mut self, kind: usize, gain: f32, seed: u32, custom: &str) {
        let clip = if kind > PROFILES.len() {
            match self.custom.as_ref().filter(|c| c.0 == custom) {
                Some(c) => c.1.clone(),
                None => {
                    let clip = Arc::new(decode(&std::fs::read(custom).unwrap_or_default()));
                    self.custom = Some((custom.to_owned(), clip.clone()));
                    clip
                }
            }
        } else { Arc::new(synth(kind, seed)) };
        if clip.is_empty() { return; }
        self.state.0.lock().unwrap().playing.push((false, clip, 0, gain));
        self.state.1.notify_one();
    }
}

/// noise tone, noise decay, resonant body modes (Hz, decay s, level), key-up delay s (0 = none)
struct Profile { noise: f32, decay: f32, modes: &'static [(f32, f32, f32)], up: f32 }
const PROFILES: [Profile; 12] = [
    Profile { noise: 700.0, decay: 0.012, modes: &[(95.0, 0.06, 1.0), (190.0, 0.04, 0.6), (310.0, 0.025, 0.3)], up: 0.0 },            // thock
    Profile { noise: 3500.0, decay: 0.006, modes: &[(1800.0, 0.02, 0.5), (4200.0, 0.012, 0.3)], up: 0.0 },                              // clack
    Profile { noise: 1500.0, decay: 0.008, modes: &[(260.0, 0.03, 0.5), (520.0, 0.02, 0.2)], up: 0.0 },                                 // soft linear
    Profile { noise: 2600.0, decay: 0.009, modes: &[(1400.0, 0.05, 0.6), (2300.0, 0.035, 0.4), (180.0, 0.08, 0.5)], up: 0.0 },         // typewriter
    Profile { noise: 900.0, decay: 0.004, modes: &[(420.0, 0.05, 1.0), (840.0, 0.03, 0.3)], up: 0.0 },                                  // bubble pop
    Profile { noise: 4200.0, decay: 0.004, modes: &[(3200.0, 0.008, 0.9), (5200.0, 0.005, 0.5), (140.0, 0.03, 0.5)], up: 0.075 },      // cherry blue
    Profile { noise: 1800.0, decay: 0.008, modes: &[(220.0, 0.035, 0.7), (900.0, 0.015, 0.3)], up: 0.08 },                              // cherry brown
    Profile { noise: 600.0, decay: 0.015, modes: &[(140.0, 0.07, 1.0), (280.0, 0.05, 0.5), (70.0, 0.09, 0.5)], up: 0.0 },              // topre
    Profile { noise: 3000.0, decay: 0.01, modes: &[(2100.0, 0.03, 0.7), (1200.0, 0.06, 0.6), (320.0, 0.1, 0.8)], up: 0.09 },           // buckling spring
    Profile { noise: 1200.0, decay: 0.006, modes: &[(520.0, 0.03, 1.0), (780.0, 0.025, 0.5), (1300.0, 0.015, 0.3)], up: 0.0 },        // wooden
    Profile { noise: 2500.0, decay: 0.003, modes: &[(880.0, 0.08, 0.6), (1320.0, 0.06, 0.4), (1760.0, 0.05, 0.25)], up: 0.0 },        // glass
    Profile { noise: 3000.0, decay: 0.005, modes: &[(900.0, 0.012, 0.5), (2400.0, 0.01, 0.3)], up: 0.0 },                              // laptop
];
fn rand(r: &mut u32) -> f32 {
    *r ^= *r << 13;
    *r ^= *r >> 17;
    *r ^= *r << 5;
    *r as f32 / u32::MAX as f32 * 2.0 - 1.0
}
fn strike(out: &mut [f32], start: usize, noise: f32, decay: f32, modes: &[(f32, f32, f32)], gain: f32, jitter: f32, r: &mut u32) {
    let w = std::f32::consts::TAU * noise / 48000.0;
    let alpha = w.sin() / 2.0;
    let (mut x, mut y) = ([0f32; 2], [0f32; 2]);
    for n in 0..out.len().saturating_sub(start).min(9600) {
        let t = n as f32 / 48000.0;
        let input = rand(r);
        let o = (alpha * (input - x[1]) + 2.0 * w.cos() * y[0] - (1.0 - alpha) * y[1]) / (1.0 + alpha);
        x = [input, x[0]];
        y = [o, y[0]];
        let mut v = o * 2.2 * (-t / decay).exp();
        for &(f, d, a) in modes { v += a * (std::f32::consts::TAU * f * jitter * t).sin() * (-t / d).exp(); }
        out[start + n] += v * gain;
    }
}
fn synth(kind: usize, mut seed: u32) -> Vec<i16> {
    let p = &PROFILES[kind - 1];
    let mut r = seed | 1;
    seed = 0;
    let _ = seed;
    let jitter = 1.0 + 0.035 * rand(&mut r);
    let mut out = vec![0f32; 14400];
    strike(&mut out, 0, p.noise, p.decay, p.modes, 1.0, jitter, &mut r);
    if p.up > 0.0 {
        let soft: Vec<(f32, f32, f32)> = p.modes.iter().map(|&(f, d, a)| (f * 1.15, d * 0.6, a * 0.45)).collect();
        strike(&mut out, (p.up * 48000.0) as usize, p.noise * 1.3, p.decay * 0.7, &soft, 0.5, jitter, &mut r);
    }
    let peak = out.iter().fold(0.01_f32, |m, v| m.max(v.abs()));
    out.iter().map(|v| (v / peak * 24000.0) as i16).collect()
}

impl Drop for Audio {
    fn drop(&mut self) {
        for (_, mut e) in self.engines.drain(..) {
            let _ = e.child.kill();
            let _ = e.child.wait();
        }
    }
}
