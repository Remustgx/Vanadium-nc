<!-- words: lathe diameter radius threading assistant g32 g76 chuck type turning -->
# Lathe

⚠ **Experimental**: tried with the simulator only. Do the first tests without a part, tool far from the chuck.

The **LATHE** type is chosen at the first connection, or in MACHINE › SETTING. A grblHAL board built as a lathe is recognized by itself. Only the X and Z axes remain, with a side view.

## X in diameter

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

The [TOOL](ecran-tool.md) page has a table for the lathe: turning, boring, grooving, threading, drill. It is a reminder: no offset and no nose radius are applied. Set the X and Z zero again at each tool change.

## Not made for the lathe yet

- **One tool per program**.
- DRY RUN, PAUSE, jog during a FEED HOLD, probing and warm-up: refused, because they go up in Z to be clear.
- RESTART works only when the tool is in front of the part.
- Roughing cycles (G71…) are refused.

See also: [G7 / G8](g07.md), [Safety](securite.md).
