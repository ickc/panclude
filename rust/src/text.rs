//! A file's bytes as text (SPEC.md, sections 1 and 3).

use std::ops::Range;

use encoding_rs::{Encoding, UTF_16BE, UTF_16LE};

/// The text, a byte order mark dropped and line endings as `\n`, or the
/// reason there is none.
pub fn text_of(bytes: &[u8], encoding: Option<&str>) -> Result<String, String> {
    let text = match encoding {
        None => std::str::from_utf8(bytes)
            .map(String::from)
            .map_err(|_| "not UTF-8".to_string())?,
        Some(name) => {
            decode(bytes, name).ok_or_else(|| format!("cannot be decoded as \"{name}\""))?
        }
    };
    let text = match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.into(),
        None => text,
    };
    Ok(match text.contains('\r') {
        true => text.replace("\r\n", "\n").replace('\r', "\n"),
        false => text,
    })
}

/// The reason when an `encoding` cannot be the name of one.
pub fn encoding_fault(name: &str) -> Option<String> {
    let named = name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && (name.chars()).all(|c| c.is_ascii_alphanumeric() || "._:-".contains(c));
    (!named).then(|| format!("encoding=\"{name}\" is not the name of an encoding"))
}

/// Here the system that knows the names is `encoding_rs`: the web's
/// encodings, and Windows's numbers for four of them.
fn decode(bytes: &[u8], name: &str) -> Option<String> {
    let encoding = match name.to_ascii_lowercase().as_str() {
        // (its byte order as a mark says; the web's is little-endian)
        "utf-16" if bytes.starts_with(&[0xfe, 0xff]) => UTF_16BE,
        "utf-16" => UTF_16LE,
        "cp932" => encoding_rs::SHIFT_JIS,
        "cp936" => encoding_rs::GBK,
        "cp949" => encoding_rs::EUC_KR,
        "cp950" => encoding_rs::BIG5,
        _ => Encoding::for_label(name.as_bytes())?,
    };
    let text = encoding.decode_without_bom_handling_and_without_replacement(bytes)?;
    Some(text.into_owned())
}

/// A file's text, and where its lines are, found once: many elements may each
/// take a few lines of one large file.
pub struct Text {
    pub text: String,
    lines: std::sync::OnceLock<Vec<Range<usize>>>,
}

impl Text {
    pub fn new(text: String) -> Text {
        Text {
            text,
            lines: Default::default(),
        }
    }

    pub fn lines(&self) -> &[Range<usize>] {
        self.lines.get_or_init(|| {
            let mut end = 0;
            let of = |line: &str| {
                let start = end;
                end += line.len() + 1;
                start..start + line.len()
            };
            lines(&self.text).into_iter().map(of).collect()
        })
    }
}

/// The lines of a text whose final newline, if any, ends the last line.
fn lines(text: &str) -> Vec<&str> {
    match text {
        "" => vec![],
        text => text
            .strip_suffix('\n')
            .unwrap_or(text)
            .split('\n')
            .collect(),
    }
}

/// Tabs made spaces to the tab stop, as pandoc makes the main document's.
pub fn expand_tabs(text: &str, stop: usize) -> String {
    let mut out = String::with_capacity(text.len());
    let mut column = 0;
    for c in text.chars() {
        match c {
            '\t' => {
                let spaces = stop - column % stop;
                out.extend(std::iter::repeat_n(' ', spaces));
                column += spaces;
            }
            c => {
                out.push(c);
                column = if c == '\n' { 0 } else { column + 1 };
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts() {
        assert_eq!(text_of(b"\xef\xbb\xbfa\r\nb\rc", None).unwrap(), "a\nb\nc");
        assert_eq!(text_of(b"\xb2\xe8", Some("gbk")).unwrap(), "茶");
        assert_eq!(text_of(b"\xfe\xff\x83\x36", Some("UTF-16")).unwrap(), "茶");
        assert_eq!(text_of(b"\x80", Some("cp1252")).unwrap(), "€");
        assert_eq!(text_of(b"\xff", None).unwrap_err(), "not UTF-8");
        let bad = text_of(b"\x81 ", Some("GBK")).unwrap_err();
        assert_eq!(bad, "cannot be decoded as \"GBK\"");
        assert!(text_of(b"a", Some("none")).is_err());
    }

    #[test]
    fn names() {
        assert!(encoding_fault("ISO_8859-1:1987").is_none());
        for name in ["", "-l", "GBK//IGNORE", "a b"] {
            assert!(encoding_fault(name).is_some(), "{name}");
        }
    }

    #[test]
    fn tabs_and_lines() {
        assert_eq!(expand_tabs("a\tb\n\té\tc", 4), "a   b\n    é   c");
        assert_eq!(lines("a\n\n"), ["a", ""]);
        assert_eq!(lines("\n"), [""]);
        assert!(lines("").is_empty());
    }
}
