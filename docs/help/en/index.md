<!-- words: help home contents -->
# VANADIUM NC help

Press **HELP** on any screen: help opens on that screen. In **EDIT** and **MEMORY**, HELP opens the sheet of the code on the cursor line (G83, M6…). Search a code or a word in the field at the top: "83", "G83" or "peck" find G83.

## Screens

- [MEMORY](ecran-memory.md): run, follow and restart a program
- [EDIT](ecran-edit.md): write and check a program
- [MDI](ecran-mdi.md): a few lines by hand
- [JOG](ecran-jog.md): move the machine, handwheel, ZERO RET
- [OFFSET](ecran-offset.md): work offsets G54 to G59
- [TOOL](ecran-tool.md): tool table, lengths, wear

## G codes

| Code | What it does |
|---|---|
| [G0](g00.md) | Rapid move |
| [G1](g01.md) | Straight feed move |
| [G2 / G3](g02.md) | Clockwise / counterclockwise arc |
| [G81](g81.md) | Drilling |
| [G82](g82.md) | Drilling with dwell |
| [G83](g83.md) | Peck drilling |

## M codes

| Code | What it does |
|---|---|
| [M3 / M4 / M5](m03.md) | Spindle clockwise / counterclockwise / stop |
| [M6](m06.md) | Tool change |

## When something goes wrong

- [Alarms and errors](alarmes.md): ALARM:1, error:33… what they mean and what to do
- **FEED HOLD** stops at once. Once stopped, you may jog; CYCLE START goes back to the stop point and resumes.
- **RESET** stops everything and cancels the program.

---
*GRBL doesn't know every Haas code: VANADIUM emulates part of them (drilling cycles, M6, cutter compensation…). Each sheet says what really happens on your board.*
