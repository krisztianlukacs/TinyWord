//! Minimal .docx text model.
//!
//! Reads `word/document.xml`, exposes the text of each paragraph, and lets the
//! caller change it. On save, only the `<w:t>` elements whose text actually
//! changed are rewritten; every other byte of the XML and every other file in
//! the ZIP package is copied unchanged, so formatting, images, tables, etc.
//! survive untouched.

use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::ops::Range;
use std::path::Path;

const DOCUMENT_XML: &str = "word/document.xml";

/// One `<w:t>` element in the XML.
struct TextRun {
    /// Byte range of the whole element (start tag .. end of end tag).
    elem: Range<usize>,
    text: String,
    dirty: bool,
}

/// A piece of a paragraph: either editable text or a fixed character
/// (tab / line break) that the user can see but not delete.
enum Seg {
    Text(usize),
    Fixed(char),
}

#[derive(Default)]
struct Paragraph {
    segs: Vec<Seg>,
}

pub struct Doc {
    xml: String,
    runs: Vec<TextRun>,
    paragraphs: Vec<Paragraph>,
}

impl Doc {
    pub fn open(path: &Path) -> Result<Doc, String> {
        let file = File::open(path).map_err(|e| format!("Cannot open file: {e}"))?;
        let mut zip = zip::ZipArchive::new(BufReader::new(file))
            .map_err(|_| "This is not a valid .docx file.".to_string())?;
        let mut entry = zip
            .by_name(DOCUMENT_XML)
            .map_err(|_| "The file has no word/document.xml.".to_string())?;
        let mut xml = String::new();
        entry
            .read_to_string(&mut xml)
            .map_err(|e| format!("Read error: {e}"))?;
        Ok(Doc::parse(xml))
    }

    fn parse(xml: String) -> Doc {
        let mut runs = Vec::new();
        let mut paragraphs: Vec<Paragraph> = Vec::new();
        let mut stack: Vec<usize> = Vec::new();
        let mut fallback_depth = 0usize;
        let mut run_depth = 0usize;
        let mut pos = 0;

        while let Some(tag) = next_tag(&xml, pos) {
            pos = tag.end;
            // mc:Fallback duplicates the content of mc:Choice (e.g. text boxes).
            if tag.name == "mc:Fallback" {
                match tag.kind {
                    Kind::Open => fallback_depth += 1,
                    Kind::Close => fallback_depth = fallback_depth.saturating_sub(1),
                    Kind::Empty => {}
                }
                continue;
            }
            if fallback_depth > 0 {
                continue;
            }
            match (tag.name, tag.kind) {
                ("w:p", Kind::Open) => {
                    stack.push(paragraphs.len());
                    paragraphs.push(Paragraph::default());
                }
                ("w:p", Kind::Empty) => paragraphs.push(Paragraph::default()),
                ("w:p", Kind::Close) => {
                    stack.pop();
                }
                ("w:r", Kind::Open) => run_depth += 1,
                ("w:r", Kind::Close) => run_depth = run_depth.saturating_sub(1),
                ("w:t", Kind::Open) => {
                    let Some(close) = xml[tag.end..].find("</w:t").map(|i| i + tag.end) else {
                        break;
                    };
                    let Some(gt) = xml[close..].find('>').map(|i| i + close + 1) else {
                        break;
                    };
                    let text = unescape(&xml[tag.end..close]);
                    pos = gt;
                    if let Some(&p) = stack.last() {
                        paragraphs[p].segs.push(Seg::Text(runs.len()));
                        runs.push(TextRun { elem: tag.start..gt, text, dirty: false });
                    }
                }
                ("w:t", Kind::Empty) => {
                    if let Some(&p) = stack.last() {
                        paragraphs[p].segs.push(Seg::Text(runs.len()));
                        runs.push(TextRun { elem: tag.start..tag.end, text: String::new(), dirty: false });
                    }
                }
                ("w:tab", Kind::Empty) if run_depth > 0 => {
                    if let Some(&p) = stack.last() {
                        paragraphs[p].segs.push(Seg::Fixed('\t'));
                    }
                }
                ("w:br" | "w:cr", Kind::Empty) if run_depth > 0 => {
                    if let Some(&p) = stack.last() {
                        paragraphs[p].segs.push(Seg::Fixed('\n'));
                    }
                }
                _ => {}
            }
        }

        Doc { xml, runs, paragraphs }
    }

