-- The names of the media in pandoc's media bag, as a code block at the document's end.
function Pandoc(doc)
  local names = {}
  for _, item in ipairs(pandoc.mediabag.list()) do names[#names + 1] = item.path end
  table.sort(names)
  doc.blocks:insert(pandoc.CodeBlock(table.concat(names, '\n'), pandoc.Attr('', { 'media-bag' })))
  return doc
end
