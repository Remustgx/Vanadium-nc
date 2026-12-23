<!-- words: lathe diameter radius threading assistant g32 g76 chuck type turning -->
# Lathe

⚠ **Experimental**: tried with the simulator only. Do the first tests without a part, tool far from the chuck.

The **LATHE** type is chosen at the first connection, or in MACHINE › SETTING. A grblHAL board built as a lathe is recognized by itself. Only the X and Z axes remain, with a side view.

## X in diameter

![X20 means diameter 20](../img/en-tour.png)

- A program is read **in diameter**: `G0 X20` goes to diameter 20. After `G8` it is read in radius.
- VANADIUM converts it when loading: the board always stays in radius.
- Positions and jog steps are in diameter (XØ). SETTING can show them in radius (XR).
- X+ must move the tool **away** from the part: RESTART and GO TO rely on it.
- Keyboard: left and right move Z, up and down move X.

## Threading

It needs **grblHAL with a spindle encoder**. The [VPS](ecran-vps.md) page writes the program: external or internal, diameter, lead, number of passes. It sends nothing to the machine. The codes are explained in [G32 / G33 / G76](g33.md).

## Drilling

VPS › **DRILLING**: a hole on the axis of the part, with pecks. It also works on GRBL 1.1, because the program only uses G0 and G1. X0 is the spindle axis, Z0 the drill point on the face. G81 and G83 are refused on a lathe.

## Tools

The [TOOL](ecran-tool.md) page has a table for the lathe: turning, boring, grooving, threading, drill. The nose radius is not compensated.

### Measuring a tool

Do ZERO RET first. The tool must always come back to the same place in its holder.

1. **USE**: the tool becomes IN PLACE.
2. **MEASURE X**: take a cut, back off **in Z only**, stop the spindle, measure and type the diameter. Drill centred on the axis: leave 0.
3. **MEASURE Z**: touch the face of the part and leave 0, or type the Z of the shoulder touched.
4. Do it again for each tool, on the same part.

After that, **USE** moves the work zero by itself. New part: set the Z zero again with **one** measured tool, the others follow.

⚠ VANADIUM can't see which tool is really mounted: check that IN PLACE is the right one.

A program is refused if the zero is not the one of the tool in place, if it asks for another tool, or if it uses another work offset than the measures. **CLEAR MEASURES** forgets every measure.

## Not made for the lathe yet

- **One tool per program**.
- DRY RUN, PAUSE, jog during a FEED HOLD, probing and warm-up: refused, because they go up in Z to be clear.
- RESTART works only when the tool is in front of the part.
- Roughing cycles (G71…) are refused.

See also: [G7 / G8](g07.md), [Safety](securite.md).
