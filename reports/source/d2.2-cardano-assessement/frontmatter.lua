-- Keep the abstract in the Markdown source, but place it before the PDF's
-- contents through the LaTeX template.
function Pandoc(doc)
  if not FORMAT:match("latex") then return doc end
  local first = doc.blocks[1]
  if not first or first.t ~= "Header" or first.level ~= 1
      or first.identifier ~= "abstract" then
    error("Expected the report to begin with the Abstract heading")
  end
  local abstract = pandoc.List()
  local body = pandoc.List()
  local in_abstract = true
  for i, block in ipairs(doc.blocks) do
    if i > 1 and block.t == "Header" and block.level == 1 then
      in_abstract = false
    end
    if in_abstract then
      -- The template renders the centred heading separately.
      if i > 1 then abstract:insert(block) end
    else
      body:insert(block)
    end
  end
  doc.meta["report-abstract"] = pandoc.MetaBlocks(abstract)
  doc.blocks = body
  return doc
end
