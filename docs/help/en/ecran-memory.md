<!-- words: memory program run cycle start restart graphics follow dry run try -->
# MEMORY screen

The loaded program, ready to cut.

The picture of the screen, with each button numbered, is in [Reading the screen](interface.md#the-screen-piece-by-piece).

## Running a program

1. **LIST PROG**: choose the program.
2. Look at the drawing and the messages at the top.
3. Do a **DRY RUN**.
4. **CYCLE START**. It only works from MEMORY or MDI.

Did you change the file elsewhere? **RELOAD** reads it again.

## Views

- **PROGRAM**: the text, the running line follows. Searching T6 does not find T60.
- **GRAPHICS**: the drawing in 3D. TOP / FRONT / SIDE / ISO change the angle, − / + the size. MACHINE / PART frames the machine or the part. **RESET ISO** puts everything back.
- **PROGRAM CHECK**: real feed, speed, distance to go.

## DRY RUN: try it in the air

![The DRY RUN path goes above the part](../img/en-dryrun.png)

1. Touch **DRY RUN**.
2. Give the height added: 10 mm by default. It must be more than the **deepest** pass, otherwise the tool touches.
3. **START**. Check that the tool clears the clamps, and that the part is in the right place.

⚠ The **spindle turns** and the axes go at the real speed. **G53** and **G91** lines are **not** raised.

DRY RUN is refused if the program holds a probing move (G38), G10, G92, G65 or M98: the height would no longer be safe.

## While cutting

- **FEED HOLD**: pause. Once stopped, you may jog to have a look; CYCLE START goes back to the stop point and resumes.
- **SINGLE BLOCK**: one line per CYCLE START. **OPTION STOP**: stops on M1. **BLOCK DELETE**: skips lines starting with /.

## Restart in the middle

Type the number in **Line N**, then **RESTART…**: the window shows what will be done (safe Z, tool, spindle, approach) before you confirm.

- Homing is needed.
- It is refused if the position of an axis is unknown at that line: after a G53, a G28, a G30, probing or a tool change. The message names the next possible line.
- To restart at a tool change, pick the line of the M6 itself.

See also: [Your first part](demarrage.md), [Safety](securite.md), [EDIT](ecran-edit.md), [alarms](alarmes.md).
