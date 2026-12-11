-- Format the prototype overview and rotate wide tables in PDF only.
-- Keep layout markup out of the Markdown source.
local function has_column(block, count, column, heading)
  return block.t == "Table" and #block.colspecs == count
    and block.head.rows[1] ~= nil
    and pandoc.utils.stringify(block.head.rows[1].cells[column].contents) == heading
end

local function is_prototype_overview(block)
  return has_column(block, 4, 1, "Prototype area")
end

local function format_prototype_overview(block)
  -- Explicit widths survive Markdown formatters that pad separator rows.
  local widths = {0.17, 0.35, 0.30, 0.18}
  for column, width in ipairs(widths) do
    block.colspecs[column] = {pandoc.AlignLeft, width}
  end
  -- Put each experiment link on its own line.
  for _, body in ipairs(block.bodies) do
    for _, row in ipairs(body.body) do
      local links = pandoc.List()
      pandoc.walk_block(pandoc.Div(row.cells[3].contents), {
        Link = function(link)
          if #links > 0 then
            links:insert(pandoc.LineBreak())
          end
          links:insert(link)
        end
      })
      row.cells[3].contents = {pandoc.Plain(links)}
    end
  end
  return block
end

function Blocks(blocks)
  if not FORMAT:match("latex") then
    return nil
  end

  local result = pandoc.List()
  local i = 1
  while i <= #blocks do
    local block = blocks[i]
    if block.t == "Table" then
      block = pandoc.walk_block(block, {
        Inlines = function(inlines)
          for j = 2, #inlines - 1 do
            if inlines[j].t == "Space"
                and inlines[j - 1].t == "Str" and inlines[j - 1].text:match("^%(%d+$")
                and inlines[j + 1].t == "Str" and inlines[j + 1].text:match("^threads?%)") then
              inlines[j] = pandoc.RawInline("latex", "~")
            end
          end
          return inlines
        end
      })
    end
    if is_prototype_overview(block) then
      result:insert(pandoc.RawBlock("latex",
        "\\noindent\\begin{minipage}{\\linewidth}\\small\\renewcommand{\\arraystretch}{1.15}\\hypersetup{urlcolor=IOInfrared}"))
      result:insert(format_prototype_overview(block))
      result:insert(pandoc.RawBlock("latex", "\\end{minipage}\\par"))
    elseif has_column(block, 9, 4, "NIST security category") then
      local widths = {0.23, 0.13, 0.11, 0.09, 0.11, 0.09, 0.08, 0.08, 0.08}
      for column, width in ipairs(widths) do
        block.colspecs[column] = {block.colspecs[column][1], width}
      end
      result:insert(pandoc.RawBlock("latex",
        "\\begin{landscape}\\setlength{\\LTcapwidth}{\\linewidth}\\renewcommand{\\arraystretch}{1.15}"))
      result:insert(block)
      if blocks[i + 1] and blocks[i + 1].t == "Para" then
        i = i + 1
        result:insert(blocks[i])
      end
      result:insert(pandoc.RawBlock("latex", "\\end{landscape}"))
    elseif has_column(block, 4, 2, "KES signature (Byte)") then
      -- Allow room for both warm and subtree-building signing times.
      local widths = {0.46, 0.18, 0.23, 0.13}
      for column, width in ipairs(widths) do
        block.colspecs[column] = {block.colspecs[column][1], width}
      end
      result:insert(block)
    elseif has_column(block, 8, 1, "Aggregation scheme") then
      local widths = {0.17, 0.13, 0.095, 0.15, 0.12, 0.15, 0.075, 0.11}
      for column, width in ipairs(widths) do
        block.colspecs[column] = {block.colspecs[column][1], width}
      end
      result:insert(pandoc.RawBlock("latex",
        "\\begingroup\\footnotesize\\setlength{\\LTcapwidth}{\\linewidth}\\renewcommand{\\arraystretch}{1.15}"))
      result:insert(block)
      result:insert(pandoc.RawBlock("latex", "\\endgroup"))
    elseif block.t == "Table" and #block.colspecs >= 9 then
      result:insert(pandoc.RawBlock("latex",
        "\\begin{landscape}\\setlength{\\LTcapwidth}{\\linewidth}"))
      result:insert(block)
      -- The paragraph immediately after a wide table is its explanatory note.
      if blocks[i + 1] and blocks[i + 1].t == "Para" then
        i = i + 1
        result:insert(blocks[i])
      end
      result:insert(pandoc.RawBlock("latex", "\\end{landscape}"))
    else
      result:insert(block)
    end
    i = i + 1
  end
  return result
end
