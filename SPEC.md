# panclude: specification, version 0.1

One behaviour, in `panclude.lua`, a Lua filter for stock pandoc, run first;
in a step built into libpandoc, named in the filter list; and in `rust/`, a
library for a host without pandoc (section 8). The attribute is `include`; the file's content goes after the
element's own; raw content is `raw=FORMAT` beside it; an image alone in
its paragraph gets a div around the paragraph, which includes the file. A
file is read once in a conversion.

This is what the implementations do, and what documents can rely on:
the attributes' names and meaning, the reasons of failures (section 3) and
the step's name and entry in a filter list (section 4). The version is the
Lua filter's, first two numbers; the changelog says what a new one breaks.

## 1. What is included

An element pandoc's reader has parsed carries `include="PATH"`, anywhere
in the document: in a list, a table's cell, a note, the metadata. The step
appends the file's content to the element's own, and never interprets
either beyond what the element says. It does not look at the element's
own content: whatever consumes the element (the filter that owns its
class) tells the two apart, if it needs to. Without the step, the element
shows what it holds.

A number in an attribute the step reads is a whole number written in one
to nine decimal digits (`7`, `07`; `-1` only where said); anything else
(`0x7`, `1.0`, `x`, empty, ten digits) is a failure (section 3).

Of an attribute given twice, the first counts. Where the step removes an
attribute, it removes every one of that name, so that a second run finds
none.

### A code block: the file's text, verbatim

````markdown
```{.haskell include="src/Main.hs" startLine=10 endLine=24 dedent=2}
```

```{.table include="sales.csv"}
---
caption: Sales by region
---
```
````

