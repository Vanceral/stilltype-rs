//! PDF text from letter positions, so letter-spaced headings become words again.
use std::{path::Path, process::Command};

#[derive(Clone)]
struct Word { text: String, x0: f32, x1: f32, y: f32, h: f32 }

fn line_text(mut words: Vec<Word>) -> String {
    // Fragments that almost touch are one word (kerning splits such as "W inning").
    let mut merged: Vec<Word> = vec![];
    for w in words.drain(..) {
        match merged.last_mut() {
            Some(p) if w.x0 - p.x1 < w.h * 0.12 => { p.text.push_str(&w.text); p.x1 = w.x1; }
            _ => merged.push(w),
        }
    }
    // Runs of single letters: only a clearly wider gap separates two words.
    let single = |w: &Word| w.text.chars().count() == 1;
    let mut out: Vec<String> = vec![];
    let mut i = 0;
    while i < merged.len() {
        let mut j = i;
        while j < merged.len() && single(&merged[j]) { j += 1; }
        if j - i < 3 {
            out.push(merged[i].text.clone());
            i += 1;
            continue;
        }
        let gaps: Vec<f32> = merged[i..j].windows(2).map(|p| p[1].x0 - p[0].x1).collect();
        let mut sorted = gaps.clone();
        sorted.sort_by(f32::total_cmp);
        // The lower quartile is the letter spacing even when a heading has many short words.
        let limit = sorted[sorted.len() / 4] * 1.4 + merged[i].h * 0.05;
        let mut word = merged[i].text.clone();
        for (k, gap) in gaps.iter().enumerate() {
            if *gap > limit { out.push(std::mem::take(&mut word)); }
            word.push_str(&merged[i + k + 1].text);
        }
        out.push(word);
        i = j;
    }
    out.join(" ")
}

pub fn pages(path: &Path) -> Result<Vec<String>, String> {
    let output = Command::new("pdftotext").args(["-bbox", "-enc", "UTF-8"]).arg(path).arg("-").output()
        .map_err(|_| "pdftotext is missing: sudo dnf install poppler-utils".to_owned())?;
    let xml = String::from_utf8_lossy(&output.stdout).replace(|c: char| c.is_control() && c != '\n', "");
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = roxmltree::Document::parse_with_options(&xml, options).map_err(|e| format!("Could not read this PDF: {e}"))?;
    Ok(doc.descendants().filter(|n| n.tag_name().name() == "page").map(|page| {
        let mut lines: Vec<String> = vec![];
        let mut line: Vec<Word> = vec![];
        for n in page.children().filter(|n| n.tag_name().name() == "word") {
            let get = |a| n.attribute(a).and_then(|v: &str| v.parse::<f32>().ok()).unwrap_or(0.0);
            let w = Word { text: n.text().unwrap_or("").to_owned(), x0: get("xMin"), x1: get("xMax"), y: get("yMin"), h: get("yMax") - get("yMin") };
            if line.last().is_some_and(|p| (w.y - p.y).abs() > p.h * 0.5 || w.x0 < p.x0) {
                lines.push(line_text(std::mem::take(&mut line)));
            }
            line.push(w);
        }
        if !line.is_empty() { lines.push(line_text(line)); }
        // Rejoin words hyphenated across lines.
        let mut text = String::new();
        for l in lines {
            if text.ends_with("-\n") && l.starts_with(char::is_lowercase) { text.truncate(text.len() - 2); }
            text.push_str(&l);
            text.push('\n');
        }
        text
    }).collect())
}
