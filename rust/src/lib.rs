//! panclude as a library: the `include` attribute done on a document already
//! read, for a host that has no pandoc (an editor's live preview).
//!
//! `SPEC.md` of the repository says what it does, and its cases are this
//! crate's tests. What a host without pandoc cannot do it says through
//! [`Host`]: which formats it reads, and how it reads a file.
//!
//! An [`Includer`] is kept from one version of a document to the next. What
//! it has read stays as it was read until [`Includer::refresh`], so that
//! doing the document again, at each key, reads no file again.

mod paths;
mod text;

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use panir::{Attr, Block, CodeBlock, Div, Image, Inline, Pandoc, RawBlock, VisitMut};

use text::Text;

/// Nested includes deeper than this fail.
const MAX_DEPTH: usize = 32;
/// The attributes that a div's include reads, and consumes.
const DIV_ATTRIBUTES: [&str; 4] = ["include", "format", "shift-heading-level-by", "encoding"];
const CODE_ATTRIBUTES: [&str; 7] = [
    "include",
    "startLine",
    "endLine",
    "start-line",
    "end-line",
    "dedent",
    "encoding",
];

/// What the library asks of the program it is in.
pub trait Host {
    /// A file's bytes. Its path is absolute, its links resolved, and inside
    /// the roots.
    fn read(&mut self, path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    /// A text read as a document of a format, named as pandoc names it, as a
    /// part of a document: `None` if the host does not read the format, or
    /// the text is not in it. It must read no other file.
    fn document(&mut self, text: &str, format: &str) -> Option<Document>;
}

/// What a file holds, read as a document.
#[derive(Clone, Debug, Default)]
pub struct Document {
    pub blocks: Vec<Block>,
    /// The names of images that the file itself holds (a notebook's outputs):
    /// no paths, so they stay as they are.
    pub media: HashSet<String>,
}

/// How many bytes files included before may add in all, and what each such
/// include counts for at least (SPEC.md, "A file included again"): files
/// that include others twice double at each level.
const MAX_AGAIN: usize = 20_000_000;
const LEAST_AGAIN: usize = 2_000;

/// The document whose includes are done.
#[derive(Clone, Debug)]
pub struct Main {
    /// Its file, as messages name it.
    pub name: String,
    /// The directory its relative paths start at, as they name it: `""` or
    /// `.` for the base.
    pub dir: PathBuf,
    /// What `dir` and `file` start at, if relative: the process's working
    /// directory, or an editor's library.
    pub base: PathBuf,
    /// Its file, if it has one, for a file that includes it.
    pub file: Option<PathBuf>,
}

impl Main {
    /// The document in this file, relative to `base` or absolute.
    pub fn file(base: impl Into<PathBuf>, path: impl Into<PathBuf>) -> Main {
        let path = path.into();
        Main {
            name: path.to_string_lossy().into_owned(),
            dir: path.parent().map(Path::to_path_buf).unwrap_or_default(),
            base: base.into(),
            file: Some(path),
        }
    }
}

/// Why an element was left as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    /// Its `include`.
    pub include: String,
    /// The file that holds it.
    pub file: String,
    pub reason: String,
}

impl std::fmt::Display for Warning {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let Warning {
            include,
            file,
            reason,
        } = self;
        write!(
            f,
            "panclude: cannot include \"{include}\" in {file}: {reason}"
        )
    }
}

/// Does the includes of a document, and keeps what it read of the files.
pub struct Includer {
    roots: Vec<PathBuf>,
    /// The main document's format, for a file whose name says no other.
    pub format: String,
    /// The tab stop of a file read as a document; 0 keeps its tabs.
    pub tab_stop: usize,
    /// Whether the document is not trusted: it then names no `encoding`.
    pub untrusted: bool,
    /// How many bytes of text may still be included, for a host with a limit
    /// of its own to set at each [`Includer::begin`].
    pub left: usize,
    /// The same of the trees made of them, as pandoc's JSON: a reader can
    /// make much of little (a table's short rows).
    pub tree_left: usize,
    files: HashMap<PathBuf, Entry>,
    counted: Counted,
}