- The file's text: read as UTF-8, or in the element's `encoding` (below), a
  byte order mark at its start dropped, line endings as `\n` (CRLF and a lone CR alike), the final
  newline dropped (a code block's text has none). A file's lines are what
  the newlines separate, the final newline ending the last line: an empty
  file has none, a file of one newline has one, empty.
- It is appended to the block's text: an empty block's text becomes the
  file's text; a block with text of its own keeps it, and the file's text
  follows, after one `\n`: the block's lines, then the file's (own text
  ending in a blank line keeps it, before the file's). An empty file has
  no lines, so it adds none: the block's text stays its own. The block's
  own text is not looked at (a YAML header for the filter owning the
  class, a line of explanation): it is kept as it is.
- `startLine`, `endLine` (also `start-line`, `end-line`; given both
  spellings, the hyphenated one is used, as include-code-files does):
  the file's lines counted from 1, both ends included; a number from 1. An
  `endLine` past the last line ends at the last line. A range that
  selects no line (a `startLine` past the last line or after `endLine`,
  any range of an empty file) is a failure; an empty file without a
  range is an empty block.
- `dedent=N`: up to N leading spaces removed from each of the file's
  lines (not the block's own); a number from 0. Only spaces before the
  line's first other character count; a tab is another character.
- These are pandoc-ext include-code-files' names, and its documents give
  the same result, but for where a relative path starts (section 2),
  `dedent` (include-code-files removes every space among a line's first
  N characters, even after other text), a block with text of its own
  (include-code-files replaces the text), and in corners that filter does
  not handle (its text keeps the final newline and any CR; a failure
  there empties the block; it sets `startFrom` over the block's own).
- Afterwards `include`, the range (both spellings), `dedent` and
  `encoding` are removed from the block. With `startLine`, no `startFrom` of its own and
  no text of its own, `startFrom` is set to it, as a number (`07` gives
  `7`), so that `.numberLines` shows the source's numbers. (pandoc reads
  `startFrom`, not `start-from`.) With text of its own, the file's first
  line is not the block's: `startFrom` is not set.
- Everything else on the block stays, so the filter that owns its class
  (a table from CSV, a diagram) sees a block that held the text all
  along.
- Not in this version: named snippets
  (pandoc-include-code's `snippet=NAME`), inline code, spans.

### A code block with `raw="FORMAT"`: raw content

````markdown
```{include="header.tex" raw="latex"}
```
````

The block is replaced by a raw block of that format holding the text the
code block would get: its own text, then the file's (ranges and `dedent`
as above). A raw block has no attributes: the code block's identifier,
classes and other attributes go with it. An empty `raw` is a failure.

### A div: the file as a document

```markdown
::: {include="chapters/intro.md" shift-heading-level-by=1}
:::

::: {.theorem include="theorem.md"}
[Pythagoras]{.info}
:::
```

- The file is read as a document and its blocks go after the div's own:
  a div holding blocks keeps them (a leading paragraph, pandoc-amsthm's
  `[note]{.info}`), and one holding none gets the file's alone. The div
  stays, without `include`, `format`, `shift-heading-level-by` and
  `encoding`.
- The div's own blocks are not looked at, but they are the document's:
  an include in them is done as any other, from the file holding the div,
  whether the div's include succeeds or fails, after it (so the warnings
  of the file the div includes come before those of its own blocks).
  `shift-heading-level-by` does not shift their headings; when the div is
  itself in included content, their paths are rewritten with the rest of
  that content.
- **Format:** the div's `format` (as pandoc's `-f` takes it,
  extensions included) if given, with pandoc's defaults for that format;
  else, when the file's extension names a format other than markdown
  (`.rst`, `.org`, `.tex`, `.html`, ..., as pandoc names a format from
  a file name: `.txt` is markdown), that format with pandoc's defaults;
  else the main document's reader and its extensions. The built-in knows
  the main reader exactly. A Lua filter is told the reader's extensions
  (`PANDOC_READER_OPTIONS`) but not its name. Under a libpandoc host the
  environment variable `PANDOC_INPUT_FORMAT` names it, extensions
  included (`commonmark_x-smart`), and the filter uses that. Stock pandoc
  does not set it: the filter assumes markdown, with the document's
  extensions when markdown has them all, else with markdown's defaults
  (the main reader is then not markdown, and its extensions do not fit).
- The file's tabs are made spaces to the main document's tab stop, as
  pandoc makes that document's own; not in a file read as `t2t`, `man` or
  `tsv`, where a tab has a meaning. With `--preserve-tabs` the built-in
  keeps them; a Lua filter is not told of it, and makes them spaces. (A
  file included as text, in a code or raw block, keeps its tabs.)
- The file is read with the main document's other reader options (tab
  stop, default image extension, ...), but as a part of a document, not
  a standalone one: so a reader such as rst's does not take a lone first
  heading for the title, which would then go with the metadata.
- The built-in reads it in pandoc's sandbox, with no files: a format's
  own includes in it (LaTeX's `\input`, RST's `include`, Org's
  `#+INCLUDE`) read nothing, with pandoc's warning, as they could
  otherwise read outside the roots (section 2). The Lua filter's
  `pandoc.read` reads them.
- `shift-heading-level-by=N`: N, a number that may be negative, added to
  the level of each heading of the included document, those it includes
  in turn too (so shifts add up through nesting). A level below 1 becomes
  a paragraph of the heading's text, as pandoc's own option makes it
  (pandoc's exception, a heading taken for the title, does not arise:
  the metadata is dropped).
- The included document's metadata is dropped.
- **Media.** A reader that finds media inside the file (a notebook's
  outputs and attachments) puts them in pandoc's media bag under names of
  its own, as when pandoc reads that file itself. They stay there, for
  the writer or `--extract-media`, whether or not the content that names
  them is kept by a later filter. pandoc's choice among the formats of a
  notebook's output (`--ipynb-output`) is made on the main document
  before any filter: an included notebook's outputs come in every format
  its reader gives, for a filter to choose from.
- Its footnotes and reference links are its own, as with `--file-scope`:
  this is the filter shape, not the preprocessor's.
- **Nested includes** are resolved, each relative to the file that holds
  it, to a depth of 32: the main document's includes are at depth 1,
  theirs at depth 2, and an include at depth 33, of either kind, is a
  failure. A div including a file that is including it, directly or not
  (the main document included), is a failure (section 3); the same file
  twice side by side is not. A code block may include any file, the one
  holding it too: it reads no further. The Lua filter tells two files
  apart by their paths, with `.` and `..` resolved as text, so a cycle
  through a symbolic link or a name differing in case ends at the depth
  limit; the built-in resolves links.
