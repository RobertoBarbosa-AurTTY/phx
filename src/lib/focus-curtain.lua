-- Focus mode inside the Neovim that phx opens: a fogged window over everything, keys discarded.
-- phx drives it through `--remote-expr` (see lib/nvim.ts).
local ns = vim.api.nvim_create_namespace("phx_lock")
local buf, win, reason

local function draw()
  local w, h = vim.o.columns, vim.o.lines
  local lines = {}
  for i = 1, h do
    lines[i] = string.rep("░", w)
  end
  local msg = " modo foco: " .. reason .. " "
  local len = vim.fn.strdisplaywidth(msg)
  if len <= w then
    local left = math.floor((w - len) / 2)
    lines[math.floor(h / 2) + 1] = string.rep("░", left) .. msg .. string.rep("░", w - len - left)
  end
  if not (buf and vim.api.nvim_buf_is_valid(buf)) then
    buf = vim.api.nvim_create_buf(false, true)
  end
  vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  local cfg = { relative = "editor", row = 0, col = 0, width = w, height = h, style = "minimal", zindex = 250, focusable = false }
  if win and vim.api.nvim_win_is_valid(win) then
    vim.api.nvim_win_set_config(win, cfg)
  else
    win = vim.api.nvim_open_win(buf, false, cfg)
  end
  vim.cmd("redraw!")
end

function _G.phx_lock(why)
  reason = why
  draw()
  vim.on_key(function()
    return ""
  end, ns)
  return 1
end

function _G.phx_unlock()
  vim.on_key(nil, ns)
  if win and vim.api.nvim_win_is_valid(win) then
    vim.api.nvim_win_close(win, true)
  end
  win = nil
  vim.cmd("redraw!")
  return 1
end

vim.api.nvim_create_autocmd("VimResized", {
  callback = function()
    if win then
      draw()
    end
  end,
})
