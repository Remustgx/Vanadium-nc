<!-- words: offset work zero G54 G55 G56 G57 G58 G59 origin G92 G28 G30 paper radius touch off -->
# OFFSET screen

Tell the machine **where the part is**.

![The machine and the part each have their own zero](../img/en-zeros.png)

## Setting the work zero

The most common one: the **front left** corner, on the **top**. The probe does it by itself in [VPS](ecran-vps.md#a-probing). By hand:

![Touch on the left, at the front, then on top](../img/en-zeropiece.png)

1. ZERO RET first, if you have switches. Fit the tool.
2. **X**: bring the tool to the **left** side in JOG, by small steps, spindle stopped. A sheet of paper in between just drags: you are there.
3. The center of the tool is **one radius** to the left of the edge. 6 mm end mill: WORK X, **SET**, type **-3**.
4. **Y**: the same on the **front** side. WORK Y, **SET**, type **-3**.
5. **Z**: go up, move above the part, come down to the paper. WORK Z, **ZERO**.
6. Check: raise Z, go to X0 Y0. The tool is above the corner.

The paper is about 0.1 mm thick. To be more precise, take it into account.

⚠ The **WORK** buttons change the part. Those of **OPERATOR** change nothing in the program.

## The page

![The OFFSET screen](../img/en-offset.png)

1. **OPERATOR**: your counter, no effect on the part.
2. **WORK**: the work zero. **ZERO**: here is 0. **SET**: here is the value typed.
3. **MACHINE**: the position since homing.
4. **Zero here on**: the axes that the buttons on the right (7) will set to zero.
5. The **offsets** G54 to G59, one per part on the table. Touch its name to activate it.
6. **WRITE**: write a value typed in the table.
7. Set this offset to zero **at the current position**.
8. The **other positions**. **READ** reads the board again. **CLEAR G92** removes a forgotten temporary shift.
9. **SET G28 / G30 HERE**: keep the current position as a return point.

## Pitfalls

- The part is shifted by one tool radius: you did ZERO instead of SET -3.
- A zero taken **without homing** is lost if the machine loses its position.
- Z0 depends on the tool: with several measured tools, see [TOOL](ecran-tool.md).

See also: [G54…G59](g54.md), [JOG](ecran-jog.md), [Your first part](demarrage.md).