- **Relative paths in the included content:** an image's or
  a link's target that is a relative path is rewritten so that it names
  the same file from the main document's directory. A target is a
  relative path unless it is empty, starts with `#`, `?`, `/` or `\`, or
  starts with a URL scheme (letters, then `:`, which takes in a Windows
  drive such as `C:`). It is rewritten by putting the directory part of
  the `include` path in front, as written, with `/` (on Windows, `\` in
  the `include` path counts as `/`), and a leading `./` of either
  dropped: `![](img.png)` in `chapters/a.md` becomes
  `![](chapters/img.png)`. `..` is kept (`chapters/../img.png`), as
  pandoc's own `rebase_relative_paths` keeps it, which leaves symbolic
  links to the system. Done at each level of nesting, this names the file
  from the main document's directory. The `include` of an element whose
  include failed inside included content is rewritten the same way, so
  that it still names the same file. Raw content is not looked into.
  An image whose target is the name of media that the file's own reader
  put in the media bag (above) names no file: it is left as it is, here
  and at every level above. Only that reader's media count, and only for
  that file's own content: an image in another included file (the file
  that includes this one, or one included beside it) that names a file of
  its own by such a name is rewritten as any other. So each file's own
  content is rewritten once, with the directory parts of every include on
  the way to it in front, outermost first: what rewriting it at each
  level in turn would give.

### An image alone in its paragraph: a div around the paragraph

```markdown
![The fit, and its bands](#fig-bands){include="analysis.ipynb"}
```

A paragraph (pandoc's `Para` or `Plain`) whose only inline is an image
with `include` is replaced by a div that holds the paragraph and includes
the file, as a div written so does (above):

```markdown
::: {include="analysis.ipynb"}
![The fit, and its bands](#fig-bands)
:::
```

- What holds an image cannot hold a document's blocks, so the step makes
  the div: the only element it makes. The div has no identifier and no
  classes, and its attributes are those a div's include reads,
  `include`, `format`, `shift-heading-level-by` and `encoding`, moved to it
  from the image; everything else stays on the image, its target included. The
  step does not read the target: what an image's `#fig-bands` picks from
  the file's content is for the filter that owns it.
- Where pandoc has made the paragraph a figure's (`implicit_figures`),
  the div is inside the figure, in the paragraph's place: the figure, its
  identifier and its caption are not touched.
- When the include fails, the paragraph is left exactly as it was, the
  image with its attributes, and no div is made (section 3).
- An image that is not alone (other text in its paragraph, two images)
  is not an include: it is left alone, as below. In included content its
  target is rewritten as any image's, and its `include` is not.

An `include` attribute on any other element (a span, inline code, a
heading, an image among other inlines, a link, ...) is left alone,
without a warning.

### `encoding`: a file that is not UTF-8

````markdown
```{.csv-table include="prices.csv" encoding="GBK"}
```
````

On any element that includes, `encoding="NAME"` says what the file is
written in: its bytes are decoded from that, and what follows (a byte order
mark, line endings, the format) is as for UTF-8. It is for that file alone:
what the file includes in turn is UTF-8, or says so itself.

- **Which names there are is the system's**, and so is what it makes of the
  few characters on which systems differ: this specification lists neither. The
  common names (`GBK`, `Big5`, `Shift_JIS`, `EUC-KR`, `windows-1252`,
  `ISO-8859-1`, `UTF-16`) are known on Linux, macOS and Windows. A document
  to be read anywhere includes UTF-8.
- A name is letters, digits, `-`, `_`, `.` and `:`, a letter or digit
  first; anything else is a failure. So a name cannot have iconv's suffixes
  (`//IGNORE`, `//TRANSLIT`), which drop or replace what cannot be decoded.
- A name that the system does not know, and bytes that are not in the
  encoding, are one failure: nothing is guessed or left out.
- The built-in uses the system's `iconv` function (on Windows,
  `MultiByteToWideChar`). The Lua filter uses pandoc's own decoder, and where
  that does not know the name, the `iconv` command, if there is one: under
  pandoc's own binary for Linux, GBK, Big5 and EUC-KR need it.
- With libpandoc's `untrusted` options the attribute is a failure: a
  document that is not trusted does not choose among the system's decoders.

### A file is read once

Within one conversion a file is read once, however many elements include
it and whatever they are: every include of it sees the same content, even
if the file changes meanwhile. A file read as a document is parsed once
for each format (and encoding) it is read as, so what its reader logs about it comes
once for each; a file that cannot be read fails the same way for every
element, each with its own warning (section 3), and one that pandoc
cannot read as a format brings no media. Each
include is still done on its own: ranges, `dedent`, heading shifts,
rewritten paths and nested includes (which depend on the including file:
depth and cycles) are those of the element. Nothing is kept from one
conversion to the next. The Lua filter tells two files apart by their
paths, as for cycles; the built-in resolves links.

### A file included again

Files that each include the next twice double at each level, so without a
bound a few lines ask for any amount of memory and time. The first include
of a file in a conversion is never bounded. The further ones, of all files
together, may add 20,000,000 bytes: an include that would go past that is a
failure, and a smaller one after it may still be done. An include counts for

- the size of the file's tree as pandoc's JSON, for a file read as a
  document: without the images in a notebook, which are in the media bag,
  and without its nested includes, which count themselves;
- the lines selected, in UTF-8, with their line endings and before `dedent`,
  for a code block;
- 2,000 bytes at least.

Implementations may count the JSON's few bytes around the blocks differently.

## 2. Paths, and what may be read

- A relative `PATH` starts at the directory of the file that holds the
  element: for the main document, its first input file's (pandoc joins
  several input files into one document before any filter runs, so
  which one an element came from is not known), or the working directory
  when it comes from standard input. Under Quarto, which runs pandoc on a
  temporary copy of the page it renders, the main document is the page
  itself, `quarto.doc.input_file`, not the copy.
