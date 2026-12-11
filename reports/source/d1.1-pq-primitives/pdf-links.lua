-- Export experiment links to GitHub while preserving relative Markdown links.
function Link(link)
  if not FORMAT:match("latex") then
    return nil
  end
  local path = link.target:match("^%.%./%.%./%.%./(experiments.*)$")
  if not path then
    return nil
  end
  local kind = path:match("%.md[ #]?.*$") and "blob" or "tree"
  link.target = "https://github.com/input-output-hk/cardano-pq-explorations/"
    .. kind .. "/main/" .. path
  return link
end