/// What was included since [`Includer::begin`].
#[derive(Default)]
struct Counted {
    again: usize,
    files: HashSet<PathBuf>,
}

type Encoding = Option<String>;
type Kept<T> = Result<Arc<T>, String>;

/// A document, and how many bytes its tree is ([`json_size`]).
type Parsed = (Arc<Document>, usize);

/// A file read: its bytes, its texts by encoding, and its documents by
/// encoding and format (`None`: the host cannot read it so); or why not.
struct Entry {
    bytes: Kept<Vec<u8>>,
    texts: HashMap<Encoding, Kept<Text>>,
    documents: HashMap<(Encoding, String), Option<Parsed>>,
}

/// Where the elements of one file are.
struct Context {
    name: String,
    dir: PathBuf,
    /// Its directory, absolute, its links resolved.
    real_dir: PathBuf,
    depth: usize,
    /// The files that include it.
    chain: Vec<PathBuf>,
    /// What goes in front of its relative paths.
    prefix: String,
    document: Option<Arc<Document>>,
}

/// A file that an element names.
struct Located {
    /// As it is opened, for messages.
    name: PathBuf,
    real: PathBuf,
    real_dir: PathBuf,
}

impl Includer {
    /// One that reads only inside these directories. One that is not a
    /// directory is an error.
    pub fn new<P: AsRef<Path>>(roots: &[P], format: &str) -> io::Result<Includer> {
        let root = |root: &P| {
            let root = paths::resolve(&std::path::absolute(root)?)?;
            match root.is_dir() {
                true => Ok(root),
                false => Err(io::Error::other(format!(
                    "the root {} is not a directory",
                    root.display()
                ))),
            }
        };
        Ok(Includer {
            roots: roots.iter().map(root).collect::<io::Result<_>>()?,
            format: format.into(),
            tab_stop: 4,
            untrusted: false,
            left: usize::MAX,
            tree_left: usize::MAX,
            files: HashMap::new(),
            counted: Counted::default(),
        })
    }

    /// Forgets what was read: the next pass reads the files again.
    pub fn refresh(&mut self) {
        self.files.clear();
    }

    /// Starts a document: what was included so far counts no more. What was
    /// read is kept.
    pub fn begin(&mut self) {
        self.counted = Counted::default();
    }

    /// The files read since the last [`Includer::refresh`], or looked for,
    /// those that others include too: absolute, their links resolved.
    pub fn files(&self) -> impl Iterator<Item = &Path> {
        self.files.keys().map(PathBuf::as_path)
    }

    /// Does the includes of a whole document, its metadata's first.
    pub fn document(
        &mut self,
        host: &mut dyn Host,
        main: &Main,
        doc: &mut Pandoc,
    ) -> io::Result<Vec<Warning>> {
        self.begin();
        self.pass(host, main, |walk| walk.visit_pandoc(doc))
    }

    /// Does the includes of some of a document's blocks: [`Includer::begin`]
    /// comes before the first of them.
    pub fn blocks(
        &mut self,
        host: &mut dyn Host,
        main: &Main,
        blocks: &mut Vec<Block>,
    ) -> io::Result<Vec<Warning>> {
        self.pass(host, main, |walk| walk.visit_blocks(blocks))
    }

    fn pass(
        &mut self,
        host: &mut dyn Host,
        main: &Main,
        f: impl FnOnce(&mut Walk),
    ) -> io::Result<Vec<Warning>> {
        // (an empty path is no path to `absolute`)
        let base = std::path::absolute(Path::new(".").join(&main.base))?;
        let here = |path: &Path| paths::resolve(&base.join(path));
        let context = Context {
            name: main.name.clone(),
            dir: main.dir.clone(),
            real_dir: here(&main.dir)?,
            depth: 0,
            chain: main
                .file
                .iter()
                .map(|f| here(f))
                .collect::<io::Result<_>>()?,
            prefix: String::new(),
            document: None,
        };
        let mut pass = Pass {
            includer: self,
            host,
            warnings: Vec::new(),
        };
        f(&mut Walk {
            pass: &mut pass,
            context: &context,
        });
        Ok(pass.warnings)
    }
}

