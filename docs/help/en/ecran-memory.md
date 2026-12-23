<!-- words: memory program run cycle start restart graphics follow -->
# MEMORY screen

The loaded program, ready to cut. **CYCLE START** runs it only from MEMORY (or MDI).

## At the top

- **LINE / ELAPSED / REMAINING / PARTS**: where you are.
- **LIST PROG**: pick another program. **RELOAD**: read the file again after a change.

## Views

- **PROGRAM**: the text, the running line follows. The search field finds a code (T6 doesn't find T60).
- **GRAPHICS**: the toolpath in 3D. TOP / FRONT / SIDE / ISO, − / +, PART (frame the part), **RESET ISO** in the corner (ISO view, whole toolpath framed), FOLLOW (follow the tool).
- **PROGRAM CHECK**: real feed, speed, distance to go.

## Restart in the middle

Type the number in **Line N**, then **RESTART…**: the window shows the preamble (safe Z, tool, spindle, approach) before you confirm.

RESTART needs homing. It is refused while the position of an axis is unknown: after a G53, a G28, a G30, probing or a tool change, until the program gives that axis again in G90. The message names the next possible line when it finds one. To restart at a tool change, pick the line of the M6 itself.

## While cutting

- **SINGLE BLOCK**: one line per CYCLE START. **OPTION STOP**: stops on M1. **BLOCK DELETE**: skips lines starting with /.
- **FEED HOLD**: stops at once. Once stopped, a jog is allowed; CYCLE START goes back to the stop point (Z first) and resumes.
- **DRY RUN**: air cut, Z shifted up.

See also: [Safety](securite.md), [EDIT](ecran-edit.md), [alarms](alarmes.md).
