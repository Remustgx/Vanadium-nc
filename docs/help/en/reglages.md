<!-- words: setting settings options preferences language units folder shortcuts keyboard keys spindle travel warm-up pause default handwheel density -->
# SETTING: the settings of the software

MACHINE › **SETTING**. These settings stay on the computer. Those of the board are in [PARAMETERS](parametres.md).

![The top of the SETTING page](../img/en-setting.png)

1. **EXPORT / IMPORT**: put everything in a `.vanadium` file (settings, tools, macros). Do it before changing computers.
2. **Machine type**.
3. **Language** of the texts. The buttons stay in English.
4. **MM / INCH**: the display.
5. **Travel** and **spindle**: AUTO reads them from the board.

**New to this?** Choose the machine type and the language. Leave the rest as it is.

## Machine and display

| Setting | What it changes | At first |
|---|---|---|
| Machine type | The pages and tools shown | asked at the 1st connection |
| X display (lathe) | DIA or RAY (radius), on the screen only | DIA |
| Mode keys | The pages on the left or on the right | LEFT |
| Display units | MM or INCH, on the screen only | MM |
| Machine travel | Used to warn when a program leaves the table | AUTO |
| Spindle min / max | The speeds allowed | AUTO |
| Rotary axis | CONTINUOUS turns without end, LIMITED has two stops | CONTINUOUS |
| Screen density | The size of the touch buttons | set by the screen |

## Folders

- **Program folder**: what LIST PROG shows.
- **Shop data folder**: counters, wear, maintenance, history. Change it only if the disk is read-only.

## Moves

| Setting | What it changes | At first |
|---|---|---|
| Rapid speed | The estimated time, not the machine | 3000 mm/min |
| Tool change position | Where the machine goes at M6, in machine coordinates | −2, −2, −2 |
| Safe Z for the restart | The height of RESTART before it moves in X Y | −2 |
| Approach clearance | Where RESTART goes from rapid to slow feed | 5 mm |
| Jog feed | The speed of the buttons and arrows | 1000 mm/min |
| Handwheel feed | The speed of the wheel | 600 mm/min |
| Handwheel stop | The delay before stopping once the wheel is still | 100 ms |
| GO TO margin | The distance kept from the end of the travel | 2 mm |

⚠ The tool change position is in **machine** coordinates. Go to the right place first, then **TAKE CURRENT POSITION**.

## Tool change and spindle

- **Native M6**: the board changes the tool itself. Otherwise VANADIUM guides the change. Only available if the board reports it.
- **Warm-up**: offered after 4 h without the spindle, 2 min per step. OFF to stop seeing it.

## Return from a pause

After a jog during a FEED HOLD, CYCLE START goes back to the part:

- **Z clearance** (5 mm): the height where the descent becomes slow.
- **Slow Z feed** (100 mm/min): the speed of that last bit.
- **Spindle spin-up** (3 s): the wait before touching the part again. Use more for a big spindle.

## Start-up, updates

- **CHECK** looks for a new version, **INSTALL** installs it. Refused during a program.
- **ZERO RET lamp**: a reminder that homing is not done.

## Keyboard shortcuts

Touch a box, then press the new key. **SHOW** writes the shortcuts on the buttons, **DEFAULTS** brings back the original ones. A red line warns when two actions share a key.

See also: [MACHINE](ecran-machine.md), [Safety](securite.md).
