--[[
panclude.lua 0.1.0: the include attribute, as a pandoc Lua filter.

    ```{.haskell include="src/Main.hs" startLine=10 endLine=24}
    ```

    ```{include="header.tex" raw="latex"}
    ```

    ::: {include="chapters/intro.md" shift-heading-level-by=1}
    :::

    ![A caption](#fig-bands){include="analysis.ipynb"}

The included content goes after what the element holds: a code block's
text gets the file's text, verbatim; with raw="FORMAT" the block becomes
raw content; a div gets the file's blocks, read as a document; an image
alone in its paragraph gets a div around the paragraph, which includes the
file. What the element holds is not looked at. A file is read once in a
conversion. A relative path starts at the directory of
the file holding the element. When an include fails, the element is left
as it was, with a warning in pandoc's log (so --fail-if-warnings makes it
an error).

Run it before any other filter: pandoc -L panclude.lua ...

It reads whatever pandoc's Lua can read: anything the process can.

Specification: https://github.com/ickc/panclude/blob/main/SPEC.md
License: BSD-3-Clause
]]

PANDOC_VERSION:must_be_at_least '3.2'

local path = pandoc.path

-- Nested includes deeper than this fail.
local MAX_DEPTH = 32

-- How many bytes files included before may add in all, and what each such
-- include counts for at least: files that include others twice double at
-- each level, so a few lines could ask for any amount of memory and time.
-- A document's bytes are those of its tree as pandoc's JSON: what it takes,
-- and without the images that a notebook holds.
local MAX_AGAIN = 20000000
local LEAST_AGAIN = 2000

-- On Windows a path may use either separator.
local WINDOWS = path.separator == '\\'
local SEPARATORS = WINDOWS and '[/\\]' or '/'

------------------------------------------------------------------------
-- Small helpers

-- A whole number in decimal, as an attribute's text; nil if it is not, or
-- has more than nine digits.
local function whole(text, negative_allowed)
  local pattern = negative_allowed and '^%-?%d+$' or '^%d+$'
  if text and text:match(pattern) and #text:gsub('^%-', '') <= 9 then return math.tointeger(tonumber(text)) end
  return nil
end

-- A URL: a scheme of two letters or more, then a colon. One letter and a
-- colon is a Windows drive.
local function is_url(p)
  return p:match('^%a[%w+.-]+:') ~= nil
end

-- The directory part of a path, as written, with '/' between its parts;
-- '' when it has none.
local function directory_of(p)
  if WINDOWS then p = p:gsub('\\', '/') end
  local dir = p:match('^(.*)/[^/]*$')
  if not dir then return '' end
  if dir == '' then return '/' end -- '/f.md'
  while dir:sub(1, 2) == './' do dir = dir:sub(3) end
  if dir == '.' then return '' end
  return dir
end

