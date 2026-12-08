-- A file is read once in a conversion, however many elements include it.
-- A shim counts the times the filter opens each file, runs panclude in
-- the same Lua state, and writes the counts to standard error at the
-- document's end. Each pandoc run is one conversion: nothing is kept
-- from one to the next.

local cwd = pandoc.system.get_working_directory()
local FILTER = pandoc.path.join({ cwd, "panclude.lua" })

local function read(file)
  local f = io.open(file, "rb")
  if not f then return nil end
  local s = f:read("a")
  f:close()
  return s
end

local function write(file, s)
  local f = assert(io.open(file, "wb"))
  f:write(s)
  f:close()
end

-- Run pandoc in a directory; return stdout and stderr.
local function run(dir, args)
  local err_path = os.tmpname()
  local p = assert(io.popen("cd '" .. dir .. "' && pandoc " .. args .. " 2>" .. err_path, "r"))
  local out = p:read("a")
  p:close()
  local err = read(err_path) or ""
  os.remove(err_path)
  return out, err
end

local function has(s, sub)
  if not s:find(sub, 1, true) then
    error(("expected to find %q in:\n%s"):format(sub, s), 2)
  end
end

local SHIM = ([[
local opened = {}
local open = io.open
io.open = function(name, ...)
  opened[name] = (opened[name] or 0) + 1
  return open(name, ...)
end
local filters = dofile(%q)
filters[#filters + 1] = {
  Pandoc = function()
    local names = {}
    for name in pairs(opened) do names[#names + 1] = name end
    table.sort(names)
    for _, name in ipairs(names) do
      io.stderr:write(("opened %%s: %%d\n"):format(name, opened[name]))
    end
  end,
}
return filters
]]):format(FILTER)

local DOC = [[
::: {include="part.md"}
:::

::: {include="part.md" shift-heading-level-by=1}
:::

::: {include="part.md" format="commonmark"}
:::

![](#x){include="part.md"}

```{include="part.md" startLine=1 endLine=1}
```

```{include="part.md" startLine=3}
```

```{include="missing.txt"}
```

```{include="missing.txt"}
```

::: {include="sub/inner.md"}
:::
]]

describe("a file in one conversion", function()
  it("is opened once, as text and as a document of any format, and so is one that is not there", function()
    pandoc.system.with_temporary_directory("panclude-once", function(dir)
      pandoc.system.make_directory(pandoc.path.join({ dir, "sub" }), true)
      write(pandoc.path.join({ dir, "doc.md" }), DOC)
      write(pandoc.path.join({ dir, "part.md" }), "# A heading\n\nA part.\n")
      -- an included file's own include of a file already read
      write(pandoc.path.join({ dir, "sub", "inner.md" }), '```{include="../part.md"}\n```\n')
      local shim = pandoc.path.join({ dir, "shim.lua" })
      write(shim, SHIM)
      local out, err = run(dir, "doc.md -L shim.lua -t html")
      has(err, "opened part.md: 1\n")
      has(err, "opened missing.txt: 1\n")
      has(err, "opened sub/inner.md: 1\n")
      -- each include is still its own, and the failures each warn
      has(out, '<h1 id="a-heading">A heading</h1>')
      has(out, '<h2 id="a-heading">A heading</h2>')
      has(out, "<code>A part.</code>")
      local _, warnings = err:gsub('cannot include "missing.txt"', "")
      assert(warnings == 2, "expected two warnings for missing.txt, got " .. warnings)
    end)
  end)
end)