/// Whether a block includes a file, or one in it may: what to ask before
/// making an [`Includer`].
pub fn includes(blocks: &[Block]) -> bool {
    struct Any(bool);
    impl panir::Visit for Any {
        fn visit_block(&mut self, x: &Block) {
            self.0 |= match x {
                Block::CodeBlock(code) => code.attr.get("include").is_some(),
                Block::Div(div) => div.attr.get("include").is_some(),
                x => lone_image(x).is_some(),
            };
            if !self.0 {
                panir::walk_block_ref(self, x);
            }
        }
    }
    let mut any = Any(false);
    panir::Visit::visit_blocks(&mut any, blocks);
    any.0
}

/// An image with `include`, alone in its paragraph.
fn lone_image(block: &Block) -> Option<&Image> {
    let (Block::Para(xs) | Block::Plain(xs)) = block else {
        return None;
    };
    match xs.as_slice() {
        [Inline::Image(image)] if image.attr.get("include").is_some() => Some(image),
        _ => None,
    }
}

/// What one pass over a document has.
struct Pass<'a> {
    includer: &'a mut Includer,
    host: &'a mut dyn Host,
    warnings: Vec<Warning>,
}

/// The walk of one file's elements, top down, so that what is included,
/// done already, is not walked again.
struct Walk<'a, 'b> {
    pass: &'a mut Pass<'b>,
    context: &'a Context,
}

impl VisitMut for Walk<'_, '_> {
    fn visit_block(&mut self, block: &mut Block) {
        match block {
            Block::CodeBlock(code) if code.attr.get("include").is_some() => match self.code(code) {
                Ok(Some(raw)) => *block = raw,
                Ok(None) => {}
                Err(reason) => self.failed(&mut code.attr, reason),
            },
            Block::Div(div) if div.attr.get("include").is_some() => {
                let included = self.included(&div.attr);
                // the div's own blocks are this file's, and come after what
                // its include warns of
                panir::walk_blocks(self, &mut div.content);
                match included {
                    Ok(blocks) => {
                        div.content.extend(blocks);
                        remove(&mut div.attr, &DIV_ATTRIBUTES);
                    }
                    Err(()) => self.rebase_include(&mut div.attr),
                }
            }
            block if lone_image(block).is_some() => {
                let attr = lone_image(block).map(|image| image.attr.clone());
                let included = self.included(&attr.unwrap_or_default());
                if let Block::Para(xs) | Block::Plain(xs) = block
                    && let Some(Inline::Image(image)) = xs.first_mut()
                {
                    match included {
                        Ok(_) => remove(&mut image.attr, &DIV_ATTRIBUTES),
                        Err(()) => self.rebase_include(&mut image.attr),
                    }
                }
                panir::walk_block(self, block);
                if let Ok(blocks) = included {
                    let holder = std::mem::replace(block, Block::HorizontalRule);
                    let content = std::iter::once(holder).chain(blocks).collect();
                    *block = Div {
                        attr: Attr::default(),
                        content,
                    }
                    .into();
                }
            }
            block => panir::walk_block(self, block),
        }
    }

    /// An image's and a link's relative path names the same file from the
    /// main document's directory.
    fn visit_inline(&mut self, inline: &mut Inline) {
        let prefix = &self.context.prefix;
        match inline {
            _ if prefix.is_empty() => {}
            Inline::Image(image) => {
                let held = |d: &Arc<Document>| d.media.contains(&*image.target.url);
                if !self.context.document.as_ref().is_some_and(held) {
                    image.target.url = paths::rebase(&image.target.url, prefix).into();
                }
            }
            Inline::Link(link) => link.target.url = paths::rebase(&link.target.url, prefix).into(),
            _ => {}
        }
        panir::walk_inline(self, inline);
    }
}

fn remove(attr: &mut Attr, names: &[&str]) {
    attr.attributes.retain(|(k, _)| !names.contains(&&**k));
}

impl Walk<'_, '_> {
    fn warn(&mut self, attr: &Attr, reason: String) {
        self.pass.warnings.push(Warning {
            include: attr.get("include").unwrap_or_default().into(),
            file: self.context.name.clone(),
            reason,
        });
    }