- A path is taken as written: no globs, no `~`. A URL (a scheme of two
  letters or more, then `:`, such as `https:` or `file:`) is a failure,
  and so is an empty path. One ending in `/` or `/.` names a directory,
  whatever is there, so it cannot be read. When the main document is itself read from a
  URL, every include fails: there is no directory to start from.
- **`panclude.lua`** reads what pandoc's Lua can read: anything the
  process can. Its documentation says so.
- **The built-in** reads only inside its **roots**, directories and
  what is below them:
  - by default the main document's directory: its first input
    file's, or the working directory for standard input (also for the
    input a libpandoc host gives `pandoc_convert`, which pandoc reads
    from a temporary file);
  - instead, those its filter entry names, `{"type": "panclude",
    "roots": ["DIR", ...]}`, relative ones from the working directory;
    the main document's directory is then a root only if named. Each
    must be a directory: else the conversion fails, an option error;
  - under pandoc's sandbox (`--sandbox`, `"sandbox": true`), only roots
    named so: an entry naming none (`-F panclude`, `"panclude"`) has
    none, as pandoc's sandbox reads only the files the options name;
  - with libpandoc's `untrusted` options, only the roots the host gives,
    `"untrusted": {"panclude-roots": ["DIR", ...]}`: the untrusted
    options may name the step (`"filters": ["panclude"]`), not its
    roots, and without the host's there are none.

  A path is judged from the directory of the file holding the element,
  that directory's symbolic links resolved, twice: as written, `.` and
  `..` resolved by its text, it must lie inside a root (else `outside the
  roots`, whether the file exists or not); and so must the file once its
  own symbolic links are resolved (else `a symbolic link leads outside
  the roots`). The file read is the one so resolved. With no roots at
  all, every include fails (`there are no roots, so no file is
  included`).
- **In the directory sandbox** (libpandoc.wasm seeing only the
  directories its host opens to it) the built-in is the same, and those
  directories are all there is.

## 3. Failures

