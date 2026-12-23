<!-- words: diagnostic input output inputs outputs switch switches sensor test cable noise in out relay out1 in1 -->
# DIAGNOSTIC: testing the inputs and outputs

MACHINE › **DIAGNOSTIC** shows what the board sees and drives. Open this page when a switch, the probe or the spindle does not react.

![The DIAGNOSTIC page with a Mach3 board](../img/en-diagnostic.png)

1. The **inputs**. Green: active.
2. **×N**: how many times the input changed. **CLEAR ×N** resets it.
3. **TEST THE OUTPUTS** / **STOP THE TEST**.
4. The **outputs**, to switch on and off one by one.
5. The **speed** sent to the spindle.
6. The **board**: version, state, answers, last alarm.

With a GRBL board you see **functions** (X limit, probe, door), not pin numbers: GRBL does not give them.

## Checking a switch

1. Press it **by hand**. The box must turn green.
2. Let go. It must go off, and ×N must go up.
3. It is green without you touching it: the signal is reversed. Change **Active low** (Mach3), `$5` for the limit switches or `$6` for the probe (GRBL).
4. ×N goes up by itself: the cable picks up noise. Move it away from the spindle cable, or use a shielded one.
5. Nothing happens: check the cable, then the input number you chose.

## Testing an output

⚠ The spindle can start and a laser can light. **Remove the tool**, keep a hand on the emergency stop.

1. The machine must be at rest, spindle and coolant off.
2. **TEST THE OUTPUTS**, then touch an output.
3. **STOP THE TEST** switches everything off. Leaving the page does too.

⚠ If the computer or the cable fails during the test, a **GRBL board keeps its outputs on**. Only the emergency stop cuts them.

See also: [Mach3 USB board](type-mach3.md), [$ parameters](parametres.md), [Safety](securite.md).
