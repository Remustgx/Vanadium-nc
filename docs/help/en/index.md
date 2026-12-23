<!-- words: help home contents -->
# VANADIUM NC help

Press **HELP** on any screen: help opens on that screen. In **EDIT** and **MEMORY**, HELP opens the sheet of the code on the cursor line (G83, M6…). Search a code or a word in the field at the top: "83", "G83" or "peck" find G83.

## Start here

- [Your first part, step by step](demarrage.md)
- [Reading the screen](interface.md): the colors, the buttons

## I want to…

| I want to… | Sheet |
|---|---|
| Tell where the part is | [Setting the work zero](ecran-offset.md#setting-the-work-zero) |
| Measure my tools | [Measuring the tools](ecran-tool.md#measuring-the-tools) |
| Try without cutting | [DRY RUN](ecran-memory.md#dry-run-try-it-in-the-air) |
| Go on after a stop | [Restart in the middle](ecran-memory.md#restart-in-the-middle) |
| Leave an alarm | [Alarms and errors](alarmes.md#leaving-an-alarm) |
| Tune my motors | [MOTORS](moteurs.md#finding-the-right-speed) |
| Find out why a switch does not answer | [DIAGNOSTIC](diagnostic.md#checking-a-switch) |

**Printing the help:** the **PDF** button, at the top of this window, puts every sheet in one file.

## Screens

- [MEMORY](ecran-memory.md): run, follow and restart a program
- [EDIT](ecran-edit.md): write and check a program
- [MDI](ecran-mdi.md): a few lines by hand
- [JOG](ecran-jog.md): move the machine, handwheel, ZERO RET
- [OFFSET](ecran-offset.md): work offsets G54 to G59
- [TOOL](ecran-tool.md): tool table, lengths, wear
- [VPS](ecran-vps.md): probing and toolpaths without writing G-code
- [WORK PLAN](vps-plan.md): a whole part in one program, with the simulation
- [VPS: the 14 templates](vps-parcours.md): pocket, contour, holes, engraving, DXF/SVG drawing, dimension by dimension
- [LIST PROG](ecran-listprog.md): programs of the machine, USB copy
- [MACHINE](ecran-machine.md): settings, history, macros, calibration, maintenance

## Setting up the machine

- [SETTING](reglages.md): the settings of the software, one by one
- [$ parameters](parametres.md): the settings of the board, and "I have this problem"
- [MOTORS](moteurs.md): steps per mm, speed, acceleration, S-curve
- [DIAGNOSTIC](diagnostic.md): testing the inputs and outputs

## Machine types (experimental)

- [Plasma](type-plasma.md): torch, piercing, height (THC)
- [Lathe](type-tour.md): X in diameter, threading
- [Tool changer](type-atc.md): RapidChange on FluidNC
- [Mach3 USB board](type-mach3.md): connection, axis settings, Mach3 profile

## Safety and commands

- [Safety](securite.md): stopping, limits, first run, what VANADIUM doesn't protect from
- [$ commands and overrides](commandes.md): $H, $X, $$, FEED HOLD, FEED %, RAPIDS %

## When something goes wrong

- [Alarms and errors](alarmes.md): ALARM:1, error:33… what they mean and what to do
- Danger: the machine's **E-STOP** button first. See [Safety](securite.md).
- **FEED HOLD** stops the axes. Once stopped, you may jog; CYCLE START goes back to the stop point and resumes.
- **RESET** stops everything and cancels the program.

## G codes

The codes GRBL, grblHAL or FluidNC run, and those VANADIUM **emulates** (translated before sending). Each sheet has a **Support** table per controller.

### Motion

| Code | What it does |
|---|---|
| [G0](g00.md) | Rapid move |
| [G1](g01.md) | Straight feed move |
| [G2 / G3](g02.md) | Arc clockwise / counter-clockwise |
| [G4](g04.md) | Dwell |
| [G5 / G5.1](g05.md) | Splines (grblHAL) |
| [G38.2 … G38.5](g38.md) | Probing |

### Planes, units, distances, feed

| Code | What it does |
|---|---|
| [G17 / G18 / G19](g17.md) | XY / XZ / YZ plane |
| [G20 / G21](g20.md) | Inches / millimetres |
| [G90 / G91 / G91.1](g90.md) | Absolute / incremental, arc centres |
| [G93 / G94 / G95](g93.md) | Inverse time / per minute / per revolution |
| [G61](g61.md) | Exact path |

### Offsets and positions

| Code | What it does |
|---|---|
| [G10](g10.md) | Write an offset or a tool (L1 L2 L10 L11 L20) |
| [G28 / G30](g28.md) | Stored positions |
| [G53](g53.md) | Machine coordinates |
| [G54 … G59.3](g54.md) | Work offsets |
| [G92 / G92.1](g92.md) | Temporary offset |
| [G50 / G51](g50.md) | Scaling (grblHAL) |

### Tool

| Code | What it does |
|---|---|
| [G40 / G41 / G42](g40.md) | Cutter compensation (emulated) |
| [G43 / G43.1 / G43.2 / G49](g43.md) | Tool length |

### Drilling cycles

| Code | What it does |
|---|---|
| [G73](g73.md) | Chip breaking |
| [G81](g81.md) | Drilling |
| [G82](g82.md) | Drilling with dwell |
| [G83](g83.md) | Peck drilling |
| [G85 / G86 / G89](g85.md) | Boring |
| [G80](g80.md) | Cancel cycle |
| [G98 / G99](g98.md) | Return between holes |

### Lathe (grblHAL)

| Code | What it does |
|---|---|
| [G7 / G8](g07.md) | X as diameter / radius |
| [G33 / G76](g33.md) | Threading |
| [G96 / G97](g96.md) | Constant surface speed |

### Special

| Code | What it does |
|---|---|
| [G47](g47.md) | Text engraving (emulated) |
| [G65 / G66 / G67](g65.md) | Macro call (grblHAL) |
| [Unsupported codes](non-supportes.md) | G84, G12, G68, G52, G64… and what to do instead |

## M codes

| Code | What it does |
|---|---|
| [M0 / M1 / M60](m00.md) | Program stops |
| [M2 / M30](m02.md) | Program end |
| [M3 / M4 / M5](m03.md) | Spindle clockwise / counter-clockwise / stop |
| [M6](m06.md) | Tool change |
| [M7 / M8 / M9](m07.md) | Coolant |
| [M48 … M53, M56](m48.md) | Overrides, parking |
| [M61](m61.md) | Set the tool in place |
| [M62 … M68](m62.md) | Inputs / outputs |
| [M70 … M73](m70.md) | Save / restore the modal state |
| [M98 / M99](m98.md) | Subprograms |
| [M100 … M199](m100.md) | VANADIUM macros |

---
*GRBL doesn't know every Haas code: VANADIUM emulates part of them (drilling cycles, M6, cutter compensation…). Each sheet says what really happens on your board.*
