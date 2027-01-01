#import "tokens.typ": margin, page-width, page-height

#let content-left = margin.x
#let content-right = page-width - margin.x
#let content-top = margin.y
#let content-bottom = page-height - margin.y
#let column-width = content-right - content-left

#let cv-probe(kind, id: "", extra: (:)) = [
  #hide[
    #context {
      let loc = here()
      let pos = loc.position()
      let pg = counter(page).at(loc).first()
      [#metadata((
        kind: kind,
        id: id,
        page: pg,
        x-pt: pos.x.to-absolute().pt(),
        y-pt: pos.y.to-absolute().pt(),
        ..extra,
      ))<cv-probe>]
    }
  ]
]

#let layout-bounds() = context {
  let one = measure(width: column-width)[Agjpqy].height
  let two = measure(width: column-width)[Agjpqy\ Agjpqy].height
  cv-probe(
    "layout-bounds",
    extra: (
      content-left-mm: 15,
      content-right-mm: 195,
      content-top-mm: 17,
      content-bottom-mm: 280,
      column-width-mm: 180,
      page-width-mm: 210,
      page-height-mm: 297,
      line-pitch-pt: (two - one).pt(),
      line-box-pt: one.pt(),
    ),
  )
}

#let box-width-probe(label, width) = [
  #hide[
    #context {
      let loc = here()
      [#metadata((
        kind: "box-width",
        id: label,
        page: counter(page).at(loc).first(),
        width-pt: width.to-absolute().pt(),
      ))<cv-probe>]
    }
  ]
]

#let doc-end-probe(pages) = cv-probe("doc-end", extra: (pages: pages))

#let para-span(id, body) = {
  cv-probe("para-start", id: id)
  body
  // A bare block probe is pulled onto the next block. box() keeps the end on this paragraph.
  box(cv-probe("para-end", id: id))
}