-- A path with '.' and '..' resolved by its text alone, to tell whether
-- two paths name the same file.
local function lexical(p)
  local parts = {}
  local absolute = p:match('^' .. SEPARATORS) and true or false
  for part in p:gmatch('[^' .. (WINDOWS and '/\\' or '/') .. ']+') do
    if part == '..' and #parts > 0 and parts[#parts] ~= '..' then
      table.remove(parts)
    elseif part ~= '.' then
      parts[#parts + 1] = part
    end
  end
  return (absolute and '/' or '') .. table.concat(parts, '/')
end

-- An image's or link's target that is a relative path: not empty, not a
-- fragment or query, not absolute, and no URL (a Windows drive included).
local function is_relative_target(target)
  return target ~= ''
    and not target:match('^[#?/\\]')
    and not target:match('^%a[%w+.-]*:')
end

-- An attribute removed, however often it was given: the reader keeps every
-- one, attrs[name] is the first, and setting it to nil removes that alone.
local function remove(attrs, name)
  while attrs[name] do attrs[name] = nil end
end

local function rebase_target(target, prefix)
  if not is_relative_target(target) then return target end
  local separator = prefix:sub(-1) == '/' and '' or '/'
  return prefix .. separator .. (target:gsub('^%./', ''))
end

------------------------------------------------------------------------
-- Where the document is

-- The context of the elements of one file: the directory its relative
-- paths start at, its name in messages, how deep it is, the files
-- including it (for cycles), what is put in front of its relative paths
-- so that they name the same files from the main document's directory
-- (prefix: '' for the main document), the names of the media its own
-- reader put in the media bag (media), and the files read so far in this
-- conversion (files, shared by every context: made anew for each
-- document, so nothing is kept once the document is done).
local function main_context()
  -- Quarto runs pandoc on a temporary copy of the page it renders, and
  -- names the page itself in quarto.doc.input_file.
  local first = (quarto and quarto.doc and quarto.doc.input_file) or PANDOC_STATE.input_files[1]
  local cwd = pandoc.system.get_working_directory()
  if not first or first == '-' then
    return { dir = '.', name = 'standard input', depth = 0, chain = {}, cwd = cwd,
             prefix = '', media = {}, files = {}, again = { bytes = 0 } }
  end
  if is_url(first) then
    return { url = true, name = first, depth = 0, chain = {}, cwd = cwd,
             prefix = '', media = {}, files = {}, again = { bytes = 0 } }
  end
  local key = lexical(path.is_absolute(first) and first or path.join({ cwd, first }))
  return {
    dir = path.directory(first), name = first, depth = 0,
    chain = { [key] = true }, cwd = cwd, prefix = '', media = {}, files = {}, again = { bytes = 0 },
  }
end

------------------------------------------------------------------------
-- Reading a file

-- The file an element names: where to open it, and its key for cycles.
-- Returns nil and the reason when it names none.
local function locate(include, ctx)
  if include == '' then return nil, 'the path is empty' end
  if is_url(include) then return nil, 'a URL is not a path' end
  if ctx.url then return nil, 'the document is a URL, so no file is included' end
  if ctx.depth >= MAX_DEPTH then
    return nil, 'more than ' .. MAX_DEPTH .. ' nested includes'
  end
  -- (as some systems would open it, and the built-in would resolve it)
  if include:match(SEPARATORS .. '%.?$') then return nil, 'cannot be read' end
  local open
  if path.is_absolute(include) or ctx.dir == '.' or ctx.dir == '' then
    open = include
  else
    open = path.join({ ctx.dir, include })
  end
  local key = lexical(path.is_absolute(open) and open or path.join({ ctx.cwd, open }))
  return { open = open, key = key }
end

-- On Windows Lua's io takes a file's name in the system's code page, so a
-- name beyond ASCII is not found: pandoc's own reading takes it as it is
-- (a pandoc too old to have it: such names are not found there).
local system_read = WINDOWS and pandoc.system.read_file

-- A file's bytes; or nil and the reason.
local function read_bytes(open)
  if system_read then
    local ok, bytes = pcall(system_read, open)
    if ok then return bytes end
    local missing = tostring(bytes):find('does not exist', 1, true)
    return nil, missing and 'not found' or 'cannot be read'
  end
  local f, _, code = io.open(open, 'rb')
  if not f then
    return nil, code == 2 and 'not found' or 'cannot be read'
  end
  local bytes = f:read('a')
  f:close()
  if not bytes then return nil, 'cannot be read' end
  return bytes
end

-- Windows numbers its encodings, and pandoc there takes those numbers
-- alone: the common names that are not one.
local CODE_PAGES = {
  ['big5'] = 950, ['euc-kr'] = 949, ['gb18030'] = 54936, ['gb2312'] = 936,
  ['gbk'] = 936, ['koi8-r'] = 20866, ['koi8-u'] = 21866,
  ['shift_jis'] = 932, ['shift-jis'] = 932, ['sjis'] = 932,
}
local function code_page(encoding)
  local name = encoding:lower()
  local page = CODE_PAGES[name] or name:match('^windows%-(%d+)$')
  local part = name:match('^iso%-8859%-(%d%d?)$')
  if part then page = 28590 + tonumber(part) end
  return page and 'CP' .. page or encoding
end

-- Bytes in an encoding of that name, as UTF-8; nil when they are not in
-- it, or the system does not know the name. pandoc's own decoder knows
-- the encodings that the system can write too, which for some of them (GBK
-- in pandoc's own binary for Linux) it cannot: the iconv command, where
-- there is one, reads those.
local function decode(bytes, encoding)
  local ok, text = pcall(pandoc.text.fromencoding, bytes,
    WINDOWS and code_page(encoding) or encoding)
  if not ok then
    ok, text = pcall(pandoc.pipe, 'iconv', { '-f', encoding, '-t', 'UTF-8' }, bytes)
  end
  return ok and utf8.len(text) and text or nil
end

-- The text of a file's bytes: UTF-8 checked, or in the encoding named, a
-- byte order mark dropped, line endings as '\n'. Returns nil and the
-- reason when it cannot. Errors from the system are not passed on: the
-- reason is one of a few fixed phrases.
local function text_of(bytes, encoding)
  local text = bytes
  if encoding then
    text = decode(bytes, encoding)
    if not text then return nil, ('cannot be decoded as "%s"'):format(encoding) end
  elseif not utf8.len(text) then
    return nil, 'not UTF-8'
  end
  text = text:gsub('^\239\187\191', '')
  text = text:gsub('\r\n?', '\n')
  return text
end

-- What a conversion has read of one file: read once, whether it is
-- included once or many times, so that every include of it sees the same
-- content. Its bytes or the reason there are none; its texts, by encoding;
-- and the documents read from it, by encoding and format.
local function file_entry(file, ctx)
  local entry = ctx.files[file.key]
  if not entry then
    entry = { texts = {}, documents = {} }
    entry.bytes, entry.reason = read_bytes(file.open)
    ctx.files[file.key] = entry
  end
  return entry
end

local function read_text(file, encoding, ctx)
  local entry = file_entry(file, ctx)
  if not entry.bytes then return nil, entry.reason end
  local read = entry.texts[encoding or '']
  if not read then
    read = { text_of(entry.bytes, encoding) }
    entry.texts[encoding or ''] = read
  end
  return read[1], read[2]
end

-- The lines of a file's text, and where each ends in it, found once: many
-- elements may each take a few lines of one large file.
local split_lines
local function read_lines(file, encoding, ctx)
  local text, reason = read_text(file, encoding, ctx)
  if not text then return nil, reason end
  local read = file_entry(file, ctx).texts[encoding or '']
  if not read.lines then
    local lines, ends, total = split_lines(text), { [0] = 0 }, 0
    for i, line in ipairs(lines) do
      total = total + #line + 1
      ends[i] = total
    end
    read.lines, read.ends = lines, ends
  end
  return read.lines, read.ends
end

-- The reason when a file is included again and its bytes, which `size`
-- tells, are too many; else they are counted. The first include of a file
-- counts nothing.
local function again_fault(file, size, ctx)
  local entry = file_entry(file, ctx)
  if entry.included then
    local total = ctx.again.bytes + math.max(size(), LEAST_AGAIN)
    if total > MAX_AGAIN then return 'too much is included again' end
    ctx.again.bytes = total
  end
  entry.included = true
end

-- The reason when an element's encoding is no name of one: which names
-- there are is the system's, but not the system's suffixes (//IGNORE), nor
-- an option of the command.
local function encoding_fault(encoding)
  if encoding and not encoding:match('^%w[%w._:-]*$') then
    return ('encoding="%s" is not the name of an encoding'):format(encoding)
  end
end

local function warn(include, ctx, reason)
  pandoc.log.warn(('panclude: cannot include "%s" in %s: %s')
    :format(include, ctx.name, reason))
end

------------------------------------------------------------------------
-- A code block: the file's text

-- The lines of a text whose final newline, if any, ends the last line.
split_lines = function(text)
  local lines = {}
  if text == '' then return lines end
  if text:sub(-1) ~= '\n' then text = text .. '\n' end
  for line in text:gmatch('([^\n]*)\n') do lines[#lines + 1] = line end
  return lines
end

-- The attributes the step reads from a code block, checked. Returns nil
-- and the reason when one is not a whole number.
local function code_options(attrs)
  local opts = {}
  -- Both spellings: the hyphenated one wins, as in include-code-files.
  for _, name in ipairs({ 'startLine', 'endLine' }) do
    local hyphenated = name:gsub('%u', function(c) return '-' .. c:lower() end)
    local written = attrs[hyphenated] and hyphenated or name
    local text = attrs[written]
    if text then
      local n = whole(text)
      if not n or n < 1 then
        return nil, ('%s="%s" is not a whole number from 1'):format(written, text)
      end
      opts[name] = n
    end
  end
  if attrs.dedent then
    opts.dedent = whole(attrs.dedent)
    if not opts.dedent then
      return nil, ('dedent="%s" is not a whole number'):format(attrs.dedent)
    end
  end
  if attrs.raw == '' then return nil, 'raw="" names no format' end
  local fault = encoding_fault(attrs.encoding)
  if fault then return nil, fault end
  return opts
end

local function include_code(cb, ctx)
  local attrs = cb.attributes
  local include = attrs.include
  local opts, reason = code_options(attrs)
  local file
  if opts then file, reason = locate(include, ctx) end
  local lines, ends
  if file then lines, ends = read_lines(file, attrs.encoding, ctx) end
  if not lines then
    warn(include, ctx, reason or ends)
    return nil
  end

  local first = opts.startLine or 1
  local last = math.min(opts.endLine or #lines, #lines)
  if (opts.startLine or opts.endLine) and first > last then
    warn(include, ctx, ('the range selects none of the file\'s %d lines'):format(#lines))
    return nil
  end
  reason = again_fault(file, function()
    return ends[last] - ends[math.min(first, last + 1) - 1]
  end, ctx)
  if reason then
    warn(include, ctx, reason)
    return nil
  end
  local selected = {}
  for i = first, last do
    local line = lines[i]
    if opts.dedent then
      local spaces = #line:match('^ *')
      line = line:sub(math.min(spaces, opts.dedent) + 1)
    end
    selected[#selected + 1] = line
  end

  -- Appended to the block's own text: its lines, then the file's. An
  -- empty text has no lines, and neither has an empty file.
  local own = cb.text
  local text
  if own == '' then
    text = table.concat(selected, '\n')
  elseif #selected == 0 then
    text = own
  else
    text = own .. '\n' .. table.concat(selected, '\n')
  end

  if attrs.raw then return pandoc.RawBlock(attrs.raw, text) end
  cb.text = text
  for _, name in ipairs({ 'include', 'startLine', 'endLine', 'start-line',
                          'end-line', 'dedent', 'encoding' }) do
    remove(attrs, name)
  end
  -- The source's numbers, when the file's lines are the block's first.
  if opts.startLine and own == '' and not attrs.startFrom then
    attrs.startFrom = tostring(opts.startLine)
  end
  return cb
end

------------------------------------------------------------------------
-- A div: the file as a document

-- The format to read a div's file with: the div's own; else the one the
-- file's extension names, if not markdown; else the main document's.
local function reader_format(format, include)
  if format then return format end
  local by_extension = pandoc.format.from_path(include)
  if by_extension and by_extension ~= 'markdown' then return by_extension end
  -- A libpandoc host names the main reader, with its extensions.
  local main = os.getenv('PANDOC_INPUT_FORMAT')
  if main and main ~= '' then return main end
  -- Stock pandoc does not: assume markdown, with the document's
  -- extensions when markdown has them all (it is then most likely
  -- markdown), else markdown's own.
  local known = {}
  for _, ext in ipairs(pandoc.format.all_extensions('markdown')) do known[ext] = true end
  local extensions = {}
  for _, ext in ipairs(PANDOC_READER_OPTIONS.extensions) do
    if not known[ext] then return 'markdown' end
    extensions[#extensions + 1] = ext
  end
  return { format = 'markdown', extensions = extensions }
end

-- The main document's reader options, but for standalone: the file is
-- read as a part of a document, so that a reader such as rst's does not
-- take its first heading for the title (which would then be dropped,
-- with the rest of the file's metadata).
local function part_options()
  local options = pandoc.ReaderOptions(PANDOC_READER_OPTIONS)
  options.standalone = false
  return options
end

local function shift_headings(blocks, shift)
  if shift == 0 then return blocks end
  return blocks:walk({
    Header = function(h)
      local level = h.level + shift
      if level < 1 then return pandoc.Para(h.content) end
      h.level = level
      return h
    end,
  })
end

-- What is put in front of the relative paths of a file included as
-- `include` by a file whose own prefix is `outer`: the directory parts,
-- outermost first, as rewriting at each level of nesting would give.
local function inner_prefix(outer, include)
  local dir = directory_of(include)
  if dir == '' then return outer end
  if outer == '' then return dir end
  return rebase_target(dir, outer)
end

-- A file's text with its tabs made spaces to the tab stop, as pandoc
-- makes the main document's. (A filter is not told of --preserve-tabs.)
-- Formats in which a tab has a meaning keep theirs, as pandoc has it.
local KEEP_TABS = { t2t = true, man = true, tsv = true }
local function expand_tabs(text, format)
  local stop = PANDOC_READER_OPTIONS.tab_stop
  local name = type(format) == 'table' and format.format or format:match('^[^+-]*')
  if stop < 1 or KEEP_TABS[name] or not text:find('\t', 1, true) then return text end
  return (text:gsub('([^\t\n]*)([\t\n]?)', function(before, sep)
    if sep == '\t' then return before .. (' '):rep(stop - utf8.len(before) % stop) end
  end))
end

-- A file's text read as a document of a format: its blocks, and the
-- names of the media its reader put in the media bag. They are told from
-- what the bag held by reading with the bag empty; what it held is then
-- put back, but for a name the reader has just used (as inserting it
-- would have replaced it). Returns nil when pandoc cannot read it, and
-- the bag is then as it was: pandoc's message can quote the file, so it
-- is not passed on.
local function read_as(text, format)
  local held = {}
  for name, mime, contents in pandoc.mediabag.items() do
    held[#held + 1] = { name, mime, contents }
  end
  if #held > 0 then pandoc.mediabag.empty() end
  local ok, doc = pcall(pandoc.read, expand_tabs(text, format), format, part_options())
  local media = {}
  if ok then
    for _, item in ipairs(pandoc.mediabag.list()) do media[item.path] = true end
  else
    -- a file that cannot be read brings nothing
    pandoc.mediabag.empty()
  end
  for _, item in ipairs(held) do
    if not media[item[1]] then pandoc.mediabag.insert(item[1], item[2], item[3]) end
  end
  if not ok then return nil end
  return { blocks = doc.blocks, media = media }
end

-- The document read from a file as a format, read once in a conversion
-- (as its text is). Returns false when pandoc cannot read it.
local function read_document(file, text, encoding, format, ctx)
  local documents = file_entry(file, ctx).documents
  local name = type(format) == 'table'
    and format.format .. '+' .. table.concat(format.extensions, '+') or format
  name = (encoding or '') .. '/' .. name
  if documents[name] == nil then documents[name] = read_as(text, format) or false end
  return documents[name]
end

-- The attributes a div's include reads, and consumes.
local DIV_ATTRIBUTES = { 'include', 'format', 'shift-heading-level-by', 'encoding' }

local expand -- function(blocks, ctx): the blocks with their includes done

local function include_div(div, ctx)
  local attrs = div.attributes
  local include = attrs.include
  local shift, reason = 0, nil
  local shift_text = attrs['shift-heading-level-by']
  if shift_text then
    shift = whole(shift_text, true)
    if not shift then
      reason = ('shift-heading-level-by="%s" is not a whole number'):format(shift_text)
    end
  end
  reason = reason or encoding_fault(attrs.encoding)
  local file
  if not reason then file, reason = locate(include, ctx) end
  if file and ctx.chain[file.key] then
    file, reason = nil, 'a cycle: the file is already being included'
  end
  local text
  if file then text, reason = read_text(file, attrs.encoding, ctx) end
  local doc
  if text then
    local format = reader_format(attrs.format, include)
    doc = read_document(file, text, attrs.encoding, format, ctx)
    if not doc then
      reason = ('pandoc cannot read it as "%s"'):format(
        type(format) == 'table' and format.format or format)
    else
      reason = again_fault(file, function()
        doc.size = doc.size or #pandoc.write(pandoc.Pandoc(doc.blocks), 'json')
        return doc.size
      end, ctx)
      if reason then doc = nil end
    end
  end
  if not doc then
    warn(include, ctx, reason)
    return nil
  end

  local chain = {}
  for key in pairs(ctx.chain) do chain[key] = true end
  chain[file.key] = true
  local inner = {
    -- (in messages with '/' on every system)
    dir = path.directory(file.open),
    name = WINDOWS and (file.open:gsub('\\', '/')) or file.open,
    depth = ctx.depth + 1, chain = chain, cwd = ctx.cwd,
    prefix = inner_prefix(ctx.prefix, include), media = doc.media,
    files = ctx.files, again = ctx.again,
  }
  -- The file's own content, its includes done and its relative paths
  -- rewritten in the one walk. (The walk makes new blocks: the document
  -- kept for the next include of the file is not changed.)
  local blocks = expand(doc.blocks, inner)
  blocks = shift_headings(blocks, shift)

  -- Appended to the div's own blocks, whose includes are this file's.
  local own = expand(div.content, ctx)
  own:extend(blocks)
  div.content = own
  for _, name in ipairs(DIV_ATTRIBUTES) do remove(attrs, name) end
  return div
end

------------------------------------------------------------------------
-- An image alone in its paragraph: a div around the paragraph

-- The paragraph becomes a div that holds it and includes the file, with
-- the attributes a div's include reads moved from the image to the
-- div: what holds an image cannot hold a document's blocks. Returns nil
-- when the include fails (the paragraph is then left as it was).
local function lone_image(para)
  local image = #para.content == 1 and para.content[1]
  if image and image.t == 'Image' and image.attributes.include then return image end
end

local function include_image(para, image, ctx)
  local bare = image:clone()
  local attributes = {}
  for _, name in ipairs(DIV_ATTRIBUTES) do
    attributes[name] = bare.attributes[name]
    remove(bare.attributes, name)
  end
  local holder = para:clone()
  holder.content = { bare }
  return include_div(pandoc.Div({ holder }, pandoc.Attr('', {}, attributes)), ctx)
end

------------------------------------------------------------------------
-- The walk

-- Top down, so that included content, already done, is not walked
-- again. A div's own blocks are walked like any others: by include_div
-- when its include succeeds, by the walk going on into the div when it
-- fails.
--
-- In an included file the same walk rewrites the relative paths of the
-- file's own content, so that they name the same files from the main
-- document's directory: an image's, a link's, and the include of an
-- element whose include failed. Content the file includes in turn is not
-- reached (it was rewritten when it was included, with its own prefix),
-- so an image naming media that the file's own reader put in the media
-- bag (a notebook's output: no file) is told from any other by its name
-- alone.
local function include_filter(ctx)
  local prefix = ctx.prefix
  -- An element whose include failed: as it was, but for its path.
  local function failed(el)
    if prefix == '' then return nil end
    for i, attribute in ipairs(el.attributes) do
      if attribute[1] == 'include' then
        el.attributes[i] = { 'include', rebase_target(attribute[2], prefix) }
      end
    end
    return el
  end
  local filter = {
    traverse = 'topdown',
    CodeBlock = function(cb)
      if cb.attributes.include then return include_code(cb, ctx) or failed(cb) end
    end,
    Div = function(div)
      if div.attributes.include then
        local done = include_div(div, ctx)
        if done then return done, false end
        return failed(div)
      end
    end,
  }
  local function paragraph(para)
    local image = lone_image(para)
    if not image then return nil end
    local done = include_image(para, image, ctx)
    if done then return done, false end
    if prefix == '' then return nil end
    para.content = { failed(image) }
    return para
  end
  filter.Para = paragraph
  filter.Plain = paragraph
  if prefix ~= '' then
    filter.Image = function(image)
      if ctx.media[image.src] then return nil end
      image.src = rebase_target(image.src, prefix)
      return image
    end
    filter.Link = function(link)
      link.target = rebase_target(link.target, prefix)
      return link
    end
  end
  return filter
end

expand = function(blocks, ctx)
  return blocks:walk(include_filter(ctx))
end

return {
  {
    Pandoc = function(doc)
      return doc:walk(include_filter(main_context()))
    end,
  },
}
