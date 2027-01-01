-- What is included again is bounded (SPEC.md, "A file included again"), so
-- that a few lines cannot ask for any amount of memory and time.

local run = require("sh").run

local cwd = pandoc.system.get_working_directory()
local FILTER = pandoc.path.join({ cwd, "panclude.lua" })
local REASON = ": too much is included again"

-- The output of a document and its files through the filter, and how many
-- includes were refused.
local function convert(files)
  local out, refused
  pandoc.system.with_temporary_directory("panclude-again", function(dir)
    for name, text in pairs(files) do
      local f = assert(io.open(pandoc.path.join({ dir, name }), "wb"))
      f:write(text)
      f:close()
    end
    local err
    out, err = run(dir, ('pandoc doc.md -f commonmark_x -L "%s" -t html'):format(FILTER))
    local _, all = err:gsub("cannot include", "")
    _, refused = err:gsub(REASON, "")
    assert(all == refused, "refused for another reason:\n" .. err:sub(1, 500))
  end)
  return out, refused
end

local function div(name) return ("::: {include=%s}\n:::\n\n"):format(name) end

describe("a file included again", function()
  it("stops where files that each include the next twice would double on", function()
    local files = { ["30.md"] = "x\n" }
    for i = 0, 29 do
      files[i == 0 and "doc.md" or i .. ".md"] = div(i + 1 .. ".md"):rep(2)
    end
    local out, refused = convert(files)
    assert(refused > 0, "nothing was refused")
    assert(#out < 10000000, #out .. " bytes")
  end)

  it("stops one file many times, as a document and as text", function()
    local out, refused = convert({ ["doc.md"] = div("a.md"):rep(400), ["a.md"] = ("a *b* "):rep(5000) })
    assert(refused > 300 and refused < 400, refused .. " refused")
    assert(#out < 10000000, #out .. " bytes")
    out, refused = convert({
      ["doc.md"] = ("``` {include=a.txt}\n```\n\n"):rep(2000),
      ["a.txt"] = ("a line of text\n"):rep(4000),
    })
    assert(refused > 1000 and refused < 2000, refused .. " refused")
    assert(#out < 25000000, #out .. " bytes")
  end)

  it("lets a document take many pieces of one large file", function()
    local pieces = {}
    for i = 1, 100 do
      pieces[i] = ("``` {include=a.py startLine=%d endLine=%d}\n```\n\n"):format(i * 100, i * 100 + 50)
    end
    local _, refused = convert({
      ["doc.md"] = table.concat(pieces),
      ["a.py"] = ("a line of a program\n"):rep(100000),
    })
    assert(refused == 0, refused .. " refused")
  end)
end)
