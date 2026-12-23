<!-- words: vps template wizard probing toolpaths pocket facing contour slot drilling engraving dxf svg import tabs -->
# VPS screen

Program without writing G-code. Two tabs: **a) PROBING** (probe the part) and **b) TOOLPATHS** (machining toolpaths).

## a) PROBING

Two-pass cycles (fast, then slow) that write the work zero to the **work offset to write** (G54 to G59):

- **SURFACE Z**: Z0 on the top (minus the plate thickness).
- **SINGLE EDGE** X+ X− Y+ Y−: the zero of one axis only.
- **OUTSIDE CORNER**: X, Y and Z in one go.
- **CENTERS**: **BORE**, **BOSS**, X and Y at the center.

1. Check the indicator: touch the probe by hand, it must turn to **Probe TRIGGERED**, then back to **Probe clear**.
2. Set the parameters (tip, plate, max distance, clearances) and place the probe as the text says.
3. **RUN PROBE CYCLE**: only with the machine idle and no program running. The cycle starts **without asking again**.

## b) TOOLPATHS

1. Pick a template: FACING, RECT POCKET, CIRC POCKET, RECT CONTOUR, CIRC CONTOUR, SLOT, DRILL GRID, BOLT CIRCLE, ENGRAVE or IMPORT DXF/SVG.
2. Fill in the dimensions, then the **COMMON PARAMETERS**: tool ([TOOL](ecran-tool.md) table), speed, feeds, depth, Z step, safe Z, work offset. Touch the name of a common parameter to see what it means.
3. Look at **SKETCH** and **PREVIEW**, and read the warnings.
4. Send the toolpath:
  - **ADD TO PROGRAM**: place it in the EDIT program (arrows or click, ENTER to accept).
  - **TO MDI**: replaces the MDI program; CYCLE START runs it.
  - **TO LIST PROG**: new file in [LIST PROG](ecran-listprog.md); an existing file is not overwritten.

None of these three buttons moves the machine.

## IMPORT DXF/SVG

**OPEN FILE…**, then check the units and the size. Each contour has a role: OUTSIDE, INSIDE, POCKET, ON LINE or IGNORE. An open contour only takes ON LINE or IGNORE. **Tabs** hold the part being cut out.

## Pitfalls

- **Z0 = top of the part** for every toolpath.
- If homing is enabled on the board, the program starts and ends at the top of the machine (G53): do ZERO RET first. Without homing it stays at the safe Z: watch the clamps.
- While a program runs, the page is locked.

See also: [plasma](type-plasma.md), [lathe](type-tour.md), [Safety](securite.md), [G38](g38.md), [OFFSET](ecran-offset.md), [EDIT](ecran-edit.md).
