<!-- words: mdi manual line command input -->
# MDI screen

A few lines typed by hand, run with **CYCLE START**.

- Write one or more lines, then CYCLE START. **CLEAR** erases.
- **HISTORY**: the lines already sent, one touch to take them again.
- **GRBL COMMANDS**: $$, $#, $G, $I, $C buttons, and G28 which **moves the machine**. See [$ commands](commandes.md).
- The **COPY TO MDI** button of a help sheet puts its example here: try it first in simulation or DRY RUN.

## Example

```gcode
G21 G90 G54
G0 Z10
G0 X0 Y0
```

See also: [G0](g00.md), [JOG](ecran-jog.md).