A file missing, unreadable or outside the roots, an attribute's number
that is not one (section 1), an empty `raw`, a range that selects
nothing, text that is not UTF-8 (or not in its `encoding`), a name that is
none of an encoding, a format pandoc does not know, a
document that does not parse, a cycle, the depth limit, too much included
again, a URL, an empty path, a main document read from a URL:

- **the element is left exactly as it was**, attributes and content,
  nothing appended (but for the rewriting of its path when it is inside
  included content, section 1, and a div's own includes, done as any
  others); for an image alone in its paragraph, the paragraph is left so
  and no div is made; and
- **a warning** through pandoc's log names the path, the reason, and the
  file holding the element: so pandoc's
  `--fail-if-warnings` is the strict mode, and without it the document
  degrades as it does where the step is absent.

No message shows a file's content: pandoc's own message when a document
does not parse can quote it, so it is not passed on. The message is

```
panclude: cannot include "PATH" in FILE: REASON
```

with `PATH` as the element gives it, `FILE` the file holding the element
(the main document's first input file as given on the command line,
`standard input`, or an included file's path as opened, from the working
directory), and `REASON` one of:

| failure | `REASON` |
|---|---|
| no such file | `not found` |
| the file cannot be opened or read (a directory, a path written as one, no permission) | `cannot be read` |
| outside the roots, as written (the built-in) | `outside the roots` |
| inside them as written, outside once symbolic links are resolved (the built-in) | `a symbolic link leads outside the roots` |
| no roots at all (the built-in: pandoc's sandbox, `untrusted`, `"roots": []`) | `there are no roots, so no file is included` |
| a number that is not one | `startLine="x" is not a whole number from 1` (also `endLine`, `start-line`, `end-line`, as written); `dedent="x" is not a whole number`; `shift-heading-level-by="x" is not a whole number` |
| an empty `raw` | `raw="" names no format` |
| an `encoding` that cannot be a name | `encoding="x//y" is not the name of an encoding` |
| an `encoding` with `untrusted` options (the built-in) | `encoding is not for an untrusted document` |
| a range that selects nothing | `the range selects none of the file's N lines` |
| not UTF-8 | `not UTF-8` |
| not in the `encoding` given, or one that the system does not know | `cannot be decoded as "NAME"` |
| an unknown format, an extension the format does not have, a document that does not parse | `pandoc cannot read it as "FORMAT"` |
| a cycle | `a cycle: the file is already being included` |
| the depth limit | `more than 32 nested includes` |
| too much of files included before (section 1) | `too much is included again` |
| a URL | `a URL is not a path` |
| an empty path | `the path is empty` |
| the main document read from a URL | `the document is a URL, so no file is included` |

When an element has more than one fault, the first of these checks
gives the reason: the element's attributes, the path, the depth, the
roots (the built-in), a cycle, the file, its range, its format, how much
is included again.

The Lua filter warns with `pandoc.log.warn`, which pandoc 3.2 added; it
needs pandoc 3.2 or later. Its warnings are `ScriptingWarning`s in
pandoc's log (`--log`), the message as above. The built-in's are too,
without a source position.

## 4. Order

The step runs before every other filter: `-L panclude.lua` first on a
pandoc command line; in a libpandoc host, the reserved name `panclude` in
the filter list, as `citeproc` is one: `-F panclude` on a command line,
`"panclude"` or `{"type": "panclude", "roots": [...]}` in the options'
`"filters"` (a program named `panclude` is then not run: name it
`./panclude`). The built-in runs where it is placed: after other
filters, it leaves to them the elements as the reader made them, and
libpandoc neither moves it nor warns. An element it handled no longer has
`include`, so running it twice changes nothing (the file's content is
appended once), but for an element whose
include failed, which the second run tries again (with a warning again;
for a cycle or the depth limit, one level further).

## 5. Left out

The preprocessor shape (text spliced in before parsing); metadata from a
file (`--metadata-file`); data a filter needs that is not an include (a
bibliography: `citeproc-files`); binary formats (their files are not
UTF-8 text, so they fail as such); guessing a file's encoding; URLs.

## 6. What existing documents need

- pandoc-ext include-code-files: nothing, but for a document outside the
  working directory (its paths start at the working directory), `dedent`
  of lines with spaces after other text, and the corners of section 1.
- pandoc-ext include-files: a porting filter
  (`tools/port-include-files.lua`) rewrites each ```` ```{.include} ````
  block into one div a file, its automatic heading shift written out as
  `shift-heading-level-by`.
- A filter with an include of its own for its block's content (pantable's
  `include:` key in the block's YAML): the file name moves to the
  attribute, and the block keeps its options.

## 7. Conformance

A directory of cases, `tests/cases/`, one directory a case. One runner
runs every case against `pandoc -L panclude.lua` (`spec/cases_spec.lua`),
another, libpandoc's (`test/panclude.mjs` there), against libpandoc's
`pandoc_main` with the built-in, natively and in libpandoc.wasm; the
cases about roots, symbolic links, `untrusted` and pandoc's sandbox are
the built-in's alone. The Rust library's tests (`rust/tests/cases.rs`) run
them too, the built-in's among them, but for media, a document at a URL and
pandoc's exit status. A case is plain files, in the case's directory,
which is the working directory pandoc runs in:

| file | |
|---|---|
| `doc.md` | the document, and beside it the files it names |
| `args` | optional: pandoc's arguments, one a line, the document's path among them; without it, `doc.md`. A line with `{panclude}` stands for the step there (the Lua runner puts the filter's path in its place: `--lua-filter={panclude}`; libpandoc's makes the line `--filter=panclude`); without such a line, the runner puts the step first |
| `roots` | optional, `only: builtin`: the step's roots, one directory a line, relative to the case's directory; the step is then `{"type": "panclude", "roots": [...]}`, the only filter (`pandoc_main`'s `filters_json`) |
| `untrusted` | optional, `only: builtin`: the value of libpandoc's `"untrusted"` (`true`, or `{"panclude-roots": [...]}`); the case is then a conversion of `stdin` (`pandoc_convert`) with the untrusted options `{"filters": ["panclude"]}`, to the native format, and has no `args` |
| `stdin` | optional: the document, given on standard input; then `args` defaults to none |
| `env` | optional: `NAME=VALUE` lines, set in pandoc's environment (`PANDOC_INPUT_FORMAT` is otherwise empty for the Lua filter) |
| `only` | optional: `lua` or `builtin`, the one implementation the case is for |
| `expected.native` | the document expected, as pandoc's native format; the runner reads it with the same pandoc and compares the two as that pandoc writes them (`-s -t native`), so the native writer's layout, which changes between versions, does not matter. Absent when pandoc is expected to fail |
| `warnings` | optional: the warnings expected, one a line, in order, as pandoc's log (`--log`) gives them: a filter's `message`, any other warning's `pretty` text. Without it, none |
| `status` | optional: pandoc's exit status expected; without it, 0 |

`pixi run gen-cases NAME` writes `expected.native`, `warnings` and
`status` from what the filter does, for review before they are
committed.

## 8. In a host without pandoc

The Rust library (`rust/`) does the includes of a document that its host has
read, such as a note in an editor's live preview. It does what sections 1 to
3 say, the paths as the built-in does, with these differences:

- **Roots** are always given by the host. There is no default.
- **Formats** are those its host reads. Another is the failure
  `pandoc cannot read it as "FORMAT"`, which a host may say in words of its
  own. Only format names and file extensions decide it, never the content.
- **Encodings** are the
  [web's](https://encoding.spec.whatwg.org/#names-and-labels), and Windows's
  `cp932`, `cp936`, `cp949` and `cp950`, not the system's: another name is
  the failure `cannot be decoded as "NAME"`. So a name that only one system
  knows works in pandoc on that system and not here.
- **Media** in a file are named by the host, which keeps them.
- **Once** is until the host says otherwise, not until the conversion ends:
  a document done again at each key reads no file again.
- **A limit**, if the host sets one, on the text included in all, and one on
  its trees as JSON, first includes too: past either, `too much is included`.
