<!-- words: $ $H $X $# $$ $I $C $J commands dollar grbl unlock homing override feed rapids spindle hold cycle start reset ctrl-x shortcuts -->
# $ commands and overrides

**$** commands talk to the board, not to the program. VANADIUM sends most of them for you. You can also type them in [MDI](ecran-mdi.md), **alone**: an MDI program that mixes $ and G-code is refused.

## $ commands

| Command | What it does | Where in VANADIUM |
|---|---|---|
| `$H` | Homing (machine origin) | JOG › **ZERO RET**, ZERO RET lamp at the top |
| `$X` | Unlock an alarm | JOG › **UNLOCK**, **RESET ALARM + LINE 1** |
| `$#` | Read the zeros, G28, G30, G92, TLO | OFFSET › **READ**, MDI; read on connection |
| `$G` | Read the active codes | MDI; read again about every second |
| `$I` | Version and options of the board | MDI; read on connection |
| `$$` | Read the settings | MACHINE › PARAMETERS, MDI |
| `$n=value` | Write a setting | MACHINE › PARAMETERS › **WRITE** |
| `$C` | Check mode, without moving | MDI › **$C CHECK** |
| `$J=…` | Jog | buttons, arrows, handwheel |

## Pitfalls

- `$X` removes the alarm but does **not** find the position again.
- `$H` typed in MDI counts like the ZERO RET button. A homing that failed, was refused or was cut by a RESET doesn't count: GO TO stays locked.
- In `$C` mode VANADIUM starts no program, from MEMORY or from MDI, because the board is not idle. Send `$C` again to leave it. To check a program, use EDIT, the preview and DRY RUN instead.
- **G28 RETURN**, in the same area of MDI, is not a reading: the machine **moves at once** (see [G28](g28.md)).

## Realtime buttons

The board gets them at once, without waiting for the lines already sent to finish.

| Button | Default key | Sends | Effect |
|---|---|---|---|
| **FEED HOLD** | Space | `!` | Stops the axes, keeps the program |
| **CYCLE START** | C | `~` after a FEED HOLD | Resumes |
| **RESET** | Escape | Ctrl-X | Stops and empties the board, cancels the program |

Change the keys in MACHINE › SETTING. They have limits: see [Safety](securite.md).

## Overrides

At the bottom of the screen, even while cutting:

- **FEED** and **SPINDLE**: −10, 100, +10 (in % of the programmed value).
- **RAPIDS**: 5, 25, 50, 100 %.

**RAPIDS 5 %** is done by VANADIUM, because the board stops at 25 %: G0 moves are sent as slow G1. Rapids already sent only drop to 25 %. The 5 % stays on, even after a RESET, until you touch 25, 50 or 100.

A value other than 100 % is shown in color: look before you start.

## Per controller

- **GRBL 1.1**: numbered settings, `$$` to read and `$n=value` to change.
- **grblHAL**: the same. The board also gives the names of its settings (`$ES`, `$EG`).
- **FluidNC**: YAML settings. `$CD` to read, `$/path=value` to change, `$CD=file` to save.

See also: [Safety](securite.md), [JOG](ecran-jog.md), [MACHINE](ecran-machine.md), [alarms](alarmes.md), [M48](m48.md).
