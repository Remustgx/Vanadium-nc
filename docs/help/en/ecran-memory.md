<!-- words: memory program run cycle start restart graphics follow -->
# MEMORY screen

The loaded program, ready to cut. **CYCLE START** runs it only from MEMORY (or MDI).

## At the top

- **LINE / ELAPSED / REMAINING / PARTS**: where you are.
- **LIST PROG**: pick another program. **RELOAD**: read the file again after a change.

## Views

- **PROGRAM**: the text, the running line follows. The search field finds a code (T6 doesn't find T60).
- **GRAPHICS**: the toolpath in 3D. TOP / FRONT / SIDE / ISO, − / +, PART (frame the part), FOLLOW (follow the tool).
- **PROGRAM CHECK**: real feed, speed, distance to go.

## Restart in the middle

Type the number in **Line N**, then **RESTART…**: the window shows the preamble (safe Z, tool, spindle, approach) before you confirm.

## While cutting

- **SINGLE BLOCK**: one line per CYCLE START. **OPTION STOP**: stops on M1. **BLOCK DELETE**: skips lines starting with /.
- **FEED HOLD**: stops at once. Once stopped, a jog is allowed; CYCLE START goes back to the stop point (Z first) and resumes.
- **DRY RUN**: air cut, Z shifted up.

See also: [Safety](securite.md), [EDIT](ecran-edit.md), [alarms](alarmes.md).
