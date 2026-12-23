<!-- words: start begin first part steps step by step connect connection beginner procedure -->
# Your first part, step by step

![The seven steps, from CONNECT to CYCLE START](../img/en-etapes.png)

Without a machine, choose **SIMULATION** in step 1: everything works the same, with no risk.

## 1. Connect the board

![The start page](../img/en-start.png)

1. The port: your board shows up in the list when it is plugged in. **MORE…** shows the network and the simulators.
2. The speed: 115200 for almost every board.
3. **CONNECT**.
4. **CONTINUE OFFLINE**: go in without a machine, to write a program.

The first time, choose the machine type: MILL, PLASMA or LATHE.

## 2. Find the origin: ZERO RET

[JOG](ecran-jog.md) page, **ZERO RET** button. The machine goes and touches its switches. ⚠ It moves at once: clear the table first.

No switches? Skip this step. Nothing then stops an axis at the end of its travel.

## 3. Fit the tool

[TOOL](ecran-tool.md) page: check the number and the diameter of the tool. If the program uses several tools, measure them all with **MEASURE**.

## 4. Tell where the part is

[OFFSET](ecran-offset.md#setting-the-work-zero) page: this is the **work zero**.

![The machine and the part each have their own zero](../img/en-zeros.png)

## 5. Load the program

[LIST PROG](ecran-listprog.md) page: **COPY IN…** from the USB key, choose the file, then **LOAD MEMORY**. Look at the drawing: is the part in the right place, the right way round?

## 6. Try it in the air: DRY RUN

[MEMORY](ecran-memory.md#dry-run-try-it-in-the-air) page, **DRY RUN** button. The machine makes the whole path above the part. ⚠ The spindle turns.

## 7. Cut

Set RAPIDS to 25 %, keep a hand near the emergency stop, then **CYCLE START**.

- Something worries you: **FEED HOLD**.
- A danger: the **E-STOP** button of the machine. See [Safety](securite.md).

See also: [Reading the screen](interface.md).
