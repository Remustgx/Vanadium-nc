<!-- words: safety stop emergency e-stop estop danger hold reset homing limits switch unlock dry run single block probing collision door protection -->
# Safety

**VANADIUM is not an emergency stop.** FEED HOLD and RESET are messages sent over the cable or the network: if the computer freezes or the link drops, they are not sent. You need a real **E-STOP** button wired to the machine, within reach.

## Stopping

| Situation | What to do |
|---|---|
| Danger, or the screen no longer answers | The machine's **E-STOP** |
| Stop the axes and be able to resume | **FEED HOLD** |
| Cancel everything | **RESET** |

- **FEED HOLD** stops the axes. VANADIUM does **not** stop the spindle: it may keep turning.
- **RESET** empties the board and cancels the program. During a move it often causes [ALARM:3](alarmes.md#alarm3--reset-while-moving): do ZERO RET again.
- Closing VANADIUM or unplugging sends **no stop**: the lines already in the board may still run.

## Traps to know

- **Keyboard**: with a confirmation window or the numeric keypad open, Space doesn't send FEED HOLD and Escape doesn't send RESET. The same while you type in a text field. Use the buttons on the screen, or the E-STOP.
- **Jog after a FEED HOLD**: on the first jog, VANADIUM empties the board, then **restarts the spindle and coolant at once** if they were on. Keep your hands away from the tool. To stop it: **SPINDLE STOP (M5)** in MESSAGES.
- **Safety door**: if the board reports an open door (Door), VANADIUM shows it, but CYCLE START doesn't resume the program afterwards. RESET, then RESTART.
- **ZERO RET** starts without a confirmation: clear the area first.

## Homing and limits

- **Homing ($H)**: without it, the machine position is unknown. VANADIUM then locks GO TO and the M100 to M199 macros that move the axes, but **not** CYCLE START, RESTART or M6. RESTART and the original M6 raise Z in machine coordinates (G53): do ZERO RET first.
- **UNLOCK ($X)** removes the alarm, not its cause. The position may be wrong.
- **Soft limits** ($20, with homing): the board refuses to go past the travel.
- **Hard limits** ($21): the board stops when a switch is hit.

Check $20, $21 and $22 in [MACHINE › PARAMETERS](ecran-machine.md).

## Before cutting

1. ZERO RET, then check the work zero and the tool in place.
2. Look at the preview and the messages.
3. **DRY RUN**: the whole program, Z raised by the height you choose. The **spindle turns** and the axes move. **G53** and **G91** moves are **not** raised.
4. **SINGLE BLOCK**: one line per CYCLE START, hand near the E-STOP. Set RAPIDS to 25 % or 5 %.

## Probing

- Test the probe by hand before **each** session: VANADIUM shows its state, but doesn't refuse to start if it isn't working.
- **Spindle stopped**: the VPS cycles don't send M5.
- Corner and boss go around the part in **rapid**, without probing: clearances that are too small or a wrong start point cause a crash.
- A successful cycle **replaces** the zero of the chosen offset, without a confirmation. Probing without contact cancels the cycle and writes nothing.

## What VANADIUM checks

- Codes your board doesn't know: program blocked before the start.
- X Y Z travel at CYCLE START, with the active work zero. It is a **warning**: you can start anyway. RESTART doesn't do this check again.
- A line refused by the board: automatic FEED HOLD, then RESET required before going on.
- No program streaming over WiFi.

## What VANADIUM doesn't see

- Clamps, vise, part, your hands.
- A tool that is broken, loose or not the length in the table.
- A wrong work zero, or steps lost by a motor.

See also: [$ commands and overrides](commandes.md), [alarms](alarmes.md), [MEMORY](ecran-memory.md), [G38](g38.md).
