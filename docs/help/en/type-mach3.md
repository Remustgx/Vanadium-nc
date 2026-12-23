<!-- mots: mach3 rnr usb a720 rnrmotion board axes xml profile motors ports pins -->
# Mach3 USB board (RNR)

⚠ **Experimental**: only tried with the simulator, never on a real board. First try with the **motors off**, then without a tool, hand on a **wired emergency stop that cuts the power of the motors**.

For the USB boards sold with Mach3 and the `RnRMotion.dll` plugin (USB `a720:f803`). The board keeps no settings and does not know G-code: VANADIUM works out every move. Mach3 must be closed.

## First connection

1. Plug the board in, choose the port **MACH3 USB (RNR)**, then CONNECT. On Linux, AUTHORIZE the first time. Without a board: **SIMULATION Mach3 USB**.
2. Open MACHINE › PARAMETERS. **IMPORT MACH3** converts the `.xml` profile of the Mach3 folder (often `C:\Mach3\Mach3Mill.xml`): axes, speeds, accelerations, travels, inputs, outputs, spindle. Without a profile, fill the page in by hand. The page works without the board too. Settings saved in simulation still have to be checked and SAVED with the real board.
3. Check every value (those that change have a yellow frame), then **SAVE**. Before that, no move is accepted.
4. Motors off, press each switch and the emergency stop: the **INPUTS** tab or the [DIAGNOSTIC](diagnostic.md) page must show them.
5. Motors on, jog 1 mm on each axis: direction and distance must be right. Only then, ZERO RET.

## The four tabs

**MOTORS + S-CURVE**: see [MOTORS](moteurs.md).

### INPUTS

![The INPUTS tab](../img/en-inputs.png)

1. The inputs **active now**. Press each switch to see it appear.
2. The input of the **homing** switch of each axis. Three axes can share one input.
3. The **limit +** switch, if you have one.
4. The **limit −** switch.
5. The **probe**.
6. The **emergency stop**.

**Active low**: tick it if the input is active while nobody touches the switch.

### OUTPUTS + SPINDLE

![The OUTPUTS + SPINDLE tab](../img/en-outputs.png)

1. The output that **starts the spindle**. M4 is for turning in reverse.
2. **Flood** and **mist**.
3. **0-10 V / PWM**: the speed goes through the AVI terminal. **ON / OFF**: the spindle only starts and stops.
4. The speed at **100 %**: the one of your spindle at 10 V.

⚠ Before wiring the drive, measure the AVI terminal with a multimeter: 0 V when stopped, about 5 V at half speed, 10 V at full speed.

### HOMING + LIMITS

![The HOMING + LIMITS tab](../img/en-homing.png)

1. Which **side** the switch is on: X − or X +, axis by axis.
2. The input chosen in INPUTS.
3. The **search speed**, then the slow measuring speed. Start low.
4. The **pull-off** from the switch.

If the axis moves away from the switch: stop everything, then change its side. If JOG goes the wrong way too, change **Reversed** in MOTORS instead.

## With or without end switches

- **Without switches**: leave “—” in the Homing column. No homing is asked and the machine is not locked at the connection. ⚠ Nothing stops an axis at the end of its travel, and the machine position starts from zero again at each power-up: set the work zero again.
- **When you fit the switches**: choose their input (IN…) and the homing direction, SAVE, then ZERO RET. You can fit one axis at a time.
- “Refuse programs beyond the travel” only acts on the axes with a switch, after homing.

## Backup, another computer

- **EXPORT** copies the machine to a `.vcnc` file, to keep on a USB key. **IMPORT** takes it back.
- MACHINE › SETTING › **EXPORT** (`.vanadium` file) holds the machine too, with everything else: tools, macros, preferences.
- The work offsets are not in the `.vcnc` file.

## S-curve (gradual acceleration)

In the MOTORS + S-CURVE tab: **TRAPEZOID** or **S-CURVE**, with a ramp up to 500 ms. The drawing and the method are in [MOTORS](moteurs.md#trapezoid-or-s-curve).

- The path and the speed in corners do not change. The program takes a little longer.
- ⚠ FEED HOLD stops a little further. The emergency stop and RESET are not smoothed.
- Set speeds and accelerations in TRAPEZOID first, then switch to S-CURVE.

## Safety

⚠ The board does not watch the computer: if it crashes, the spindle may keep turning. RESET goes through USB, it does not replace the wired emergency stop.

The computer must stay awake during a program: turn sleep off.

## Limits

- Axes X, Y, Z and A; motors in the order X, Y, Z, A. No homing of A.
- Some boards keep the position they are given, others ignore it and start again from 0 after a RESET. VANADIUM NC follows the position itself in both cases. If the counters do not settle: ALARM 91, run ZERO RET again.
- The exact reaction of the board to the limit switches is not confirmed.
- Not the other Mach3 boards (Ethernet, parallel port, another plugin).
- No plasma THC and no lathe threading with this board.

Mach3 is a trademark of its owner. VANADIUM NC is not affiliated with Mach3 nor endorsed by it: the name only tells which boards work.

The board protocol comes from the free project GRBL2MACH (`github.com/manuprendlair/GRBL2MACH`). The notes of the free project BreakoutCNC (`github.com/rolanddd-hu/BreakoutCNC`) are used to compare. Thank you to their authors.

See also: [MACHINE](ecran-machine.md), [Alarms](alarmes.md), [Safety](securite.md).
