<!-- words: offset work zero G54 G55 G56 G57 G58 G59 origin G92 G28 G30 -->
# OFFSET screen

The **work offsets** G54 to G59: where X0 Y0 Z0 of each part is.

- **Zero here on** X / Y / Z / XYZ / ALL: the current position becomes 0 in the chosen offset (G10 L20).
- **SET G… HERE**: the whole offset at the current position. **Activate this offset**: the next program uses it by default.
- **READ ($#)** reads the values from the board again; **WRITE** writes a typed value.
- **G28 / G30**: stored return positions (SET = current position, G28.1 / G30.1).
- **CLEAR G92**: removes a temporary G92 shift.

## Pitfalls

- A zero taken **without homing** is lost if the machine loses its position.
- Z0 depends on the tool: with a [TOOL](ecran-tool.md) table, take Z0 with the reference tool.

See also: [JOG](ecran-jog.md).