    fn failed(&mut self, attr: &mut Attr, reason: String) {
        self.warn(attr, reason);
        self.rebase_include(attr);
    }

    /// An element whose include failed: as it was, but for its path.
    fn rebase_include(&self, attr: &mut Attr) {
        for (_, path) in attr.attributes.iter_mut().filter(|(k, _)| k == "include") {
            *path = paths::rebase(path, &self.context.prefix).into();
        }
    }

    /// A code block with the file's text after its own; or the raw block it
    /// becomes.
    fn code(&mut self, code: &mut CodeBlock) -> Result<Option<Block>, String> {
        let attr = &code.attr;
        let line = |camel: &str, hyphenated: &str| {
            let given = attr.get(hyphenated).map(|v| (hyphenated, v));
            match given.or(attr.get(camel).map(|v| (camel, v))) {
                None => Ok(None),
                Some((name, v)) => match whole(v) {
                    Some(n @ 1..) => Ok(Some(n as usize)),
                    _ => Err(format!("{name}=\"{v}\" is not a whole number from 1")),
                },
            }
        };
        let start = line("startLine", "start-line")?;
        let end = line("endLine", "end-line")?;
        let dedent = match attr.get("dedent") {
            None => 0,
            Some(v) => match whole(v) {
                Some(n @ 0..) => n as usize,
                _ => return Err(format!("dedent=\"{v}\" is not a whole number")),
            },
        };
        if attr.get("raw") == Some("") {
            return Err("raw=\"\" names no format".into());
        }
        let encoding = self.encoding(attr)?;
        let file = self.locate(attr.get("include").unwrap_or_default())?;
        let text = self.pass.text(&file, &encoding)?;

        let lines = text.lines();
        let first = start.unwrap_or(1);
        let last = end.unwrap_or(lines.len()).min(lines.len());
        if (start.is_some() || end.is_some()) && first > last {
            let n = lines.len();
            return Err(format!("the range selects none of the file's {n} lines"));
        }
        let selected = lines.get(first - 1..last).unwrap_or_default();
        let bytes = match selected {
            [] => 0,
            [first, ..] => selected[selected.len() - 1].end + 1 - first.start,
        };
        self.pass.count(&file, bytes, 0)?;
        let selected = selected.iter().map(|line| {
            let line = &text.text[line.clone()];
            let spaces = line.len() - line.trim_start_matches(' ').len();
            &line[spaces.min(dedent)..]
        });
        let own = (!code.text.is_empty()).then_some(&*code.text);
        let text = own.into_iter().chain(selected).collect::<Vec<_>>();
        let text = text.join("\n");

        if let Some(format) = attr.get("raw") {
            let raw = RawBlock {
                format: format.into(),
                text: text.into(),
            };
            return Ok(Some(raw.into()));
        }
        let own = own.is_some();
        code.text = text.into();
        remove(&mut code.attr, &CODE_ATTRIBUTES);
        // the source's numbers, when the file's lines are the block's first
        if let Some(start) = start
            && !own
            && code.attr.get("startFrom").is_none()
        {
            code.attr.set("startFrom", start.to_string());
        }
        Ok(None)
    }

    /// What a div's include adds to the div; or nothing, the warning said.
    fn included(&mut self, attr: &Attr) -> Result<Vec<Block>, ()> {
        let (file, shift, document) = self.read_document(attr).map_err(|r| self.warn(attr, r))?;
        let include = attr.get("include").unwrap_or_default();
        let mut chain = self.context.chain.clone();
        chain.push(file.real);
        let inner = Context {
            name: paths::slashes(&file.name.to_string_lossy()),
            dir: file
                .name
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default(),
            real_dir: file.real_dir,
            depth: self.context.depth + 1,
            chain,
            prefix: paths::inner_prefix(&self.context.prefix, include),
            document: Some(document.clone()),
        };
        // (the document kept for the file's next include is not changed)
        let mut blocks = document.blocks.clone();
        Walk {
            pass: self.pass,
            context: &inner,
        }
        .visit_blocks(&mut blocks);
        if shift != 0 {
            Shift(shift).visit_blocks(&mut blocks);
        }
        Ok(blocks)
    }

