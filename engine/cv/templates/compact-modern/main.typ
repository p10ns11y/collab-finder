#import "../common.typ": *
#import "tokens.typ": margin, scale, space, accent, muted, body-font, semibold-font, leading
#import "../probes.typ": layout-bounds

#let section-title(name) = block(spacing: space.sm)[
  #cv-probe("section-head", id: name)
  #text(size: scale.xs, font: semibold-font, fill: accent, tracking: 0.14em)[#smallcaps(name)]
  #v(2pt)
  #line(length: 100%, stroke: 0.25pt + muted.lighten(30%))
]

#set page(
  paper: "a4",
  margin: (x: margin.x, y: margin.y),
  fill: white,
)
#set text(font: body-font, size: scale.base, fill: black, hyphenate: false)
#set par(justify: false, spacing: space.xs, leading: leading * scale.base)
#set list(indent: 8pt, spacing: space.xs)

#layout-bounds()

#cv-probe("name", id: data.person.name)
#text(size: scale.xl, font: semibold-font)[#data.person.name]
#v(2pt)
#text(size: scale.md, fill: muted)[#data.person.headline]
#v(space.xs)
#text(size: scale.sm, fill: muted)[#contact-line()]
#v(space.xs)
#line(length: 100%, stroke: 0.5pt + accent.lighten(55%))
#v(space.sm)

#cv-body(section-title)
