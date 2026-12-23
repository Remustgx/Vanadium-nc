<!-- words: mdi manual line command input -->
# MDI screen

A few lines typed by hand, for a small job.

![The MDI screen](../img/en-mdi.png)

1. **Write** one or more lines.
2. **CYCLE START** runs them, **CLEAR** erases.
3. The **keypad**, if you work by touch.
4. The **GRBL commands**. ⚠ **G28 RETURN** **moves the machine** at once. See [$ commands](commandes.md).
5. The **history**: touch an old program to take it again.
6. The **answers** of the board.

⚠ **No DRY RUN here**: the lines run for real. The **COPY TO MDI** button of a help sheet puts its example here: try it first with a SIMULATION, or with the tool raised and the work zero taken much higher.

## Example

Go up, then to the work zero:

```gcode
G21 G90 G54
G0 Z10
G0 X0 Y0
```

See also: [G0](g00.md), [JOG](ecran-jog.md).
