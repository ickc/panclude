//! The conformance cases (../../tests/cases; SPEC.md, section 7), with pandoc
//! for a reader: pandoc reads the document, this crate does the includes,
//! and pandoc writes what it expects and what it got. Needs `pandoc` on PATH.

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use panclude::{Document, Host, Includer, Main};
use panir::{Inline, Pandoc};

/// What is not this crate's: a Lua filter's own, media (pandoc's media bag),
/// a document at a URL, and pandoc's exit status.
const LEFT_OUT: [&str; 7] = [
    "div-media-held",
    "div-media-nested",
    "div-notebook",
    "div-notebook-nested",
    "fail-if-warnings",
    "url-document",
    "div-format-main-assumed",
];

fn pandoc(dir: &Path, args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
    let mut child = Command::new("pandoc")
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("pandoc is not on PATH");
    let mut stdin = child.stdin.take().unwrap();
    let out = std::thread::scope(|s| {
        s.spawn(move || _ = stdin.write_all(input));
        child.wait_with_output().unwrap()
    });
    match out.status.success() {
        true => Ok(out.stdout),
        false => Err(String::from_utf8_lossy(&out.stderr).into_owned()),
    }
}

struct WithPandoc;

impl Host for WithPandoc {
    fn document(&mut self, text: &str, format: &str) -> Option<Document> {
        let args = ["--sandbox", "-f", format, "-t", "json"];
        // (its tabs are as they should be; a notebook's outputs are all
        // there, as in the native format)
        let args = [&args[..], &["--preserve-tabs", "--ipynb-output=all"]].concat();
        let json = pandoc(Path::new("."), &args, text.as_bytes()).ok()?;
        let doc = panir::from_reader(json.as_slice()).unwrap();
        let mut media = Media::default();
        if format.starts_with("ipynb") {
            panir::Visit::visit_blocks(&mut media, &doc.blocks);
        }
        Some(Document {
            blocks: doc.blocks,
            media: media.0,
        })
    }
}

/// The images that a notebook itself holds: pandoc names them by their hash.
#[derive(Default)]
struct Media(HashSet<String>);

impl panir::Visit for Media {
    fn visit_inline(&mut self, x: &Inline) {
        if let Inline::Image(image) = x
            && let Some((hash, _)) = image.target.url.split_once('.')
            && hash.len() == 40
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            self.0.insert(image.target.url.to_string());
        }
        panir::walk_inline_ref(self, x);
    }
}

fn lines(path: PathBuf) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(
        text.lines()
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect(),
    )
}

