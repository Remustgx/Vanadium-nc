<!-- words: interface screen color colour colors state idle run hold jog home alarm bar message full f11 close report update lamp read -->
# Reading the screen

## The color tells the state of the machine

![The five state colors](../img/en-couleurs.png)

The band at the top and the state block take this color: you see it from afar. **OFFLINE**: not connected. **NO REPLY**: the board no longer answers.

## The screen, piece by piece

![The MEMORY screen during a program](../img/en-memory.png)

1. The **state** of the machine.
2. The **messages**: why a button refuses, an alarm, a refused line. Look here first when nothing moves.
3. The **pages**. A colored dot warns that something is happening there.
4. The **program**: current line, time elapsed, time left.
5. The **views**: text, drawing, check.
6. **Restart** at a line. FOLLOW: the drawing follows the tool.
7. The **drawing**: orange for the rapid moves, blue for what is left to cut, green for what is done.
8. The **position**. The small orange number is the distance to go. Below: feed, spindle, tool.
9. **CYCLE START**: start, or go on after a pause.
10. **DRY RUN**: try it in the air.
11. **FEED HOLD**: pause. The spindle keeps turning.
12. **RESET**: cancel everything.
13. The **overrides**: slow down or speed up while it works. RAPIDS at 25 % for a first try.
14. **Spindle and coolant** by hand, machine stopped.

## The buttons at the top

- **HELP**: the help of the page you are on.
- **REPORT**: report a bug or ask for a feature.
- **MM / INCH**: the display only, your program does not change.
- **UPDATE** shows up when a new version exists.
- The square or **F11**: full screen.
- The cross closes VANADIUM. It is refused while the machine works or the spindle turns.
- **SINGLE BLOCK**: one line at a time. **OPTION STOP**: stop at M1. **BLOCK DELETE**: skip the lines that start with /.

A grey button is not available right now. The message at the top often says why.

See also: [Your first part](demarrage.md), [MEMORY](ecran-memory.md), [Safety](securite.md).
