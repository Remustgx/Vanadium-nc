<!-- words: vps work plan operations stock simulation setup sheet several tools m1 option stop vps file collision holder er collet flutes stick-out shank -->
# WORK PLAN: the whole part, one program

A real part needs several operations: facing, clearing, drilling, breaking the edges. The **plan** keeps them in order, shows the finished part and writes **one program** with the tool changes.

![The WORK PLAN tab](../img/en-vps-plan.png)

1. The **operations**, in order. The color is the same on the part. Touch the number to **skip** an operation without removing it.
2. The **arrows** change the order, **EDIT** opens the operation again, **COPY** makes another one right after, **×** removes it.
3. The **STOCK**: your block of material, then what the whole plan shares.
4. The **part**. Drag to turn it, wheel or two fingers to zoom.
5. **PLAY** shows the material being removed. The slider goes to a given moment.
6. The **warnings**, with the number of the operation.
7. **OPEN PLAN**, **SAVE PLAN**, **NEW PLAN**, **SETUP SHEET**.
8. **PROGRAM TO LIST PROG**: the complete program.

![The material being removed, the tool in its holder](../img/en-vps-plan-sim.png)

During PLAY, the tool is **see-through**: you see the cut behind it. It is drawn in its **ER collet holder**, with the real size of the nut. **Tool holder (simulation)**, under SHARED BY THE WHOLE PLAN, goes from **ER8** to **ER40**; **AUTO** takes the smallest one that holds the tool.

## Your first plan

1. In **b) TOOLPATHS**, set a first operation, for example FACING.
2. Touch **ADD TO PLAN**: you land in **c) WORK PLAN**.
3. Give the size of the **STOCK**: length, width, thickness, and the point that sits on the zero.
4. Go back to **b) TOOLPATHS** for the next operation, with its tool. Repeat.
5. Touch **PLAY** and watch. Correct with **EDIT**, then **UPDATE OP**.
6. **PROGRAM TO LIST PROG**, then try it **dry** first, tool up.

Tip: group the operations of the same tool: every change takes time.

## The order that almost always works

| Order | What | Why |
|---|---|---|
| 1 | Facing | Z0 becomes flat |
| 2 | Bosses and pockets | most of the material |
| 3 | Holes | in a surface already finished |
| 4 | Chamfers | the edge must already exist |
| 5 | Outside contour | the part comes loose only at the end |

To drill **the floor of a pocket**, set **Start (below Z0)** to the depth of the pocket: the tool goes down fast to that point, instead of drilling air.

## What the warnings say

| Message | What to do |
|---|---|
| ⚠ **rapid move through the material** (red) | the tool would break. Check the order, the **Start (below Z0)**, the safe Z |
| **goes below the stock** | normal when drilling through. Protect your table |
| **removes too much in one pass** (over 2 × Ø) | lower the **Z step-down** |
| **the tool is no longer in the table** | put it back in [TOOL](ecran-tool.md), or pick another one with EDIT |

The simulation does **not** know your clamps or your vise. Check them yourself.

## Holder collisions

1. Measure your mounted tool: from the **tip** to the **nut** (the stick-out), and the length of the **flutes**.
2. Write them in [TOOL](ecran-tool.md), under **IN THE HOLDER**.
3. Choose the **ER** size in the plan, then **PLAY**.

| Message | What to do |
|---|---|
| ⚠ **holder COLLISION** (red) | the nut goes into the material. Let the tool stick out by the length shown, or take a smaller ER |
| **the shank rubs** | the material is higher than the flutes. Take a tool with longer flutes |
| **holder not checked** | the stick-out of this tool is missing in TOOL |

During a collision the holder turns **red**. Only the part and the nut are compared: keep a margin of a few millimeters. Without the lengths, the drawing is an **estimate** and nothing is checked.

## The program

- The tool is called (**M6**) only when it changes; the spindle stops and the tool goes up first.
- **M1 stop after each tool**: the machine stops to let you check, only if **OPTION STOP** is on at the top of the screen.
- The **work offset** and the **safe Z** of the plan are used by every operation.
- Each operation starts with its name, easy to find in [EDIT](ecran-edit.md).

## Keep and print

- The plan on screen is kept when you close VANADIUM.
- **SAVE PLAN** writes a **.vps** file you can open and change again. The program itself does not turn back into a plan. Imported drawings are in the file; the **diameters** always come from the TOOL table of the machine.
- **SETUP SHEET** makes a PDF setup sheet: the part, the stock, the zero, the tools to prepare, the operations and their time.

There is no plan for [plasma](type-plasma.md) or [lathe](type-tour.md).

See also: [VPS](ecran-vps.md), [the 14 templates](vps-parcours.md), [TOOL](ecran-tool.md), [LIST PROG](ecran-listprog.md), [Safety](securite.md).
