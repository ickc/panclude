//! What the conformance cases do not say: what is kept, and what is refused.

use std::fs;
use std::path::Path;

use panclude::{Document, Host, Includer, Main, includes};
use panir::{Attr, Block, CodeBlock, Div};

/// Reads a file of lines, `@name` a div that includes it, and counts.
#[derive(Default)]
struct Lines {
    reads: usize,
    documents: usize,
}

impl Host for Lines {
    fn read(&mut self, path: &Path) -> std::io::Result<Vec<u8>> {
        self.reads += 1;
        fs::read(path)
    }

    fn document(&mut self, text: &str, format: &str) -> Option<Document> {
        self.documents += 1;
        let block = |line: &str| match line.strip_prefix('@') {
            Some(name) => div(name),
            None => Block::Para(panir::inlines(line)),
        };
        (format == "markdown").then(|| Document {
            blocks: text.lines().map(block).collect(),
            ..Default::default()
        })
    }
}

fn div(include: &str) -> Block {
    Div {
        attr: Attr::new("", &[], &[("include", include)]),
        content: vec![],
    }
    .into()
}

fn code(include: &str) -> Block {
    CodeBlock {
        attr: Attr::new("", &[], &[("include", include)]),
        text: "".into(),
    }
    .into()
}

fn library(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    dir
}

#[test]
fn a_file_is_read_once_until_refreshed() {
    let dir = library(&[("a.md", "one\n@b.md"), ("b.md", "two")]);
    let mut includer = Includer::new(&[dir.path()], "markdown").unwrap();
    let main = Main::file(dir.path(), "note.md");
    let mut host = Lines::default();
    let pass = |includer: &mut Includer, host: &mut Lines| {
        let mut blocks = vec![div("a.md"), div("b.md"), code("b.md"), code("none")];
        let warnings = includer.blocks(host, &main, &mut blocks).unwrap();
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].reason, "not found");
        blocks
    };
    let first = pass(&mut includer, &mut host);
    // (the one that is not there is looked for once)
    assert_eq!((host.reads, host.documents), (3, 2));
    fs::write(dir.path().join("b.md"), "three").unwrap();
    assert_eq!(pass(&mut includer, &mut host), first);
    assert_eq!((host.reads, host.documents), (3, 2));
    assert_eq!(includer.files().count(), 3);

    includer.refresh();
    assert_ne!(pass(&mut includer, &mut host), first);
    assert_eq!((host.reads, host.documents), (6, 4));
}

#[test]
fn files_that_double_are_stopped() {
    let names: Vec<String> = (0..30).map(|n| format!("{n}.md")).collect();
    let texts: Vec<String> = (1..31).map(|n| format!("x\n@{n}.md\n@{n}.md")).collect();
    let files: Vec<(&str, &str)> = (names.iter().zip(&texts))
        .map(|(n, t)| (n.as_str(), t.as_str()))
        .collect();
    let dir = library(&files);
    let mut includer = Includer::new(&[dir.path()], "markdown").unwrap();
    includer.left = 10_000;
    let mut blocks = vec![div("0.md")];
    let main = Main::file(dir.path(), "note.md");
    let warnings = includer
        .blocks(&mut Lines::default(), &main, &mut blocks)
        .unwrap();
    assert!(warnings.iter().any(|w| w.reason == "too much is included"));
    // (each that is refused is said, and no more is read after it)
    assert!(warnings.len() < 10_000, "{}", warnings.len());
}

/// What is included again is bounded, whatever the host sets: the blocks
/// made, and the reasons for what is left.
fn again(files: &[(&str, &str)], blocks: Vec<Block>) -> (usize, Vec<String>) {
    let dir = library(files);
    let mut includer = Includer::new(&[dir.path()], "markdown").unwrap();
    let main = Main::file(dir.path(), "note.md");
    let mut doc = panir::Pandoc::default();
    let mut counts = vec![];
    for _ in 0..2 {
        doc.blocks = blocks.clone();
        let warnings = includer
            .document(&mut Lines::default(), &main, &mut doc)
            .unwrap();
        let mut reasons: Vec<_> = warnings.into_iter().map(|w| w.reason).collect();
        let included = panir::to_string(&doc).len();
        reasons.dedup();
        counts.push((included, reasons));
    }
    // (a document done again counts from nothing)
    assert_eq!(counts[0], counts[1]);
    counts.remove(0)
}

