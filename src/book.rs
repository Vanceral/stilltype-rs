//! Importing (TXT, Markdown, EPUB, PDF) and saving books. No UI code here.
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeSet, HashMap}, fs, io::Read, path::{Path, PathBuf}};

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Book {
    pub title: String,
    pub words: Vec<String>,
    /// (title, index of first word)
    pub chapters: Vec<(String, usize)>,
    /// First word of each source page (PDF only).
    pub pages: Vec<usize>,
    pub pos: usize,
    pub bookmarks: BTreeSet<usize>,
    pub read: BTreeSet<usize>,
}

pub fn dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| ".".into()).join("stilltype-rs")
}

impl Book {
    pub fn cover_file(&self) -> PathBuf { self.file().with_extension("cover") }
    fn file(&self) -> PathBuf {
        let safe: String = self.title.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).take(80).collect();
        dir().join(format!("{safe}.json"))
    }
    /// Writes a temporary file first so a crash cannot corrupt the library.
    pub fn save(&self) -> Result<(), String> {
        let path = self.file();
        let tmp = path.with_extension("tmp");
        fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
        fs::write(&tmp, serde_json::to_vec(self).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        fs::rename(tmp, path).map_err(|e| e.to_string())
    }
    pub fn delete(&self) {
        let _ = fs::remove_file(self.file());
        let _ = fs::remove_file(self.cover_file());
    }
    fn push(&mut self, title: Option<String>, text: &str) {
        let start = self.words.len();
        self.words.extend(text.split_whitespace().map(str::to_owned));
        if let Some(t) = title {
            if self.words.len() > start {
                self.chapters.push((t, start));
            }
        }
    }
}

pub fn library() -> Vec<Book> {
    let Ok(entries) = fs::read_dir(dir()) else { return vec![] };
    let mut books: Vec<Book> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_slice(&fs::read(e.path()).ok()?).ok())
        .collect();
    books.sort_by_key(|b| b.title.to_lowercase());
    books
}

pub fn import(path: &Path) -> Result<Book, String> {
    let title = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Untitled").to_owned();
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
    let mut book = Book { title, ..Default::default() };
    match ext.as_str() {
        "epub" => epub(path, &mut book)?,
        "pdf" => {
            for page in crate::pdf::pages(path)? {
                book.pages.push(book.words.len());
                let mut first = true;
                for line in page.lines().map(str::trim).filter(|l| !l.is_empty()) {
                    let lower = line.to_lowercase();
                    let named = ["chapter ", "book ", "part "].iter().any(|p| lower.starts_with(p)) && line.len() < 40;
                    let caps = first && line.len() > 3 && line.len() < 50 && line.chars().any(char::is_alphabetic) && !line.chars().any(char::is_lowercase);
                    book.push((named || caps).then(|| line.to_owned()), line);
                    first = false;
                }
            }
        }
        _ => {
            for line in fs::read_to_string(path).map_err(|e| e.to_string())?.lines() {
                let t = line.trim().trim_start_matches('#').trim();
                let heading = (line.starts_with('#') || t.to_lowercase().starts_with("chapter ")) && t.len() < 80;
                book.push(heading.then(|| t.to_owned()), t);
            }
        }
    }
    if book.words.is_empty() {
        return Err("No text found".into());
    }
    if book.chapters.first().is_none_or(|c| c.1 > 0) {
        book.chapters.insert(0, ("Beginning".into(), 0));
    }
    Ok(book)
}

/// Cover art: page one of a PDF, or the image an EPUB marks as its cover.
pub fn save_cover(path: &Path, book: &Book) {
    let target = book.cover_file();
    match path.extension().and_then(|x| x.to_str()).map(str::to_lowercase).as_deref() {
        Some("pdf") => {
            if let Ok(o) = std::process::Command::new("pdftoppm").args(["-f", "1", "-l", "1", "-singlefile", "-png", "-r", "60"]).arg(path).output_to_stdout() {
                let _ = fs::write(target, o);
            }
        }
        Some("epub") => {
            if let Some(bytes) = epub_cover(path) { let _ = fs::write(target, bytes); }
        }
        _ => {}
    }
}
trait ToStdout { fn output_to_stdout(&mut self) -> Result<Vec<u8>, ()>; }
impl ToStdout for std::process::Command {
    fn output_to_stdout(&mut self) -> Result<Vec<u8>, ()> {
        let o = self.output().map_err(|_| ())?;
        if o.status.success() && !o.stdout.is_empty() { Ok(o.stdout) } else { Err(()) }
    }
}
fn epub_cover(path: &Path) -> Option<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(fs::File::open(path).ok()?).ok()?;
    let mut read = |name: &str| {
        let mut bytes = vec![];
        zip.by_name(name).ok()?.read_to_end(&mut bytes).ok()?;
        Some(bytes)
    };
    let container = String::from_utf8(read("META-INF/container.xml")?).ok()?;
    let opf_path = parse(&container).ok()?.descendants().find_map(|n| n.attribute("full-path").map(str::to_owned))?;
    let text = String::from_utf8(read(&opf_path)?).ok()?;
    let opf = parse(&text).ok()?;
    let meta = opf.descendants().find(|n| n.attribute("name") == Some("cover")).and_then(|n| n.attribute("content"));
    let item = opf.descendants().find(|n| n.tag_name().name() == "item" && (n.attribute("properties").is_some_and(|p| p.contains("cover-image")) || (meta.is_some() && n.attribute("id") == meta)))?;
    read(&join(opf_path.rsplit_once('/').map_or("", |x| x.0), item.attribute("href")?))
}

