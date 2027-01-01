#import "../common.typ": *
#import "../tokens.typ": margin, scale, space, accent, muted, body-font, semibold-font, leading
#import "../probes.typ": layout-bounds

#let section-title(name) = block(sticky: true, spacing: space.md)[
  #cv-probe("section-head", id: name)
  #text(size: scale.sm, fill: accent, tracking: 0.08em)[#smallcaps(name)]
  #v(space.xs)
  #line(length: 100%, stroke: 0.35pt + accent.lighten(50%))
]

#set page(
  paper: "a4",
  margin: (x: margin.x, y: margin.y),
  fill: white,
)
#set text(font: body-font, size: scale.base, fill: black, hyphenate: false)
#set par(justify: false, spacing: space.sm, leading: leading * scale.base)

#layout-bounds()

#align(center)[
  #cv-probe("name", id: data.person.name)
  #text(size: scale.xl, font: semibold-font)[#data.person.name]
  #v(space.xs)
  #text(size: scale.md, fill: muted)[#data.person.headline]
  #v(space.sm)
  #text(size: scale.sm, fill: muted)[#contact-line()]
]

#v(space.md)

#cv-body(section-title)
