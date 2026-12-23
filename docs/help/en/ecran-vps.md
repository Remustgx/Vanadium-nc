<!-- words: vps template wizard probing toolpaths pocket facing contour slot drilling engraving dxf svg import tabs work plan simulation -->
# VPS screen

Program without writing G-code. Three tabs: **a) PROBING** (probe the part), **b) TOOLPATHS** (one operation at a time) and **c) WORK PLAN** (the whole part, with several tools).

## a) PROBING

![The five probing cycles, and what each one gives](../img/en-palpage.png)

![The PROBING tab](../img/en-probe.png)

1. **SURFACE Z**: Z0 on the top (minus the plate thickness).
2. **SINGLE EDGE** X+ X− Y+ Y−: the zero of one axis only.
3. **OUTSIDE CORNER**: X, Y and Z in one go.
4. **CENTERS**: **BORE**, **BOSS**, X and Y at the center.
5. The probe **indicator**.
6. The **work offset to write**: G54 to G59.
7. The **parameters**: tip, plate, max distance, clearances.

Each cycle touches twice: fast, then slowly.

### Where to place the probe

| Cycle | Start |
|---|---|
| SURFACE Z | above the surface |
| SINGLE EDGE | beside the wall, lower than the top. **X+** = the probe moves towards X+ |
| OUTSIDE CORNER | above the part, near the chosen corner |
| BORE | in the hole, roughly at the center, lower than the top |
| BOSS | above the center, at the **Z clearance** height |

The corner is chosen as seen from above: **FRONT LEFT**, **BACK RIGHT**…

### Each parameter

![The probing distances, seen from the side](../img/en-palpage-cotes.png)

| Parameter | What it does |
|---|---|
| **Work offset to write** | where the zero found is saved, G54 to G59 |
| **Stylus ball diameter** | half of it is taken off the X and Y measurement. Measure it well: an error here shifts the zero |
| **Plate thickness (Z)** | the plate lying on the part. 0 if the probe touches the part |
| 1. **Max probing distance** | nothing touched after this distance: the board stops with an alarm. Start closer than that |
| **Fast / slow feed** | the first touch searches, the second one measures. The slow one gives the accuracy |
| 2. **Back-off between 2 touches** | how far it moves away before touching again |
| 3. **Z clearance** | the height above the part to go from one side to the other |
| 4. **Side probing depth** | how far it goes below the top to touch a wall (CORNER, BOSS) |
| 5. **XY clearance** | how far it moves away from the part before going down (CORNER, BOSS) |
| **Approx. diameter (centers)** | the size of the hole or boss, roughly (BORE, BOSS) |

### Probing, step by step

1. Check the indicator: touch the probe by hand, it must turn to **Probe TRIGGERED**, then back to **Probe clear**.
2. Set the parameters and place the probe as in the table.
3. **RUN PROBE CYCLE**: only with the machine idle and no program running. The cycle starts **without asking again**.

## b) TOOLPATHS

![The TOOLPATHS tab](../img/en-vps.png)

1. Pick a **template**: FACING, RECT POCKET, CIRC POCKET, RECT CONTOUR, CIRC CONTOUR, RECT BOSS, CIRC BOSS, SLOT, CHAMFER, DRILL GRID, BOLT CIRCLE, HOLE LIST, ENGRAVE or IMPORT DXF/SVG.
2. Fill in the **dimensions**, then the **COMMON PARAMETERS**: tool ([TOOL](ecran-tool.md) table), speed, feeds, depth, Z step, safe Z, work offset. Touch the name of a common parameter to see what it means.
3. **SKETCH** shows what each dimension means, **PREVIEW** the real path.
4. Look at the **drawing** and read the yellow warnings.
5. **ADD TO PLAN**: add it to the [work plan](vps-plan.md), for a part with several operations.
6. **ADD TO PROGRAM**: place it in the EDIT program (arrows or click, ENTER to accept).
7. **TO MDI**: replaces the MDI program; CYCLE START runs it.
8. **TO LIST PROG**: new file in [LIST PROG](ecran-listprog.md); an existing file is not overwritten.

None of these four buttons moves the machine.

Every template, dimension and parameter, in pictures: [VPS: the 14 templates](vps-parcours.md).

## c) WORK PLAN

![The WORK PLAN tab](../img/en-vps-plan.png)

The operations of a part, in order, with their tools: the part is drawn on the right and **one program** comes out. Every button is explained in [WORK PLAN](vps-plan.md).

![PLAY: the see-through tool in its ER holder](../img/en-vps-plan-sim.png)

**PLAY** shows the tool removing the material. With the lengths of the tool in [TOOL](ecran-tool.md), the simulation also warns when the **holder** touches the part: [collisions](vps-plan.md#holder-collisions).

## Pitfalls

- **Z0 = top of the part** for every toolpath.
- If homing is enabled on the board, the program starts and ends at the top of the machine (G53): do ZERO RET first. Without homing it stays at the safe Z: watch the clamps.
- While a program runs, the page is locked.

See also: [plasma](type-plasma.md), [lathe](type-tour.md), [Safety](securite.md), [G38](g38.md), [OFFSET](ecran-offset.md), [EDIT](ecran-edit.md).
