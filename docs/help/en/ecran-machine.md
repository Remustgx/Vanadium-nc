<!-- words: machine parameters settings setting history macros calibration maintenance backup export import squaring fluidnc yaml -->
# MACHINE screen

Settings, history and maintenance, in eight pages. While a program runs, PARAMETERS, SETTING, CURRENT COMMANDS and CALIBRATION are locked.

| I want to… | Page |
|---|---|
| Reverse an axis, set up homing | [PARAMETERS](parametres.md) |
| Set the speed and acceleration of the motors | [PARAMETERS › MOTORS](moteurs.md) |
| Change the language, the folders, the keys | [SETTING](reglages.md) |
| Understand a past alarm | ALARMS |
| Count the parts of a batch | CURRENT COMMANDS |
| Add a macro | MACROS |
| Correct a part that is too big or too small | CALIBRATION |
| Remember to grease the machine | MAINTENANCE |
| Test a switch or an output | [DIAGNOSTIC](diagnostic.md) |

## PARAMETERS

The settings **of the board** ($$). **READ** reads them again, **WRITE (n)** sends the changed values, **CANCEL** drops them, **EXPORT** saves a copy. Each $ is explained in [$ parameters](parametres.md). Writing is only allowed when idle or in alarm.

⚠ These settings change how the machine behaves, and WRITE sends them **without a confirmation**: EXPORT first. A banner points out doubtful values, for example $20=1 without homing.

On **FluidNC**, the page shows the YAML configuration: **READ ($CD)**, **TREE** or **EDITOR**. A changed value applies right away, but is only kept after **SAVE TO BOARD**.

### With or without end switches

At the top of PARAMETERS, **WITHOUT** sets $20, $21 and $22 to 0: no homing asked, but nothing stops an axis at the end of its travel. **WITH** turns homing on ($22). Nothing changes before WRITE. On FluidNC, VANADIUM reads the configuration: one axis with a homing cycle is enough. Mach3 board: see [Mach3 USB board](type-mach3.md).

## SETTING

The settings **of the software**, saved on the computer: machine type, language, folders, jog speeds, keyboard shortcuts. Each option is explained in [SETTING](reglages.md).

## ALARMS

The history of alarms, errors, stops and programs, with a filter. Touch a line for the details; **? HELP** opens the [Alarms and errors](alarmes.md) sheet. **EXPORT CSV**, **CLEAR HISTORY**.

## CURRENT COMMANDS

The present state: positions, active codes, timers, part counters and batch goal, tool, spindle, coolant, **active inputs (Pn)**. When the batch goal is reached, CYCLE START is blocked until the batch is RESET.

## MACROS

Your macros [M100 to M199](m100.md) and those of the software: [M6](m06.md), PROBE START, PROBE END, WARM-UP. The list shows the steps that will run. **DEFAULT** puts the original software macro back.

## CALIBRATION

![Asked 100, measured 98: the board is corrected](../img/en-calibration.png)

![The CALIBRATION page](../img/en-calib.png)

1. The **axis** to measure.
2. The **distance** and the feed. The longer the distance, the better the measure.
3. **MOVE** moves the axis. Mark its position before and after.
4. Type the distance **measured** with the ruler.
5. **APPLY** writes the new value to the board. Do it again to check.
6. **Squaring**: three points and their diagonal give the squareness error between X and Y.

⚠ MOVE and GO P1 / P2 / P3 move the machine **at the current Z height**: clear the tool first.

## MAINTENANCE

Maintenance reminders by hours or days. **DONE** resets the counter and notes it in the history. Maintenance due is shown again, but doesn't block the machine.

## DIAGNOSTIC

The inputs and outputs live, and their test one by one: see [DIAGNOSTIC](diagnostic.md).

See also: [$ commands](commandes.md), [Safety](securite.md), [TOOL](ecran-tool.md).
