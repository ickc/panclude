# Changelog

## 0.1.0 (unreleased)

- A Rust library, `rust/`, that does the same in a program without pandoc.
  It passes the same cases; the specification's section 8 says where it
  differs.
- What files included before may add to a conversion is bounded: 20 MB in
  all. Files that each included the next twice took any amount of memory.
- `encoding="NAME"` on an element: the file is in that encoding, any that the
  system knows, rather than UTF-8. (An `encoding` attribute beside `include`
  was kept on the element; it is now read and removed.)
- Tested on linux-64, linux-aarch64, osx-64, osx-arm64 and win-64. On
  Windows, messages name included files with `/`, and the porting filter
  writes paths with `/`. A file whose name is beyond ASCII is read on
  Windows too (by a pandoc with `pandoc.system.read_file`; an older one does
  not find it there).
- The specification is settled for 0.1: a failed include leaves the element
  and warns; the built-in reads the main document's directory unless given
  roots; relative paths in included content are rewritten; a div's format is
  its own, else its file extension's, else the main document's.
- A number has at most nine digits; a longer one is a failure. (A heading
  shifted by one near 2^63 came out differently from each implementation.)
- A path ending in `/` or `/.` names a directory, so it fails, whatever is
  there.
- An attribute given twice: the first counts, and the step removes both. The
  Lua filter left the second `include`, for a second run to include.
- An image alone in its paragraph may carry `include`:
  `![caption](#fig-bands){include="analysis.ipynb"}` becomes a div that
  holds the paragraph and includes the file, as a div written so does.
  The image keeps its target, for the filter that picks from the file's
  content.
- Media a reader finds inside an included file (a notebook's outputs and
  attachments) stay in pandoc's media bag, and an image naming one is no
  longer rewritten as a path: an included notebook in another directory
  lost every output's image to that.
- The tabs of an included document are made spaces to the tab stop, as the
  main document's are, so that included text reads as it would in place: they
  stayed in code, math and raw HTML, and shifted a simple table's columns.
- A file is read once in a conversion, however many elements include it,
  and parsed once for each format. Nothing is kept between conversions.
- Under Quarto, a relative path starts at the directory of the page being
  rendered, `quarto.doc.input_file`, rather than at that of the temporary
  copy Quarto runs pandoc on, where every relative include failed
  ([#6](https://github.com/ickc/panclude/issues/6)). Stock pandoc is
  unchanged.
- `panclude.lua`, the Lua filter for stock pandoc 3.2 or later: the
  `include` attribute on a code block (the file's text, with `startLine`,
  `endLine` and `dedent`), on a code block with `raw="FORMAT"` (raw
  content), and on a div (the file read as a document, with `format` and
  `shift-heading-level-by`, nested includes, and relative image and link
  paths rewritten). A failure leaves the element as it was, with a
  warning in pandoc's log.
- `tests/cases/`, the conformance cases of the specification, as plain
  files, and their runner, `pixi run test`.
- The cases of the step built into libpandoc (`only: builtin`): roots,
  as given and by default, symbolic links leaving them, pandoc's sandbox,
  `untrusted` with and without the host's roots, a cycle through a link,
  a format's own includes; `SPEC.md` has the built-in's rules and
  messages, and the case files `roots` and `untrusted`.
- `tools/port-include-files.lua` rewrites pandoc-ext/include-files'
  blocks into panclude's divs.
- The included content is appended to what the element holds instead of
  replacing it: a code block keeps its text (a YAML header of options for
  the filter owning its class), the file's text after it, and a div its
  blocks, the file's after them. panclude does not look at what the
  element holds, so it needs to know nothing of how the element is
  consumed, and without panclude the element shows what it holds.
