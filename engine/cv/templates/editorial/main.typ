#import "../common.typ": *
#import "../tokens.typ": margin, scale, space, accent, muted, body-font, semibold-font, leading
#import "../probes.typ": layout-bounds

#let section-title(name) = block(sticky: true, spacing: space.md)[
  #cv-probe("section-head", id: name)
  #grid(
    columns: (auto, 1fr),
    column-gutter: space.sm,
    align: horizon,
    [#text(size: scale.sm, font: semibold-font, fill: accent, tracking: 0.12em)[#smallcaps(name)]],
    [#line(length: 100%, stroke: 0.4pt + accent.lighten(40%))],
  )
]

#set page(
  paper: "a4",
  margin: (x: margin.x, y: margin.y),
  fill: white,
)
#set text(font: body-font, size: scale.base, fill: black, hyphenate: false)
#set par(justify: false, spacing: space.md, leading: leading * scale.base)

#layout-bounds()

#grid(
  columns: (3pt, 1fr),
  column-gutter: space.sm,
  align: horizon,
  block(height: 40pt, fill: accent),
  [
    #cv-probe("name", id: data.person.name)
    #text(size: scale.xl, font: semibold-font, tracking: -0.01em)[#data.person.name]
    #v(2pt)
    #text(size: scale.md, fill: muted)[#data.person.headline]
    #v(2pt)
    #text(size: scale.sm, fill: muted)[#contact-line()]
    #v(space.xs)
    #line(length: 100%, stroke: 0.75pt + accent)
  ],
)

#v(space.lg)

#cv-body(section-title)
