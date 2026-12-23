<!-- words: jog handwheel move homing zero ret unlock step continuous go to -->
# JOG screen

Move the machine by hand.

## Positions

**OPERATOR** (free zero, for measuring), **WORK** (active work offset, e.g. G54), **MACHINE** (from homing). ZERO / SET on the OPERATOR column.

## Buttons

- **ZERO RET $H**: homing, machine origin. Do it after each power-up.
- **UNLOCK $X**: leave an alarm without homing (the position may be wrong).
- **NEXT TOOL**: tool change to the next tool.
- **GO TO**: machine corners (BACK LEFT…), Z up first, 2 mm from the limits. Needs homing.

## Jog

- **Step** 0.001 / 0.01 / 0.1 / 1 / 10 mm; **CONTINUOUS**: moves while the button is held.
- Keyboard: arrows for X Y, Page Up / Page Down for Z. On a [lathe](type-tour.md): left-right for Z, up-down for X.
- **HANDWHEEL**: pick the axis, turn the wheel; the small step is exact click by click.

## During a FEED HOLD

Once the machine is stopped, jogging is allowed: VANADIUM keeps the stop point. If the spindle or coolant has to restart, it asks for a confirmation first, then jog again. CYCLE START goes back to it and resumes.

See also: [Safety](securite.md), [$ commands](commandes.md), [OFFSET](ecran-offset.md), [alarms](alarmes.md).
