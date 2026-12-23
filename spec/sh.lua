-- spec/sh.lua — run a command for the specs, through the system's shell
-- (sh, or cmd on Windows).

local M = {}

local WINDOWS = pandoc.path.separator == "\\"

-- One argument, quoted for the shell. (cmd has no quoting that keeps a
-- `"` or a `%`: no argument here has one.)
function M.quote(s)
  if WINDOWS then
    assert(not s:find('["%%]'), "cannot quote for cmd: " .. s)
    return '"' .. s .. '"'
  end
  return "'" .. s:gsub("'", "'\\''") .. "'"
end

-- Run `command` in the directory `dir` with the variables `env` (a list of
-- {name, value}); return its stdout, its stderr (line endings as "\n")
-- and its exit status.
function M.run(dir, command, env)
  local set = {}
  for _, e in ipairs(env or {}) do
    if WINDOWS then
      assert(not e[2]:find('["%%]'), "cannot quote for cmd: " .. e[2])
      set[#set + 1] = 'set "' .. e[1] .. "=" .. e[2] .. '"&& '
    else
      set[#set + 1] = e[1] .. "=" .. M.quote(e[2]) .. " "
    end
  end
  return pandoc.system.with_temporary_directory("panclude-sh", function(tmp)
    local err_path = pandoc.path.join({ tmp, "stderr" })
    local out, status
    pandoc.system.with_working_directory(dir, function()
      local p = assert(io.popen(table.concat(set) .. command .. " 2>" .. M.quote(err_path), "r"))
      out = p:read("a")
      local _
      _, _, status = p:close()
    end)
    local f = io.open(err_path, "rb")
    local err = f and f:read("a") or ""
    if f then f:close() end
    return out, (err:gsub("\r\n", "\n")), status
  end)
end

return M