/// `None` if the case is not run, else what is wrong.
fn run(dir: &Path) -> Option<Result<(), String>> {
    let name = dir.file_name()?.to_str()?;
    let only = lines(dir.join("only")).unwrap_or_default().concat();
    if only == "lua" || LEFT_OUT.contains(&name) {
        return None;
    }
    let stdin = std::fs::read(dir.join("stdin")).ok();
    let given = lines(dir.join("args")).unwrap_or(match stdin {
        Some(_) => vec![],
        None => vec!["doc.md".into()],
    });
    let times = given
        .iter()
        .filter(|a| a.contains("{panclude}"))
        .count()
        .max(1);
    let args: Vec<&str> = (given.iter().map(String::as_str))
        .filter(|a| !a.contains("{panclude}"))
        .collect();
    let value = |option: &str| args.iter().position(|a| *a == option).map(|i| args[i + 1]);
    let format = value("-f").unwrap_or("markdown");
    let sandbox = args.contains(&"--sandbox");
    let untrusted = lines(dir.join("untrusted"));
    let input = match &stdin {
        Some(_) => None,
        None => args.iter().copied().find(|a| a.ends_with(".md")),
    };
    let main = match input {
        Some(file) => Main::file(dir, file),
        None => Main {
            name: "standard input".into(),
            dir: ".".into(),
            base: dir.into(),
            file: None,
        },
    };
    let roots: Vec<PathBuf> = match (&untrusted, lines(dir.join("roots"))) {
        (Some(json), _) => {
            // ({"panclude-roots": ["shared"]} or true)
            let json = json.concat();
            let list = json
                .split_once('[')
                .map_or("", |(_, l)| l.split(']').next().unwrap());
            let names = list.split(',').map(|n| n.trim().trim_matches('"'));
            names
                .filter(|n| !n.is_empty())
                .map(|n| dir.join(n))
                .collect()
        }
        (None, Some(roots)) => roots.iter().map(|r| dir.join(r)).collect(),
        (None, None) if sandbox => vec![],
        (None, None) => vec![dir.join(&main.dir)],
    };
    Some(compare(
        dir,
        &args,
        &stdin.unwrap_or_default(),
        times,
        |doc| {
            let mut includer = Includer::new(&roots, format).unwrap();
            includer.untrusted = untrusted.is_some();
            if let Some(stop) = args.iter().find_map(|a| a.strip_prefix("--tab-stop=")) {
                includer.tab_stop = stop.parse().unwrap();
            }
            if args.contains(&"--preserve-tabs") {
                includer.tab_stop = 0;
            }
            let warnings = includer.document(&mut WithPandoc, &main, doc).unwrap();
            warnings.iter().map(|w| w.to_string()).collect()
        },
    ))
}

fn compare(
    dir: &Path,
    args: &[&str],
    input: &[u8],
    times: usize,
    mut step: impl FnMut(&mut Pandoc) -> Vec<String>,
) -> Result<(), String> {
    let json = pandoc(dir, &[args, &["-t", "json"]].concat(), input)?;
    let mut doc = panir::from_reader(json.as_slice()).unwrap();
    let got: Vec<String> = (0..times).flat_map(|_| step(&mut doc)).collect();
    // (a case's other warnings are pandoc's)
    let mut want = lines(dir.join("warnings")).unwrap_or_default();
    want.retain(|w| w.starts_with("panclude:"));
    if got != want {
        return Err(format!(
            "warnings\n  {}\nnot\n  {}",
            got.join("\n  "),
            want.join("\n  ")
        ));
    }
    if !dir.join("expected.native").exists() {
        return Ok(());
    }
    let mut json = Vec::new();
    panir::to_writer(&mut json, &doc).unwrap();
    let native = ["-s", "-t", "native"];
    let got = pandoc(dir, &[&["-f", "json"], &native[..]].concat(), &json)?;
    let want = pandoc(
        dir,
        &[&["-f", "native", "expected.native"], &native[..]].concat(),
        b"",
    )?;
    match got == want {
        true => Ok(()),
        false => {
            let (got, want) = (
                String::from_utf8_lossy(&got),
                String::from_utf8_lossy(&want),
            );
            let first = got.lines().zip(want.lines()).position(|(a, b)| a != b);
            let at = first.unwrap_or(got.lines().count().min(want.lines().count()));
            let some = |t: &str| {
                t.lines()
                    .skip(at.saturating_sub(2))
                    .take(8)
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            Err(format!(
                "from line {at}\n{}\nnot\n{}",
                some(&got),
                some(&want)
            ))
        }
    }
}

#[test]
fn the_cases() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/cases");
    let root = std::path::absolute(root).unwrap();
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    dirs.sort();
    let (next, done, bad) = (
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        Mutex::new(Vec::new()),
    );
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                while let Some(dir) = dirs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let Some(result) = run(dir) else { continue };
                    done.fetch_add(1, Ordering::Relaxed);
                    if let Err(e) = result {
                        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
                        bad.lock().unwrap().push(format!("== {name}: {e}"));
                    }
                }
            });
        }
    });
    let bad = bad.into_inner().unwrap();
    let done = done.into_inner();
    println!("{done} cases run, {} wrong", bad.len());
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert!(done >= 65, "{done}");
}
