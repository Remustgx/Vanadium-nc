<!-- words: tool table length H diameter wear teeth life measure -->
# TOOL screen

The tool table.

| Column | What it is |
|---|---|
| T | Number (the one of the program: T3 M6) |
| H | Tool length, applied at the change (G43.1) |
| Ø | Diameter (simulation, VPS, G41 / G42 compensation) |
| Ø wear | Added to the diameter for G41 / G42 |
| Length wear | Added to H |
| Teeth | Number of teeth of the tool |
| Tool life | Limit in cutting minutes or in uses; warning when close |

## Buttons

- **+ ADD TOOL**: new line.
- **MEASURE**: bring the tool tip onto a reference surface (jog), then MEASURE. The first tool measured sets the reference (H = 0); the next ones get their H relative to it. **RESET REFERENCE** starts again.
- **LOAD M6**: load this tool (guided change).
- **RESET** (tool life): new tool.

See also: [plasma](type-plasma.md), [changer](type-atc.md), [M6](m06.md), [OFFSET](ecran-offset.md).
