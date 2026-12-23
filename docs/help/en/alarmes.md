<!-- words: alarm error limit homing reset unlock -->
# Alarms and errors

An **ALARM** locks the machine: no move until you leave it. An **error** refuses one line only; the machine stays ready. The details of each event are in MACHINE › ALARMS (history).

## Leaving an alarm

1. Understand the cause (below), clear what blocks.
2. **RESET**, then **ZERO RET ($H)** if the position is lost. **UNLOCK ($X)** only if you know the position is good.
3. Check the work zero before running again, then **RESTART** at the right line if needed.

## ALARM:1 — Hard limit

A limit switch was hit. The position is **lost**. Jog the axis away after $X, then $H again. Check the program: it goes past the machine travel.

## ALARM:2 — Soft limit

The target is past the machine travel ($130 to $132). Nothing moved, the position is good. Fix the program or the work zero.

## ALARM:3 — Reset while moving

RESET (or E-STOP) while the axes were moving: position **probably lost**. $H again. (FEED HOLD + JOG waits for a full stop so it never causes this alarm.)

## ALARM:4 — Probe already triggered

The probe was touching at the start of probing. Clear the probe, check its cable.

## ALARM:5 — No probe contact

No contact within the programmed distance. Bring the probe closer or increase the distance.

## ALARM:6 — Reset during homing

$H again.

## ALARM:7 — Door open during homing

Close the door, $H again.

## ALARM:8 — Switch not cleared

During homing the axis could not back off the switch. Increase the pull-off $27, check the switch.

## ALARM:9 — Switch not found

During homing the switch was not found within the search travel. Check the wiring and the travel ($130 to $132).

## ALARM:10 and above — depends on the board

From 10 on, each board has its own list. The kind of board is written in MACHINE › [DIAGNOSTIC](diagnostic.md).

| Code | GRBL 1.1 | grblHAL | FluidNC |
|---|---|---|---|
| 10 | second switch not found (dual axis) | emergency stop active | spindle control failed |
| 11 | — | homing required | an input already active at start-up |
| 12 | — | a limit switch is pressed | ambiguous limit switch |
| 13 | — | probe contact during a move | hard stop |
| 14 | — | spindle not at speed in time | not homed |
| 15 | — | second switch not found | the board is starting |
| 16 | — | self-test failed | input expander restarted |
| 17 | — | motor fault | error in the G-code |
| 18 | — | homing badly configured | limit switch during probing |
| 19 | — | no answer from the drive (Modbus) | — |
| 20 to 22 | — | hardware, memory, buffer full | — |

In all these cases, take the position as **lost**: fix the cause, then RESET and ZERO RET.

## ALARM:90 and ALARM:91 — Mach3 USB board

90: the emergency stop input of the board is active. 91: the board stopped by itself, was unplugged or lost steps; the position is **lost**, run $H again. See [Mach3 USB board](type-mach3.md).

## Common errors

| Error | Cause | What to do |
|---|---|---|
| error:1 | Word without a letter | Fix the line in EDIT |
| error:2 | Missing or bad number | E.g. "X" alone, "X1.2.3" |
| error:3 | Unknown $ command | See [$ commands](commandes.md) |
| error:8 | $ command while moving | Wait for Idle |
| error:9 | G-code locked by an alarm | RESET then $H (or $X) |
| error:15 | Jog past the travel | Jog a shorter distance |
| error:20 | Code GRBL doesn't support | Check if VANADIUM emulates it (code sheet) |
| error:22 | Feed F not set | Add F to the first G1 / G2 / G3 |
| error:24 | Two motion codes in one block | Split into two lines |
| error:33 | Impossible arc | End point not on the circle: see [G2 / G3](g02.md) |

See also: [Safety](securite.md), [JOG](ecran-jog.md).