    fn read_document(&mut self, attr: &Attr) -> Result<(Located, i64, Arc<Document>), String> {
        let shift = match attr.get("shift-heading-level-by") {
            None => 0,
            Some(v) => whole(v)
                .ok_or_else(|| format!("shift-heading-level-by=\"{v}\" is not a whole number"))?,
        };
        let encoding = self.encoding(attr)?;
        let include = attr.get("include").unwrap_or_default();
        let file = self.locate(include)?;
        if self.context.chain.contains(&file.real) {
            return Err("a cycle: the file is already being included".into());
        }
        let text = self.pass.text(&file, &encoding)?;
        let format = match attr.get("format") {
            Some(format) => format.to_string(),
            None => {
                format_of(include).map_or_else(|| self.pass.includer.format.clone(), str::to_string)
            }
        };
        let (document, size) = (self.pass)
            .document(&file, encoding, &format, &text.text)
            .ok_or_else(|| format!("pandoc cannot read it as \"{format}\""))?;
        self.pass.count(&file, text.text.len(), size)?;
        Ok((file, shift, document))
    }

    fn encoding(&self, attr: &Attr) -> Result<Encoding, String> {
        let Some(name) = attr.get("encoding") else {
            return Ok(None);
        };
        if self.pass.includer.untrusted {
            return Err("encoding is not for an untrusted document".into());
        }
        match text::encoding_fault(name) {
            Some(fault) => Err(fault),
            None => Ok(Some(name.into())),
        }
    }

    /// The file an element names, inside the roots both as written and with
    /// its links resolved.
    fn locate(&self, include: &str) -> Result<Located, String> {
        let roots = &self.pass.includer.roots;
        let inside = |path: &Path| roots.iter().any(|root| path.starts_with(root));
        if include.is_empty() {
            return Err("the path is empty".into());
        }
        if paths::is_url(include) {
            return Err("a URL is not a path".into());
        }
        if self.context.depth >= MAX_DEPTH {
            return Err(format!("more than {MAX_DEPTH} nested includes"));
        }
        if roots.is_empty() {
            return Err("there are no roots, so no file is included".into());
        }
        let written = self.context.real_dir.join(include);
        if !inside(&paths::lexical(&written)) {
            return Err("outside the roots".into());
        }
        // (one written as a directory, whatever is there)
        let end = paths::slashes(include);
        if end.ends_with('/') || end.ends_with("/.") {
            return Err("cannot be read".into());
        }
        let unread = |_| "cannot be read".to_string();
        let real = paths::resolve(&written).map_err(unread)?;
        if !inside(&real) {
            return Err("a symbolic link leads outside the roots".into());
        }
        let real_dir = match written.parent() {
            Some(dir) => paths::resolve(dir).map_err(unread)?,
            None => return Err("cannot be read".into()),
        };
        let dir = &self.context.dir;
        let name = match dir == Path::new(".") {
            true => PathBuf::from(include),
            false => dir.join(include),
        };
        Ok(Located {
            name,
            real,
            real_dir,
        })
    }
}