#[test]
fn a_file_included_again_and_again_is_stopped() {
    let refused = vec!["too much is included again".to_string()];
    // each includes the next twice: 2^30 of the last
    let names: Vec<String> = (0..30).map(|n| format!("{n}.md")).collect();
    let texts: Vec<String> = (1..31).map(|n| format!("@{n}.md\n@{n}.md")).collect();
    let mut files: Vec<(&str, &str)> = (names.iter().zip(&texts))
        .map(|(n, t)| (n.as_str(), t.as_str()))
        .collect();
    files.push(("30.md", "x"));
    let (size, reasons) = again(&files, vec![div("0.md")]);
    assert_eq!(reasons, refused);
    assert!(size < 10_000_000, "{size}");

    // one file many times, as a document and as text
    let text = "a b c d e f g h\n".repeat(2_000);
    let (size, reasons) = again(&[("a.md", &text)], vec![div("a.md"); 1_000]);
    assert_eq!(reasons, refused);
    assert!((15_000_000..25_000_000).contains(&size), "{size}");
    let (size, reasons) = again(&[("a.md", &text)], vec![code("a.md"); 2_000]);
    assert_eq!(reasons, refused);
    assert!((15_000_000..25_000_000).contains(&size), "{size}");

    // what documents do: fifty pieces of one large file
    let large = "a line of a program\n".repeat(200_000);
    let piece = |n: usize| {
        let (start, end) = (format!("{}", n * 100 + 1), format!("{}", n * 100 + 50));
        let attributes = [
            ("include", "a.py"),
            ("startLine", &start),
            ("endLine", &end),
        ];
        CodeBlock {
            attr: Attr::new("", &[], &attributes),
            text: "".into(),
        }
        .into()
    };
    let (_, reasons) = again(&[("a.py", &large)], (0..50).map(piece).collect());
    assert!(reasons.is_empty());
}

#[test]
fn a_host_bounds_the_trees() {
    // (a reader that makes much of little)
    struct Much;
    impl Host for Much {
        fn document(&mut self, _: &str, _: &str) -> Option<Document> {
            Some(Document {
                blocks: vec![Block::HorizontalRule; 10_000],
                ..Default::default()
            })
        }
    }
    let names: Vec<String> = (0..100).map(|n| format!("{n}.md")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "x")).collect();
    let dir = library(&files);
    let mut includer = Includer::new(&[dir.path()], "markdown").unwrap();
    includer.tree_left = 1_000_000;
    let mut blocks: Vec<Block> = names.iter().map(|n| div(n)).collect();
    let main = Main::file(dir.path(), "note.md");
    let warnings = includer.blocks(&mut Much, &main, &mut blocks).unwrap();
    assert!((90..100).contains(&warnings.len()), "{}", warnings.len());
    assert!(warnings.iter().all(|w| w.reason == "too much is included"));
}

#[test]
fn outside_the_library() {
    let dir = library(&[("lib/note.md", ""), ("secret", "s")]);
    let lib = dir.path().join("lib");
    let mut includer = Includer::new(&[&lib], "markdown").unwrap();
    let mut blocks = vec![
        code("../secret"),
        code(dir.path().join("secret").to_str().unwrap()),
    ];
    let mut host = Lines::default();
    let main = Main::file(&lib, "note.md");
    let warnings = includer.blocks(&mut host, &main, &mut blocks).unwrap();
    assert!(warnings.iter().all(|w| w.reason == "outside the roots"));
    assert_eq!((warnings.len(), host.reads), (2, 0));
}

#[test]
fn whether_there_is_anything_to_do() {
    let holder = |b| {
        Div {
            attr: Attr::default(),
            content: vec![b],
        }
        .into()
    };
    assert!(includes(&[holder(code("a"))]));
    assert!(!includes(&[holder(Block::Para(panir::inlines("a")))]));
}
