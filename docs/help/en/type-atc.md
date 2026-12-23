<!-- words: atc changer tool rapidchange pocket magazine fluidnc m6_macro sensor -->
# Tool changer (ATC)

⚠ **Experimental**: tried with the simulator only. Do the first tests without a tool, then one tool at a time, hand on the E-stop.

For a **RapidChange** on **FluidNC**. The change is done by the `m6_macro` of the board. VANADIUM starts it, follows it and stops everything if it fails.

## Settings (TOOL › ATC)

1. **Number of pockets**. With 0, [M6](m06.md) stays manual.
2. **Tool lengths**: **MEASURED BY THE MACRO** if your macro probes the tool, otherwise **TOOL TABLE (H)**. ⚠ A wrong choice gives a wrong Z.
3. **Maximum time** of a change: after it, RESET.
4. Tell which tool is in the spindle and which pockets are empty. Tool n always goes in pocket n.

The machine must be homed and the spindle must turn both ways.

## During a change

FEED HOLD and the overrides are blocked: stopping the spindle while screwing would jam the nut. **RESET** and the E-stop always work.

## After a failure

Alarm, error, RESET or maximum time: the program is dropped and the tool in the spindle is marked **unknown**. Nothing starts again by itself.

1. UNLOCK, without starting the program again.
2. Make sure the spindle is stopped, then jog Z up.
3. Look at the spindle and both pockets.
4. Touch the tool really in the spindle in TOOL › ATC.
5. ZERO RET, correct the pockets, then RESTART if you want.

## Limits

- FluidNC does not report the pocket positions, nor the state of the sensor or the cover: the page does not show them.
- A tool without a pocket is mounted by hand, spindle empty (`T0 M6` first).
- No changer on grblHAL or GRBL 1.1 yet.

See also: [M6](m06.md), [TOOL](ecran-tool.md), [Safety](securite.md).