fn join(base: &str, href: &str) -> String {
    let href = href.split('#').next().unwrap_or("").replace("%20", " ");
    let mut parts: Vec<&str> = base.split('/').filter(|p| !p.is_empty()).collect();
    for p in href.split('/') {
        match p {
            ".." => { parts.pop(); }
            "." | "" => {}
            _ => parts.push(p),
        }
    }
    parts.join("/")
}

fn parse(xml: &str) -> Result<roxmltree::Document<'_>, String> {
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    roxmltree::Document::parse_with_options(xml, options).map_err(|e| e.to_string())
}

fn epub(path: &Path, book: &mut Book) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(fs::File::open(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut read = |name: &str| -> Result<String, String> {
        let mut s = String::new();
        zip.by_name(name).map_err(|e| format!("{name}: {e}"))?.read_to_string(&mut s).map_err(|e| e.to_string())?;
        Ok(s.replace("&nbsp;", " "))
    };
    let container = read("META-INF/container.xml")?;
    let opf_path = parse(&container)?.descendants().find_map(|n| n.attribute("full-path").map(str::to_owned)).ok_or("No package file")?;
    let base = opf_path.rsplit_once('/').map_or("", |x| x.0);
    let opf_text = read(&opf_path)?;
    let opf = parse(&opf_text)?;
    let manifest: HashMap<&str, (String, &str)> = opf
        .descendants()
        .filter(|n| n.tag_name().name() == "item")
        .filter_map(|n| Some((n.attribute("id")?, (join(base, n.attribute("href")?), n.attribute("media-type").unwrap_or("")))))
        .collect();
    // Chapter names from the table of contents (EPUB 2 NCX or EPUB 3 nav).
    let mut names: HashMap<String, String> = HashMap::new();
    for (file, kind) in manifest.values() {
        if !(kind.contains("ncx") || file.contains("nav") || file.contains("toc")) {
            continue;
        }
        let Ok(text) = read(file) else { continue };
        let Ok(doc) = parse(&text) else { continue };
        let folder = file.rsplit_once('/').map_or("", |x| x.0);
        for n in doc.descendants() {
            let (href, label) = match n.tag_name().name() {
                "a" => (n.attribute("href"), Some(n)),
                "navPoint" => (
                    n.children().find(|c| c.tag_name().name() == "content").and_then(|c| c.attribute("src")),
                    n.children().find(|c| c.tag_name().name() == "navLabel"),
                ),
                _ => continue,
            };
            if let (Some(href), Some(label)) = (href, label) {
                let text: String = label.descendants().filter(|d| d.is_text()).filter_map(|d| d.text()).collect();
                names.entry(join(folder, href)).or_insert_with(|| text.trim().to_owned());
            }
        }
    }
    for item in opf.descendants().filter(|n| n.tag_name().name() == "itemref") {
        let Some((file, _)) = item.attribute("idref").and_then(|id| manifest.get(id)) else { continue };
        let text = read(file)?;
        let Ok(doc) = parse(&text) else { continue };
        let Some(body) = doc.descendants().find(|n| n.tag_name().name() == "body") else { continue };
        let heading = body.descendants().find(|n| matches!(n.tag_name().name(), "h1" | "h2")).map(|h| {
            h.descendants().filter_map(|d| d.is_text().then(|| d.text()).flatten()).collect::<String>().trim().to_owned()
        });
        let mut out = String::new();
        for n in body.descendants() {
            if matches!(n.tag_name().name(), "p" | "div" | "br" | "li" | "h1" | "h2" | "h3") {
                out.push(' ');
            }
            if n.is_text() {
                out.push_str(n.text().unwrap_or(""));
            }
        }
        book.push(names.get(file).cloned().or(heading), &out);
    }
    Ok(())
}