    pub fn paragraph_count(&self) -> usize {
        self.paragraphs.len()
    }

    pub fn paragraph_text(&self, i: usize) -> String {
        let mut s = String::new();
        for seg in &self.paragraphs[i].segs {
            match seg {
                Seg::Text(r) => s.push_str(&self.runs[*r].text),
                Seg::Fixed(c) => s.push(*c),
            }
        }
        s
    }

    /// Apply the user's edit of paragraph `i`, mapping it back onto the
    /// underlying `<w:t>` elements.
    pub fn apply_edit(&mut self, i: usize, new: &str) -> Result<(), &'static str> {
        let old: Vec<char> = self.paragraph_text(i).chars().collect();
        let new: Vec<char> = new.chars().collect();

        let max = old.len().min(new.len());
        let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let suffix = old
            .iter()
            .rev()
            .zip(new.iter().rev())
            .take(max - prefix)
            .take_while(|(a, b)| a == b)
            .count();
        let del = prefix..old.len() - suffix;
        let ins: String = new[prefix..new.len() - suffix].iter().collect();

        if del.is_empty() && ins.is_empty() {
            return Ok(());
        }
        if ins.contains('\n') || ins.contains('\t') {
            return Err("New paragraphs, line breaks and tabs cannot be inserted.");
        }

        // Character position of each segment in the paragraph.
        let segs = &self.paragraphs[i].segs;
        let mut spans = Vec::with_capacity(segs.len());
        let mut at = 0;
        for seg in segs {
            let len = match seg {
                Seg::Text(r) => self.runs[*r].text.chars().count(),
                Seg::Fixed(_) => 1,
            };
            spans.push(at..at + len);
            at += len;
        }

        // Deleted characters must all belong to editable text.
        for (seg, span) in segs.iter().zip(&spans) {
            if matches!(seg, Seg::Fixed(_)) && span.start < del.end && del.start < span.end {
                return Err("Tabs and line breaks cannot be deleted.");
            }
        }

        // Which text run receives the inserted characters.
        let target = if !del.is_empty() {
            segs.iter().zip(&spans).position(|(_, s)| s.contains(&del.start))
        } else {
            let p = del.start;
            let text_at = |pred: &dyn Fn(&Range<usize>) -> bool| {
                segs.iter()
                    .zip(&spans)
                    .position(|(seg, s)| matches!(seg, Seg::Text(_)) && pred(s))
            };
            text_at(&|s| s.start < p && p < s.end)
                .or_else(|| text_at(&|s| s.end == p && !s.is_empty()))
                .or_else(|| text_at(&|s| s.start == p && !s.is_empty()))
                .or_else(|| text_at(&|s| s.start == p))
        };
        let Some(target) = target else {
            return Err("Text cannot be typed here (empty paragraph).");
        };