impl Pass<'_> {
    /// Counts an include of these bytes of text, and the tree made of them
    /// (0: none), or says why it is too much.
    fn count(&mut self, file: &Located, bytes: usize, tree: usize) -> Result<(), String> {
        let left = self.includer.left.checked_sub(bytes);
        let tree_left = self.includer.tree_left.checked_sub(tree);
        let (left, tree_left) = left.zip(tree_left).ok_or("too much is included")?;
        let counted = &mut self.includer.counted;
        if counted.files.contains(&file.real) {
            let size = if tree > 0 { tree } else { bytes };
            let again = counted.again.saturating_add(size.max(LEAST_AGAIN));
            if again > MAX_AGAIN {
                return Err("too much is included again".into());
            }
            counted.again = again;
        } else {
            counted.files.insert(file.real.clone());
        }
        self.includer.left = left;
        self.includer.tree_left = tree_left;
        Ok(())
    }

    /// What is kept of a file, read now if it has not been.
    fn entry(&mut self, file: &Located) -> &mut Entry {
        let host = &mut self.host;
        let files = &mut self.includer.files;
        files.entry(file.real.clone()).or_insert_with(|| Entry {
            bytes: match host.read(&file.real) {
                Ok(bytes) => Ok(Arc::new(bytes)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Err("not found".into()),
                Err(_) => Err("cannot be read".into()),
            },
            texts: HashMap::new(),
            documents: HashMap::new(),
        })
    }

    fn text(&mut self, file: &Located, encoding: &Encoding) -> Kept<Text> {
        let entry = self.entry(file);
        let bytes = entry.bytes.clone()?;
        let text = entry.texts.entry(encoding.clone());
        text.or_insert_with(|| {
            let text = text::text_of(&bytes, encoding.as_deref())?;
            Ok(Arc::new(Text::new(text)))
        })
        .clone()
    }

    fn document(
        &mut self,
        file: &Located,
        encoding: Encoding,
        format: &str,
        text: &str,
    ) -> Option<Parsed> {
        let key = (encoding, format.to_string());
        if let Some(kept) = self.entry(file).documents.get(&key) {
            return kept.clone();
        }
        let stop = self.includer.tab_stop;
        let name = format.split(['+', '-']).next().unwrap_or_default();
        // (formats in which a tab has a meaning keep theirs)
        let keep = stop == 0 || ["t2t", "man", "tsv"].contains(&name) || !text.contains('\t');
        let document = match keep {
            true => self.host.document(text, format),
            false => self.host.document(&text::expand_tabs(text, stop), format),
        };
        let document = document.map(|mut d| {
            let size = json_size(&mut d.blocks);
            (Arc::new(d), size)
        });
        self.entry(file).documents.insert(key, document.clone());
        document
    }
}

/// How many bytes a document of these blocks is as pandoc's JSON.
fn json_size(blocks: &mut Vec<Block>) -> usize {
    struct Size(usize);
    impl io::Write for Size {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut size = Size(0);
    let mut doc = Pandoc::default();
    std::mem::swap(blocks, &mut doc.blocks);
    // (nothing fails to be counted)
    _ = panir::to_writer(&mut size, &doc);
    std::mem::swap(blocks, &mut doc.blocks);
    size.0
}

/// The included document's headings, moved; one above the top is a paragraph.
struct Shift(i64);

impl VisitMut for Shift {
    fn visit_block(&mut self, block: &mut Block) {
        panir::walk_block(self, block);
        if let Block::Header(header) = block {
            header.level += self.0;
            if header.level < 1 {
                *block = Block::Para(std::mem::take(&mut header.content));
            }
        }
    }
}

/// A whole number of one to nine digits, and a minus sign if it has one
/// (which where it is not allowed makes the number out of range).
fn whole(text: &str) -> Option<i64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let number = (1..=9).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
    number.then(|| text.parse().ok()).flatten()
}

/// The format that a file's name says, as pandoc has it, but for Markdown.
fn format_of(path: &str) -> Option<&'static str> {
    let extension = Path::new(path).extension()?.to_str()?.to_lowercase();
    Some(match extension.as_str() {
        "adoc" | "asciidoc" => "asciidoc",
        "bib" => "biblatex",
        "context" | "ctx" => "context",
        "csv" => "csv",
        "db" => "docbook",
        "dj" => "djot",
        "docx" => "docx",
        "dokuwiki" => "dokuwiki",
        "epub" => "epub",
        "fb2" => "fb2",
        "htm" | "html" | "xhtml" => "html",
        "icml" => "icml",
        "ipynb" => "ipynb",
        "json" => "json",
        "latex" | "ltx" | "tex" => "latex",
        "markua" => "markua",
        "ms" | "roff" => "ms",
        "muse" => "muse",
        "native" => "native",
        "odt" => "odt",
        "opml" => "opml",
        "org" => "org",
        "pod" => "pod",
        "pptx" => "pptx",
        "ris" => "ris",
        "rst" => "rst",
        "rtf" => "rtf",
        "s5" => "s5",
        "t2t" => "t2t",
        "tei" => "tei",
        "textile" => "textile",
        "tsv" => "tsv",
        "typ" => "typst",
        "wiki" => "mediawiki",
        "xlsx" => "xlsx",
        "xml" => "xml",
        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" => "man",
        _ => return None,
    })
}
