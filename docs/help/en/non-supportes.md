<!-- codes: G84 G87 G88 G12 G13 G15 G16 G52 G64 G68 G69 G74 G90.1 | words: unsupported refused error impossible tapping tap polar rotation -->
# Unsupported codes

These codes exist on a Haas, a Fanuc or LinuxCNC, but **neither the board nor VANADIUM** runs them. PROGRAM CHECK shows them in red and CYCLE START is blocked. Here is what to do instead.

| Code | What it is | Instead |
|---|---|---|
| G84 / G74 | tapping (right / left) | tap by hand, or a lathe / grblHAL with spindle sync ([G33](g33.md)); thread mill in a helix ([G2 / G3](g02.md)) |
| G87 | back boring | not emulated: machine from above, or a controller with native cycles |
| G88 | boring with manual stop | [G86](g85.md) then [M0](m00.md) |
| G12 / G13 | circular pocket (Haas) | VPS › **CIRC POCKET** |
| G15 / G16 | polar coordinates | VPS › **BOLT CIRCLE**, or compute the X Y |
| G52 | local offset | [G92](g92.md) or an offset [G55…](g54.md) |
| G64 | continuous path with tolerance | nothing: GRBL is always [G61](g61.md) |
| G68 / G69 | coordinate rotation | rotate the program in the CAM |
| G90.1 | absolute arc centres | **incremental** I J K ([G91.1](g90.md)) |
| G50 / G51 (on GRBL) | scaling | grblHAL only: see [G50 / G51](g50.md) |
| M98 | subprogram call | copy the subprogram into the program, or a macro [M100…](m100.md) |
| O…, #1, [ ] | program number, variables | remove the O; compute values in the CAM |

## How to find them

Open the program in **EDIT**, then **PROGRAM CHECK**: every refused line is listed with the reason. With a grblHAL board, the list follows what **your** board can do.

## Why not emulated?

VANADIUM emulates what translates safely into G0 / G1 / G2 / G3 / G4: drilling cycles, G47 engraving, G41/G42 compensation, M6 and M100+ macros. Tapping needs the feed to follow the spindle **exactly**: impossible without synchronization.

See also: [index](index.md), [alarms and errors](alarmes.md).
