-- Select the vector PDF for LaTeX and fix paths in build/report.md.
-- HTML embeds the source SVG directly from the report directory.
function Image(image)
  if image.src == "figures/block-structure.svg"
    or image.src == "figures/mainnet-adoption.svg"
    or image.src == "figures/praos-body-diffusion.svg" then
    if FORMAT:match("latex") then
      image.src = "build/" .. image.src:gsub("%.svg$", ".pdf")
    elseif FORMAT == "gfm" or FORMAT:match("html") then
      -- Use the SVG's natural width. GFM emits width="640" for pixel
      -- dimensions, rather than inline CSS that hosts may strip.
      local file = assert(io.open(image.src, "r"))
      local svg = file:read("*a")
      file:close()
      local width = assert(svg:match('<svg[^>]-width="(%d+)"'))
      image.attributes.width = width .. "px"
      if FORMAT == "gfm" then
        image.src = "../" .. image.src
      end
    end
  end
  return image
end