        // Delete from every overlapping run, then insert into the target run.
        let segs: Vec<(usize, Range<usize>)> = segs
            .iter()
            .zip(spans)
            .filter_map(|(seg, s)| match seg {
                Seg::Text(r) => Some((*r, s)),
                Seg::Fixed(_) => None,
            })
            .collect();
        let target_run = match self.paragraphs[i].segs[target] {
            Seg::Text(r) => r,
            Seg::Fixed(_) => unreachable!(),
        };
        for (r, span) in segs {
            let lo = del.start.max(span.start);
            let hi = del.end.min(span.end);
            let is_target = r == target_run;
            if lo >= hi && !is_target {
                continue;
            }
            let mut chars: Vec<char> = self.runs[r].text.chars().collect();
            if lo < hi {
                chars.drain(lo - span.start..hi - span.start);
            }
            if is_target && !ins.is_empty() {
                let at = del.start - span.start;
                chars.splice(at..at, ins.chars());
            }
            self.runs[r].text = chars.into_iter().collect();
            self.runs[r].dirty = true;
        }
        Ok(())
    }

    fn render_xml(&self) -> String {
        let mut out = String::with_capacity(self.xml.len() + 256);
        let mut last = 0;
        for run in self.runs.iter().filter(|r| r.dirty) {
            out.push_str(&self.xml[last..run.elem.start]);
            out.push_str("<w:t xml:space=\"preserve\">");
            out.push_str(&escape(&run.text));
            out.push_str("</w:t>");
            last = run.elem.end;
        }
        out.push_str(&self.xml[last..]);
        out
    }

    /// Write the package to `dst`, copying every entry of `src` verbatim except
    /// `word/document.xml`. Returns the freshly parsed saved document.
    pub fn save(&self, src: &Path, dst: &Path) -> Result<Doc, String> {
        let xml = self.render_xml();
        let err = |e: &dyn std::fmt::Display| format!("Save error: {e}");

        let file = File::open(src).map_err(|e| err(&e))?;
        let mut zip = zip::ZipArchive::new(BufReader::new(file)).map_err(|e| err(&e))?;

        let dir = dst.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let tmp = dir.join(format!(
            ".{}.tinyword-tmp",
            dst.file_name().and_then(|n| n.to_str()).unwrap_or("doc")
        ));
        let result = (|| -> Result<(), String> {
            let out = File::create(&tmp).map_err(|e| err(&e))?;
            let mut w = zip::ZipWriter::new(out);
            for i in 0..zip.len() {
                let entry = zip.by_index_raw(i).map_err(|e| err(&e))?;
                if entry.name() == DOCUMENT_XML {
                    let opts = zip::write::SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Deflated);
                    drop(entry);
                    w.start_file(DOCUMENT_XML, opts).map_err(|e| err(&e))?;
                    w.write_all(xml.as_bytes()).map_err(|e| err(&e))?;
                } else {
                    w.raw_copy_file(entry).map_err(|e| err(&e))?;
                }
            }
            w.finish().map_err(|e| err(&e))?.sync_all().map_err(|e| err(&e))?;
            std::fs::rename(&tmp, dst).map_err(|e| err(&e))
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        result?;
        Ok(Doc::parse(xml))
    }
}

// ---------------------------------------------------------------------------
// Tiny XML tag scanner (enough for WordprocessingML).

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Open,
    Close,
    Empty,
}

struct Tag<'a> {
    start: usize,
    end: usize,
    name: &'a str,
    kind: Kind,
}

