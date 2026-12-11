-- Add horizontal separators between body rows while retaining Pandoc's
-- table layout and citation rendering. Markdown uses the viewer's styling.
local layouts = {
  ["tbl-header-components"] = {0.40, 0.16, 0.44},
  ["tbl-header-growth"] = {0.38, 0.12, 0.11, 0.20, 0.19},
  ["tbl-certificate-storage"] = {0.27, 0.19, 0.27, 0.27},
  ["tbl-witness-capacity"] = {0.32, 0.20, 0.32},
  ["tbl-devnet-diffusion"] = {0.06, 0.17, 0.23, 0.26, 0.28},
}
local numbers = {}
local table_count = 0

-- One hidden comment before a Markdown table supplies its stable identifier.
local function label_tables(blocks)
  local result = pandoc.List()
  local pending
  for _, block in ipairs(blocks) do
    local id = block.t == "RawBlock" and block.format == "html"
      and block.text:match("^<!%-%- table:%s*([%w_-]+)%s*%-%->%s*$")
    if pending then
      if block.t ~= "Table" then
        error("Table label " .. pending .. " must immediately precede a table")
      end
      if numbers[pending] then error("Duplicate table label " .. pending) end
      table_count = table_count + 1
      numbers[pending] = table_count
      block.identifier = pending
      block.attributes["data-layout"] = pending
      pending = nil
    end
    if id then
      pending = id
    else
      result:insert(block)
    end
  end
  if pending then
    error("Table label " .. pending .. " has no following table")
  end
  return result
end

local function format_table(tbl)
  local id = tbl.identifier
  local number = numbers[id]
  if number and #tbl.caption.long == 0 then
    error("Missing caption for " .. id)
  end
  if not FORMAT:match("latex") then
    if number then
      local caption = tbl.caption.long
      caption[1].content:insert(1, pandoc.Strong({pandoc.Str("Table " .. number .. ":")}))
      caption[1].content:insert(2, pandoc.Space())
      tbl.caption.long = caption
      if FORMAT == "gfm" then
        tbl.caption.long = {}
        return {pandoc.RawBlock("html", '<a id="' .. id .. '"></a>'),
          pandoc.Para(caption[1].content), tbl}
      end
    end
    return tbl
  end
  local rows = 0
  for _, section in ipairs(tbl.bodies) do
    rows = rows + #section.head + #section.body
  end
  local caption_tex = ""
  if rows <= 12 and number then
    caption_tex = "\\captionof{table}{"
      .. pandoc.write(pandoc.Pandoc(tbl.caption.long), "latex"):gsub("%s+$", "")
      .. "}\\label{" .. id .. "}\n"
    tbl.caption.long = {}
    tbl.identifier = ""
  end
  local natural_columns
  local layout = tbl.attributes["data-layout"]
  local widths = layouts[layout]
  if widths and #widths ~= #tbl.colspecs then
    error("Column count does not match layout for " .. layout)
  end
  if widths then
    -- Give descriptions more room; short cells still use their natural width.
    local n = #tbl.colspecs
    local function wrap_rows(rows)
      for _, row in ipairs(rows) do
        for i, cell in ipairs(row.cells) do
          local width = string.format(
            "\\dimexpr%.4f\\textwidth-%.4f\\tabcolsep\\relax",
            widths[i], widths[i] * 2 * (n - 1))
          local align = tbl.colspecs[i][1] == pandoc.AlignRight
            and "\\raggedleft" or "\\raggedright"
          cell.contents:insert(1, pandoc.RawBlock("latex",
            "\\begin{varwidth}[t]{" .. width .. "}" .. align))
          cell.contents:insert(pandoc.RawBlock("latex", "\\end{varwidth}"))
        end
      end
    end
    wrap_rows(tbl.head.rows)
    for _, body in ipairs(tbl.bodies) do
      wrap_rows(body.head)
      wrap_rows(body.body)
    end
    wrap_rows(tbl.foot.rows)
    natural_columns = ""
    for i, spec in ipairs(tbl.colspecs) do
      natural_columns = natural_columns
        .. (spec[1] == pandoc.AlignRight and "r" or "l")
      tbl.colspecs[i] = {spec[1]}
    end
  end
  local latex = pandoc.write(pandoc.Pandoc({tbl}), "latex")
  if natural_columns then
    latex = latex:gsub("(\\begin{longtable}%[%]){.-@{}}",
      "%1{@{}" .. natural_columns .. "@{}}", 1)
  end
  local start = latex:find("\\endlastfoot", 1, true)
  local finish = latex:find("\\end{longtable}", 1, true)
  if not start or not finish then
    error("Unexpected Pandoc LaTeX table layout")
  end
  start = start + #"\\endlastfoot"
  local body = latex:sub(start, finish - 1)
  -- Leave the final row to the table's existing bottom rule.
  body = body:gsub("\\\\\n(%s*%S)", "\\\\\n\\midrule\n%1")
  latex = latex:sub(1, start - 1) .. body .. latex:sub(finish)
  -- Keep short tables and their captions on one page without floating them
  -- away from the surrounding discussion. Longer tables may still split.
  if rows <= 12 then
    latex = latex:gsub("\\begin{longtable}%[%]", "\\begin{tabular}", 1)
    latex = latex:gsub("\\endhead%s*\\bottomrule\\noalign{}%s*\\endlastfoot", "", 1)
    latex = latex:gsub("\\end{longtable}", "\\bottomrule\n\\end{tabular}", 1)
    latex = "\\par\\addvspace{\\medskipamount}\\noindent\n"
      .. "\\begin{minipage}{\\linewidth}\\centering\n" .. caption_tex .. latex
      .. "\n\\end{minipage}\\par\\addvspace{\\medskipamount}"
  end
  return pandoc.RawBlock("latex", latex)
end

local function table_reference(link)
  local id = link.target:match("^#(tbl[%w_-]+)$")
  if id and pandoc.utils.stringify(link.content) == "Table" then
    if not numbers[id] then error("Unknown table reference " .. id) end
    if FORMAT:match("latex") then
      return pandoc.RawInline("latex", "Table~\\ref{" .. id .. "}")
    end
    link.content = {pandoc.Str("Table " .. numbers[id])}
    return link
  end
end

local function style_html(meta)
  if FORMAT:match("html") then
    local includes = meta["header-includes"] or pandoc.MetaList({})
    includes:insert(pandoc.MetaBlocks({pandoc.RawBlock("html",
      "<style>tbody tr + tr { border-top: 1px solid #bbb; }"
      .. " th, td { padding: 0.5em 0.6em; }</style>")}))
    meta["header-includes"] = includes
  end
  return meta
end

-- Resolve labels before rendering tables, regardless of AST walk order.
return {
  {Blocks = label_tables},
  {Table = format_table, Link = table_reference, Meta = style_html},
}
