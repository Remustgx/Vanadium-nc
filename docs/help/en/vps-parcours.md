<!-- words: vps template dimensions facing rect circ pocket contour slot drill grid bolt circle engrave import stepover helix plunge peck tabs climb conventional step depth reference -->
# VPS: the 10 templates, dimension by dimension

A **template** writes the program for you: you fill in the dimensions on the left, the drawing shows the result on the right. The buttons and the steps are in [VPS](ecran-vps.md).

## Which template to pick

| I want to… | Template |
|---|---|
| Make the top flat | [FACING](vps-parcours.md#facing) |
| Hollow out a rectangle | [RECT POCKET](vps-parcours.md#rect-pocket) |
| Hollow out a circle | [CIRC POCKET](vps-parcours.md#circ-pocket) |
| Follow the edge of a rectangle | [RECT CONTOUR](vps-parcours.md#rect-contour) |
| Follow the edge of a circle | [CIRC CONTOUR](vps-parcours.md#circ-contour) |
| Cut a straight slot | [SLOT](vps-parcours.md#slot) |
| Drill holes in rows | [DRILL GRID](vps-parcours.md#drill-grid) |
| Drill holes on a circle | [BOLT CIRCLE](vps-parcours.md#bolt-circle) |
| Write a text, a number | [ENGRAVE](vps-parcours.md#engrave) |
| Machine my own drawing | [IMPORT DXF/SVG](vps-parcours.md#import-dxfsvg) |

## Three dimensions you will often see

![X Y reference, stepover and corner radius](../img/en-cotes.png)

1. **X Y reference**: which point of the shape sits on X and Y. Nine choices: corners, middles, center. Zero on the corner of the part: pick the corner. Zero at the center: pick the center.
2. **Stepover**: how far the tool shifts at each pass, in % of its diameter. Small = longer and gentler. Large = faster and harder on the tool. From 10 to 95 %; 85 % at most for pockets and SPIRAL; 50 % at most for the POCKET of an imported drawing.
3. **Corner radius**: the rounding of the corners, 0 = sharp. A round cutter never makes an inside corner smaller than its own radius.

## FACING

![Facing](../img/en-vps-facing.png)

Removes a layer over the whole top. The tool goes a little past the edges: keep the clamps clear.

- **Length (X)**, **Width (Y)**: the area to cover.
- **Toolpath**: **ZIGZAG X** or **ZIGZAG Y** (back and forth, the fastest), **ONE WAY** (always cuts towards X+, comes back in the air), **SPIRAL** (from the outside to the center, always in the same cutting direction).

## RECT POCKET

![Rectangular pocket](../img/en-vps-rectpocket.png)

Clears a rectangle, from the center to the walls.

- **Length (X)**, **Width (Y)**: the finished size of the pocket. The tool diameter is already taken into account.
- **Corner radius** and **Stepover**: see above.
- ⚠ The tool **plunges straight down at the center**: it needs a center-cutting end mill.

## CIRC POCKET

![Circular pocket](../img/en-vps-circpocket.png)

Clears a circle, from the center to the wall.

- **Center X**, **Center Y**, **Diameter**: the finished size.
- **Entry**: **HELIX** goes down while turning, gentler; **PLUNGE** goes straight down and needs a center-cutting end mill.

## RECT CONTOUR

![Rectangle contour](../img/en-vps-rectcontour.png)

Follows the edge of a rectangle, without clearing the inside.

![The side of the tool, and the lead-in arc](../img/en-cotes-outil.png)

- **Tool**: **OUTSIDE** = the dimension is the part that remains. **INSIDE** = the dimension is the opening. **ON LINE** = the tool center follows the line.
- **Lead in / out (arc)**: **ON** enters and leaves in a curve, with no mark on the part. **OFF** plunges on the contour. Not there for ON LINE.
- **Arc radius**: 0 = the tool radius. It gets smaller by itself when there is no room.

⚠ No tabs here: if you cut the full thickness, the part comes loose at the end. Leave a thin floor, glue the part down, or go through IMPORT DXF/SVG, which has tabs.

## CIRC CONTOUR

![Circle contour](../img/en-vps-circcontour.png)

Like RECT CONTOUR, around a circle: **Center X**, **Center Y**, **Diameter**, then the same **Tool** choice and the same lead-in arc. The same care applies to the part coming loose.

## SLOT

![Slot](../img/en-vps-slot.png)

A straight slot from point A to point B.

- **Point A** and **Point B**: the tool center at the start and at the end. The slot goes past each point by one tool radius.
- **Width**: always the tool diameter. Wider? Use RECT POCKET.
- The tool cuts over its full width: lower the feed or the Z step-down.

## DRILL GRID

![Grid of holes](../img/en-vps-drillgrid.png)

Holes in rows and columns.

- **X Y reference**: here, a point of the grid of hole **centers**.
- **Holes in X**, **Holes in Y**: how many. **Spacing in X**, **Spacing in Y**: the distance from center to center.

![Drill in one go, by pecks, or while turning](../img/en-vps-trous.png)

- **Drilling** **SIMPLE**: one go, shallow holes.
- **PECK**: comes back up between two pecks to clear the chips. The size of a peck is **Peck (per stroke)**.
- **HELIX**: an end mill turns to make a hole **larger than itself**. Give the **Hole Ø** and the **Depth per turn**.
- **Finishing pass** (HELIX): **ON** leaves the **Stock (radius)**, then removes it in one turn at the bottom, at the **Finishing feed**.

## BOLT CIRCLE

![Bolt circle](../img/en-vps-boltcircle.png)

Holes evenly spread on a circle, as on a flange.

- **Circle diameter**: the one through the **centers** of the holes, not the size of the holes.
- **Number of holes** and **Angle of 1st hole**: 0° = right (X+), 90° = up (Y+). The others follow counterclockwise.
- **Drilling**: same as DRILL GRID.

## ENGRAVE

![Engraving](../img/en-vps-engrave.png)

A text in single-line letters.

- **Engrave**: **TEXT**, or **SERIAL NO.** (a number that goes up at each engraving).
- **Number of digits**, **Next number**: for SERIAL NO.
- **Letter height** and **Angle**: the text turns around the X Y point.
- ⚠ **Total depth**: the engraving is done in **a single pass**. Use a small value, for example 0.2 mm.
- No accents and no parentheses. Details: [G47](g47.md).

## IMPORT DXF/SVG

![Importing a drawing](../img/en-vps-import.png)

### 1. Open and check the size

**OPEN FILE…**, then look at **Size**. If it is wrong, change **Drawing units**. A DXF text is ignored: convert it to outlines in your drawing software.

### 2. Give each contour a role

VANADIUM suggests the roles; the color of the drawing shows them. Under **CONTOURS**, **+** opens a group. **Whole group:** changes them all at once, or change a single contour by its number.

| Role | What the tool does |
|---|---|
| OUTSIDE | runs outside: the part remains |
| INSIDE | runs inside: a hole cut out |
| POCKET | clears the whole inside, except the islands |
| ON LINE | follows the line, at its own **ON LINE depth** |
| IGNORE | nothing |

An **open** contour only takes ON LINE or IGNORE. The order is automatic: the inside first, the outline of the part last.

### 3. Set the tabs

![The tabs, seen from the side](../img/en-attaches.png)

**Tabs** are small bridges that hold the part. You cut them by hand afterwards.

- **Default tabs (OUTSIDE)**: how many per outside contour. Each contour also has its own number.
- **Tab width**: the length of the bridge. **Tab height**: the thickness left at the bottom, smaller than the depth.
- **Tab shape**: **TRAPEZOID** goes up on a slope, gentler; **RECT** goes straight up.

### 4. Choose the descent

**PASSES**: flat turns, one Z step-down at a time. **HELIX**: goes down without stopping along the contour, then ends with a flat turn. With HELIX there is no lead-in arc.

## Common parameters

![The settings you can see in a picture](../img/en-vps-params.png)

Touch the name of a parameter in VPS to see these pictures with **your** values. They are **shared**: the depth set for a pocket stays when you switch to engraving.

| Parameter | What it does |
|---|---|
| **Tool (TOOL table)** | gives the diameter; change it in [TOOL](ecran-tool.md) |
| **Spindle speed** | turns per minute, depending on the cutter and the material |
| 1. **Feed** | speed in X Y while cutting |
| 2. **Plunge feed** | speed in Z into the material, slower. **Drilling feed** for a drill |
| 3. **Total depth** | the bottom, measured from Z0. Type a positive value |
| 4. **Z step-down** | the thickness removed at each turn. Start small: half the diameter or less |
| 5. **Safe Z** | the height of the rapid moves: higher than the clamps |
| 6. **Cutting direction** | **CLIMB**: better finish, rigid machine. **CONVENTIONAL**: machine with backlash |
| **Work offset** | G54 to G59: the zero in use. The same as in [OFFSET](ecran-offset.md) |
| **Program units** | MM or INCH; the dimensions are converted |

Some disappear when they are not used: no Z step-down for ENGRAVE, no cutting direction for SLOT.

With [plasma](type-plasma.md), RECT CONTOUR, CIRC CONTOUR and IMPORT DXF/SVG remain; the feed and the heights come from the TOOL chart.

## A message shows up

| Message | What to do |
|---|---|
| tool too big | use a cutter smaller than the pocket or the opening |
| plunge entry at the center | check that your end mill cuts at the center |
| corners will have the tool radius | normal; for a tighter corner, use a smaller cutter |
| full-width slot | lower the feed or the Z step-down |
| helix over 3° | lower **Depth per turn** to the advised value |
| tab impossible (too close to the corners) | use fewer tabs, or narrower ones |
| the file does not give its units | check **Size**, change **Drawing units** |
| no homing | the program stays at the safe Z: watch the clamps |

In **red**, no toolpath is created. In **yellow**, it is created: read, then decide.

See also: [VPS](ecran-vps.md), [TOOL](ecran-tool.md), [OFFSET](ecran-offset.md), [Your first part](demarrage.md).