fn next_tag(xml: &str, mut pos: usize) -> Option<Tag<'_>> {
    let b = xml.as_bytes();
    loop {
        let start = pos + xml[pos..].find('<')?;
        let rest = &xml[start..];
        let skip_to = |pat: &str| xml[start..].find(pat).map(|i| start + i + pat.len());
        if rest.starts_with("<!--") {
            pos = skip_to("-->")?;
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            pos = skip_to("]]>")?;
            continue;
        }
        if rest.starts_with("<?") {
            pos = skip_to("?>")?;
            continue;
        }
        if rest.starts_with("<!") {
            pos = skip_to(">")?;
            continue;
        }

        let close = b.get(start + 1) == Some(&b'/');
        let name_start = start + if close { 2 } else { 1 };
        let mut i = name_start;
        while i < b.len() && !matches!(b[i], b' ' | b'\t' | b'\r' | b'\n' | b'/' | b'>') {
            i += 1;
        }
        let name = &xml[name_start..i];
        // Find the closing '>' while respecting quoted attribute values.
        let mut quote = 0u8;
        while i < b.len() {
            let c = b[i];
            if quote != 0 {
                if c == quote {
                    quote = 0;
                }
            } else if c == b'"' || c == b'\'' {
                quote = c;
            } else if c == b'>' {
                break;
            }
            i += 1;
        }
        if i >= b.len() {
            return None;
        }
        let kind = if close {
            Kind::Close
        } else if b[i - 1] == b'/' {
            Kind::Empty
        } else {
            Kind::Open
        };
        return Some(Tag { start, end: i + 1, name, kind });
    }
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let Some(semi) = rest.find(';') else { break };
        let ent = &rest[1..semi];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
            }
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(body: &str) -> Doc {
        Doc::parse(format!(
            "<?xml version=\"1.0\"?><w:document><w:body>{body}</w:body></w:document>"
        ))
    }

    #[test]
    fn reads_paragraphs() {
        let d = doc("<w:p><w:r><w:t>Hel</w:t></w:r><w:r><w:t xml:space=\"preserve\">ló &amp; </w:t><w:tab/><w:t>x</w:t></w:r></w:p><w:p/>");
        assert_eq!(d.paragraph_count(), 2);
        assert_eq!(d.paragraph_text(0), "Helló & \tx");
        assert_eq!(d.paragraph_text(1), "");
    }

    #[test]
    fn edit_across_runs_preserves_rest() {
        let mut d = doc("<w:p><w:pPr><w:tabs><w:tab w:val=\"left\"/></w:tabs></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>Helyes</w:t></w:r><w:r><w:t>íárs jó</w:t></w:r></w:p>");
        assert_eq!(d.paragraph_text(0), "Helyesíárs jó");
        d.apply_edit(0, "Helyesírás jó").unwrap();
        assert_eq!(d.paragraph_text(0), "Helyesírás jó");
        let xml = d.render_xml();
        assert!(xml.contains("<w:rPr><w:b/></w:rPr><w:t>Helyes</w:t>"));
        assert!(xml.contains("<w:t xml:space=\"preserve\">írás jó</w:t>"));
        // Re-parse round-trips.
        assert_eq!(Doc::parse(xml).paragraph_text(0), "Helyesírás jó");
    }

    #[test]
    fn delete_spanning_runs_and_escape() {
        let mut d = doc("<w:p><w:r><w:t>ab</w:t></w:r><w:r><w:t>cd</w:t></w:r></w:p>");
        d.apply_edit(0, "a<d").unwrap();
        let xml = d.render_xml();
        assert_eq!(Doc::parse(xml).paragraph_text(0), "a<d");
    }

    #[test]
    fn rejects_newline_and_fixed_deletion() {
        let mut d = doc("<w:p><w:r><w:t>a</w:t><w:tab/><w:t>b</w:t></w:r></w:p><w:p/>");
        assert!(d.apply_edit(0, "a\n\tb").is_err());
        assert!(d.apply_edit(0, "ab").is_err());
        assert!(d.apply_edit(1, "x").is_err());
        d.apply_edit(0, "ax\tb").unwrap();
        assert_eq!(d.paragraph_text(0), "ax\tb");
    }

    #[test]
    fn skips_fallback_duplicates() {
        let d = doc("<w:p><w:r><mc:AlternateContent><mc:Choice><w:txbxContent><w:p><w:r><w:t>box</w:t></w:r></w:p></w:txbxContent></mc:Choice><mc:Fallback><w:p><w:r><w:t>box</w:t></w:r></w:p></mc:Fallback></mc:AlternateContent></w:r></w:p>");
        assert_eq!(d.paragraph_count(), 2);
        assert_eq!(d.paragraph_text(1), "box");
    }
}

#[cfg(test)]
mod file_tests {
    use super::*;
    /// Round-trips a real file: fixes the typo "helyesíárs" and saves.
    /// Run with: DOCX_IN=in.docx DOCX_OUT=out.docx cargo test roundtrip -- --ignored
    #[test]
    #[ignore]
    fn roundtrip_real_file() {
        let src = std::path::PathBuf::from(std::env::var("DOCX_IN").unwrap());
        let dst = std::path::PathBuf::from(std::env::var("DOCX_OUT").unwrap());
        let mut d = Doc::open(&src).unwrap();
        let i = (0..d.paragraph_count()).find(|&i| d.paragraph_text(i).contains("helyesíárs")).unwrap();
        let fixed = d.paragraph_text(i).replace("helyesíárs", "helyesírás");
        d.apply_edit(i, &fixed).unwrap();
        d.save(&src, &dst).unwrap();
        let d2 = Doc::open(&dst).unwrap();
        for i in 0..d2.paragraph_count() { println!("{i}: {:?}", d2.paragraph_text(i)); }
        assert_eq!(d2.paragraph_text(i), fixed);
    }
}
