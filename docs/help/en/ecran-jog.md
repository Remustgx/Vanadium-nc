<!-- words: jog handwheel move homing zero ret unlock step continuous go to operator work machine -->
# JOG screen

Move the machine by hand.

![The JOG screen](../img/en-jog.png)

1. **OPERATOR**: a counter of your own, for measuring. ZERO sets it to 0. **It never changes your part.**
2. **WORK**: the position as the program sees it. The work zero is set on the [OFFSET](ecran-offset.md) page.
3. **MACHINE**: the position since homing.
4. **ZERO RET**: homing, to do after each power-up. **UNLOCK**: leave an alarm, without finding the position again. **NEXT TOOL**: go to the next tool.
5. **GO TO**: go to a corner of the table. Z goes up first. Needs homing.
6. The **handwheel**: choose the axis and the step, turn the wheel.
7. The **arrows**: one touch = one step. The red square stops.
8. **CONTINUOUS**: it moves while you hold the button.

## Using it well

- Far from the part: step 10, or CONTINUOUS.
- Close to the part: step 0.1, then 0.01.
- Keyboard: arrows for X Y, Page Up / Page Down for Z. On a [lathe](type-tour.md): left-right for Z, up-down for X.
- ⚠ Nothing keeps the tool from hitting a clamp. Raise Z before crossing the table.

## During a FEED HOLD

Once the machine is stopped, you may jog: VANADIUM keeps the stop point. CYCLE START goes back to it and resumes. ⚠ If the spindle or coolant has to restart, a window asks you first; then jog again.

See also: [Safety](securite.md), [$ commands](commandes.md), [alarms](alarmes.md).
