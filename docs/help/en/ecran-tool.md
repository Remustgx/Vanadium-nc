<!-- words: tool table length H diameter wear teeth life measure reference collision holder er collet flutes stick-out shank -->
# TOOL screen

The tool table: how big each tool is.

![The TOOL screen](../img/en-tool.png)

1. The **number**: the one of the program. T3 in the program = line 3.
2. The **diameter** and its **wear**: for the drawing, VPS and G41 / G42.
3. The **length H** compared with the reference tool, and its wear.
4. **MEASURE**: measure the length.
5. **LOAD M6**: fit this tool, with a guided change.
6. The tool **in the spindle**.
7. **+ ADD TOOL**: new line.
8. The **tool life**: a limit in minutes or in uses. **RESET**: new tool.
9. **RESET REFERENCE**: start all the measures again.
10. **IN THE HOLDER**: length of the **flutes** and **stick-out** of the tool, from the tip to the nut. Only the [WORK PLAN](vps-plan.md#holder-collisions) uses them; the machine and G43 do not. 0 = not checked.

## Measuring the tools

![H is the difference with the reference tool](../img/en-longueur.png)

**Always use the same surface**: a gauge block, or the table with a paper.

1. Fit the first tool. Bring it down in JOG until it touches, then **MEASURE** on its line. It becomes the reference: H = 0.
2. Go up, fit the next tool with **LOAD M6**, touch the **same** surface, **MEASURE**.
3. Go on with the others.
4. Then set the Z0 of the part with **one** measured tool: see [OFFSET](ecran-offset.md#setting-the-work-zero).

⚠ If a tool slips in the collet, measure it again. Otherwise it cuts too deep or not enough.

Only one tool in your program? No need to measure: just set Z0 with it.

See also: [G43](g43.md), [M6](m06.md), [plasma](type-plasma.md), [changer](type-atc.md).
