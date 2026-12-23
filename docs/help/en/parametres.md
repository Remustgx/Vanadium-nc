<!-- words: parameter parameters $ $0 $1 $5 $6 $10 $11 $13 $20 $21 $22 $23 $27 $30 $31 $32 $100 $110 $120 $130 grbl board setting invert direction limit switch -->
# $ parameters: the settings of the board

MACHINE › **PARAMETERS**. These settings are **in the GRBL board**. They stay with it if you change computers.

![The PARAMETERS page](../img/en-params.png)

1. **GRBL $$**: the full list.
2. **MOTORS**: steps, speed and acceleration, with the curve. See [MOTORS](moteurs.md).
3. **READ** reads the board again.
4. **WRITE (n)** sends the n changed values, **CANCEL** forgets them.
5. **EXPORT**: a copy in a file. **Do it before changing anything.**
6. **WITHOUT / WITH** end switches: sets $20, $21 and $22 at once.
7. The settings, one per line.

⚠ WRITE goes without a confirmation. Change **one thing at a time**, then try.

## "I have this problem"

| What you see | Look at |
|---|---|
| An axis goes the wrong way | $3: tick that axis |
| Homing goes to the wrong side | $23: change that axis |
| The part has the wrong size | $100, $101, $102 (steps per mm) |
| The motor whistles or loses steps | $110 to $122: lower them |
| Alarm as soon as the power is on | $5, or a stuck switch: [DIAGNOSTIC](diagnostic.md) |
| The probe is always triggered | $6 |
| error:5 when you do ZERO RET | $22 is at 0 |
| ALARM:8 while homing | $27: raise it |
| The spindle turns too fast or too slow | $30: the speed at full power |

## Motor signals

| $ | Role | Advice |
|---|---|---|
| $0 | Length of a step pulse | 10 µs suits almost every machine |
| $1 | Delay before the motors are released | 255 = always held: Z does not drop |
| $2 | Invert the step signal | rarely useful |
| $3 | Invert the direction of an axis | tick the axis that goes the wrong way |
| $4 | Invert the driver enable signal | if the motors stay loose |
| $5 | Invert the limit switches | depends on the wiring |
| $6 | Invert the probe | depends on the wiring |

## Path and reports

| $ | Role | Advice |
|---|---|---|
| $10 | What the board reports | leave the value as it is |
| $11 | Speed in the corners | 0.01; larger = faster, softer corners |
| $12 | Precision of the arcs | 0.002 |
| $13 | Reports in inches | leave it at **0** |

## Limits and homing

| $ | Role | Advice |
|---|---|---|
| $20 | Refuse to go beyond the travel | 1, if homing is on |
| $21 | Stop when a switch is hit | 1, with clean cables |
| $22 | Homing | 1, if you have switches |
| $23 | Side of the homing | ticked = toward the negative |
| $24 | Slow speed, for precision | 25 to 50 mm/min |
| $25 | Search speed | start low: 500 mm/min |
| $26 | Switch debounce | 25 ms |
| $27 | Pull-off from the switch | 1 to 3 mm |

## Spindle

| $ | Role | Advice |
|---|---|---|
| $30 | Speed at 100 % | the real top speed of your spindle |
| $31 | Lowest speed | 0, or the minimum of the spindle |
| $32 | Laser mode | **0** for a mill |

## X, Y, Z axes

| $ | Role |
|---|---|
| $100 to $102 | Steps per mm: measure with [CALIBRATION](ecran-machine.md#calibration) |
| $110 to $112 | Max speed, in mm/min |
| $120 to $122 | Acceleration, in mm/s² |
| $130 to $132 | Travel of the machine, in mm |

**grblHAL** has many more settings: the page shows the name given by the board. **FluidNC** has no numbers: see [MACHINE](ecran-machine.md#parameters). **Mach3 board**: see [Mach3 USB board](type-mach3.md).

See also: [SETTING](reglages.md), [$ commands](commandes.md), [Alarms](alarmes.md).
