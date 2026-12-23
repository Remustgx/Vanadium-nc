<!-- words: motor motors steps per mm acceleration speed s-curve scurve trapezoid jerk ramp tuning vibration stall lose steps khz rate -->
# MOTORS: tuning the motors

MACHINE › PARAMETERS › **MOTORS** (GRBL) or **MOTORS + S-CURVE** (Mach3 board).

![The motors page](../img/en-motors.png)

1. The motors tab.
2. The **axis** being set.
3. **Copy** its steps, speed and acceleration to another axis.
4. **Steps per mm**, max speed, acceleration.
5. **TRAPEZOID** or **S-CURVE**, and the progressive ramp in ms.
6. The **limit of the board** with these settings. It is not the limit of the motor: it can lose steps well before.
7. The **curve** of a test move. Red line: the limit of the board.
8. **SAVE** (Mach3) or **WRITE** (GRBL). Nothing changes before that.

## The three settings

- **Steps per mm**: how many pulses to move 1 mm. When wrong, the part has the wrong size.
- **Max speed**: too high, the motor whistles and stops.
- **Acceleration**: too high, the motor loses steps when it starts. Too low, the machine drags and marks the corners.

Working out the steps per mm: **motor steps per turn × microsteps ÷ travel per turn**. Example: 200 × 16 ÷ 5 mm = **640**. Then check with a ruler, [CALIBRATION](ecran-machine.md#calibration) page.

## Finding the right speed

1. Set the steps per mm first.
2. Start with a low speed and acceleration: 1000 mm/min and 100 mm/s².
3. Move back and forth in JOG, without a tool. Go back to the start: the position must be exact.
4. Raise the **speed** little by little. When the motor stalls, go back 30 % lower.
5. Do the same with the **acceleration**.
6. Copy to the other axes, then test each one again: Z is heavier.

## Trapezoid or S-curve?

![With a trapezoid the acceleration comes at once, with an S-curve it comes gently](../img/en-rampes.png)

- **TRAPEZOID**: the shortest. It is what GRBL 1.1 does.
- **S-CURVE**: the machine starts and brakes gently. Fewer shocks, more time.
- **Progressive ramp**: the time the acceleration takes to arrive. Start at 50 ms, raise it until the machine is calm. 500 ms at most.
- ⚠ With a long ramp, FEED HOLD stops **further away**: the page gives the distance.

| Board | S-curve |
|---|---|
| Mach3 USB | done by VANADIUM, one ramp for every axis |
| grblHAL | in the board if it has the jerk setting, axis by axis |
| GRBL 1.1, FluidNC | trapezoid only |

See also: [$ parameters](parametres.md), [Mach3 USB board](type-mach3.md).
