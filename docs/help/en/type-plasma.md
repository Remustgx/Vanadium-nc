<!-- words: plasma torch pierce kerf thc height arc cutting type -->
# Plasma table

⚠ **Experimental**: tried with the simulators only. Do the first tests with the torch unplugged.

The **PLASMA** type is chosen at the first connection, or in MACHINE › SETTING. The interface switches to a top view and the milling templates disappear.

## Torch

- **TORCH ON**: hold the button for **1 second**. A short touch does nothing.
- **TORCH OFF**: during a program it is a FEED HOLD, which switches the torch off.
- **FEED HOLD** switches the torch off. CYCLE START asks before lighting it again.
- **DRY RUN**: the program runs, the torch never lights.
- `$32=1` (laser mode) is refused.

## Preparing a cut

1. [TOOL](ecran-tool.md) page: kerf, feed, pierce height and delay, cut height. Use the values of the plasma unit's cut chart.
2. [VPS](ecran-vps.md) page: open a DXF or SVG drawing. Holes are cut before the outline.
3. Set the Z zero on the sheet, then do a DRY RUN.

## Torch height (THC)

| Controller | THC |
|---|---|
| grblHAL | in the board, with the plasma plugin; voltage and state shown |
| GRBL 1.1 | external box, which VANADIUM does not see |
| FluidNC | external box, which VANADIUM does not see |

An external THC can shift Z: set the Z zero again before each program.

See also: [Safety](securite.md), [M3 / M5](m03.md).
