#!/usr/bin/env python3
"""Images of the HELP sheets, in both languages (needs Pillow).

  vanadium-nc --capture /tmp/help help   # the screens
  docs/help/images.py /tmp/help          # numbers on the screens, and the drawings
"""
import math
import os
import sys
from multiprocessing import Pool

from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
FONTS = os.path.join(HERE, "../../assets/polices")
BG, CARD, LINE, TEXT, DIM = "#0C1117", "#1A222C", "#3A4756", "#EEF2F6", "#A3B0BE"
BLUE, GREEN, AMBER, VIOLET, RED = "#4FA6E0", "#3DBB72", "#F0B429", "#A48BE8", "#E45757"
STEEL, PART = "#7F93A8", "#4A3B28"
S = 3  # drawn 3 times larger, then reduced: smooth lines


def font(size, kind="Barlow-Medium"):
    return ImageFont.truetype(os.path.join(FONTS, kind + ".ttf"), int(size * S))


class Draw:
    def __init__(self, w, h):
        self.im = Image.new("RGB", (w * S, h * S), BG)
        self.d = ImageDraw.Draw(self.im)

    def rect(self, x0, y0, x1, y1, fill=None, line=None, w=2, r=6):
        self.d.rounded_rectangle([x0 * S, y0 * S, x1 * S, y1 * S], r * S, fill, line, w * S)

    def line(self, pts, c=TEXT, w=3, dash=0):
        pts = [(x * S, y * S) for x, y in pts]
        if not dash:
            self.d.line(pts, c, int(w * S), joint="curve")
            return
        for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
            n = max(1, int(math.hypot(x1 - x0, y1 - y0) / (dash * S)))
            for i in range(0, n, 2):
                a, b = i / n, min(1, (i + 1) / n)
                self.d.line([(x0 + (x1 - x0) * a, y0 + (y1 - y0) * a),
                             (x0 + (x1 - x0) * b, y0 + (y1 - y0) * b)], c, int(w * S))

    def head(self, x, y, ang, c, s=11):
        p = [(x, y)] + [(x - s * math.cos(ang + k), y - s * math.sin(ang + k)) for k in (0.45, -0.45)]
        self.d.polygon([(a * S, b * S) for a, b in p], c)

    def arrow(self, x0, y0, x1, y1, c=TEXT, w=3, both=False, dash=0):
        a = math.atan2(y1 - y0, x1 - x0)
        e = 7
        self.line([(x0 + (e * math.cos(a) if both else 0), y0 + (e * math.sin(a) if both else 0)),
                   (x1 - e * math.cos(a), y1 - e * math.sin(a))], c, w, dash)
        self.head(x1, y1, a, c)
        if both:
            self.head(x0, y0, a + math.pi, c)

    def circle(self, x, y, r, fill=None, line=None, w=3):
        self.d.ellipse([(x - r) * S, (y - r) * S, (x + r) * S, (y + r) * S], fill, line, int(w * S))

    def arc(self, x, y, r, a0, a1, c=TEXT, w=3, arrow=False):
        """Degrees, counter-clockwise seen on the screen (y up)."""
        n = 60
        p = [(x + r * math.cos(math.radians(a0 + (a1 - a0) * i / n)),
              y - r * math.sin(math.radians(a0 + (a1 - a0) * i / n))) for i in range(n + 1)]
        self.line(p, c, w)
        if arrow:
            (xa, ya), (xb, yb) = p[-6], p[-1]
            self.head(xb, yb, math.atan2(yb - ya, xb - xa), c, 14)

    def poly(self, pts, fill, line=None, w=2):
        self.d.polygon([(x * S, y * S) for x, y in pts], fill)
        if line:
            self.line(pts + [pts[0]], line, w)

    def text(self, x, y, t, size=17, c=TEXT, at="lm", bold=False, mono=False):
        f = font(size, "JetBrainsMono-Medium" if mono else "BarlowSemiCondensed-SemiBold" if bold else "Barlow-Medium")
        lines = t.split("\n")
        for i, l in enumerate(lines):
            self.d.text((x * S, (y + (i - (len(lines) - 1) / 2) * size * 1.25) * S), l, c, f, at)

    def num(self, x, y, n, r=17):
        self.circle(x, y, r, AMBER, "#000000", 2)
        self.text(x, y, str(n), r * 1.25, "#000000", "mm", bold=True)

    def tool(self, x, tip, h=90, w=16, c=STEEL, holder=True):
        """Side view of a tool, tip at the bottom."""
        if holder:
            self.rect(x - 22, tip - h - 34, x + 22, tip - h, "#2C3947", LINE, 2, 3)
        self.rect(x - w / 2, tip - h, x + w / 2, tip, c, None, 0, 1)
        for k in range(1, 5):
            y = tip - k * 9
            self.line([(x - w / 2, y), (x + w / 2, y - 6)], "#4B5C6E", 2)

    def save(self, lang, name):
        im = self.im.resize((self.im.width // S, self.im.height // S), Image.LANCZOS)
        store(im, lang, name)


def store(im, lang, name):
    im = im.convert("RGB").quantize(256, Image.Quantize.MEDIANCUT, kmeans=3, dither=Image.Dither.NONE)
    im.save(os.path.join(HERE, "img", f"{lang}-{name}.png"), optimize=True)


# ---- drawings: f(d, t) with t(french, english) ---------------------------------------

def etapes(d, t):
    steps = [("CONNECT", t("brancher\nla carte", "plug in\nthe board"), BLUE),
             ("ZERO RET", t("trouver\nl'origine", "find\nthe origin"), VIOLET),
             ("TOOL", t("monter et\nmesurer l'outil", "fit and\nmeasure the tool"), STEEL),
             ("OFFSET", t("dire où est\nla pièce", "tell where\nthe part is"), STEEL),
             ("LIST PROG", t("charger\nle programme", "load\nthe program"), STEEL),
             ("DRY RUN", t("essayer\nen l'air", "try it\nin the air"), AMBER),
             ("CYCLE START", t("usiner", "cut"), GREEN)]
    for i, (a, b, c) in enumerate(steps):
        x = 14 + i * 140
        d.rect(x, 46, x + 124, 166, CARD, c, 3)
        d.num(x + 62, 34, i + 1)
        d.text(x + 62, 80, a, 20, c if c != STEEL else TEXT, "mm", bold=True)
        d.text(x + 62, 124, b, 15, DIM, "mm")
        if i < 6:
            d.arrow(x + 125, 106, x + 140, 106, DIM, 3)


def couleurs(d, t):
    rows = [("IDLE", BLUE, t("Prête", "Ready"), t("La machine attend. Tu peux jogger, régler, lancer.", "The machine waits. You can jog, set up, start.")),
            ("RUN", GREEN, t("En marche", "Running"), t("Un programme bouge la machine. Garde tes mains loin.", "A program moves the machine. Keep your hands away.")),
            ("HOLD", AMBER, t("En pause", "On hold"), t("Les axes sont arrêtés. La broche peut encore tourner !", "The axes are stopped. The spindle may still turn!")),
            ("JOG / HOME", VIOLET, t("À la main", "By hand"), t("Jog ou homing : c'est toi qui la fais bouger.", "Jog or homing: you make it move.")),
            ("ALARM", RED, t("Bloquée", "Locked"), t("Trouve la cause d'abord, puis RESET et ZERO RET.", "Find the cause first, then RESET and ZERO RET."))]
    for i, (s, c, a, b) in enumerate(rows):
        y = 14 + i * 62
        d.rect(14, y, 200, y + 50, c, None, 0, 8)
        d.text(107, y + 25, s, 23, "#000000", "mm", bold=True)
        d.text(222, y + 25, a, 21, c, bold=True)
        d.text(350, y + 25, b, 18, TEXT)


def zeros(d, t):
    d.rect(30, 50, 600, 390, "#141B23", LINE, 3)
    d.text(44, 72, t("table de la machine, vue du dessus", "machine table, seen from above"), 16, DIM)
    for x, y, g in [(110, 210, "G54"), (370, 226, "G55")]:
        d.rect(x, y, x + 170, y + 110, PART, "#8B6B40", 3, 2)
        d.text(x + 85, y + 40, t("pièce", "part"), 18, "#D9BC90", "mm")
        d.arrow(x, y + 110, x + 62, y + 110, RED, 4)
        d.arrow(x, y + 110, x, y + 48, GREEN, 4)
        d.circle(x, y + 110, 9, AMBER, "#000000", 2)
        d.text(x + 4, y + 134, g + "  X0 Y0", 18, AMBER, bold=True)
    d.arrow(588, 62, 122, 313, STEEL, 2, dash=8)
    d.arrow(588, 62, 377, 327, STEEL, 2, dash=8)
    d.circle(590, 60, 11, BLUE, "#000000", 2)
    d.circle(650, 90, 11, BLUE, "#000000", 2)
    d.text(672, 90, t("Zéro machine", "Machine zero"), 22, BLUE, bold=True)
    d.text(650, 146, t("Un coin fixe de la machine.\nZERO RET le retrouve\nà chaque démarrage.", "A fixed corner of the machine.\nZERO RET finds it again\nat each start."), 17, DIM)
    d.circle(650, 232, 11, AMBER, "#000000", 2)
    d.text(672, 232, t("Zéro pièce (G54, G55…)", "Work zero (G54, G55…)"), 22, AMBER, bold=True)
    d.text(650, 288, t("Le coin de TA pièce.\nC'est toi qui le choisis,\npage OFFSET.", "The corner of YOUR part.\nYou choose it,\non the OFFSET page."), 17, DIM)
    d.text(650, 362, t("Le programme compte toujours\nà partir du zéro pièce.", "The program always counts\nfrom the work zero."), 17, TEXT)


def zeropiece(d, t):
    for i, title in enumerate([t("1. X : côté gauche", "1. X: left side"), t("2. Y : côté avant", "2. Y: front side"), t("3. Z : dessus", "3. Z: top")]):
        x = 14 + i * 326
        d.rect(x, 12, x + 312, 372, CARD, LINE)
        d.text(x + 16, 38, title, 22, AMBER, bold=True)
    # X: seen from above
    d.text(30, 66, t("vue du dessus", "seen from above"), 15, DIM)
    d.rect(150, 100, 300, 250, PART, "#8B6B40", 3, 2)
    d.circle(119, 175, 30, "#5E7286", TEXT, 2)
    d.circle(119, 175, 3, TEXT)
    d.arrow(50, 175, 86, 175, BLUE, 4)
    d.line([(119, 212), (119, 262)], DIM, 2)
    d.line([(150, 252), (150, 262)], DIM, 2)
    d.arrow(119, 258, 150, 258, AMBER, 2, both=True)
    d.text(134, 280, t("3 mm = rayon", "3 mm = radius"), 16, AMBER, "mm")
    d.text(170, 330, t("Fraise Ø 6 : WORK X\nSET puis  -3", "Ø 6 tool: WORK X\nSET then  -3"), 19, TEXT, "mm")
    # Y
    d.text(356, 66, t("vue du dessus", "seen from above"), 15, DIM)
    d.rect(420, 90, 570, 190, PART, "#8B6B40", 3, 2)
    d.circle(495, 221, 30, "#5E7286", TEXT, 2)
    d.circle(495, 221, 3, TEXT)
    d.arrow(495, 292, 495, 254, BLUE, 4)
    d.line([(532, 221), (596, 221)], DIM, 2)
    d.line([(572, 190), (596, 190)], DIM, 2)
    d.arrow(590, 190, 590, 221, AMBER, 2, both=True)
    d.text(604, 206, "3", 17, AMBER)
    d.text(496, 330, t("WORK Y\nSET puis  -3", "WORK Y\nSET then  -3"), 19, TEXT, "mm")
    # Z: side view
    d.text(682, 66, t("vue de côté", "side view"), 15, DIM)
    d.rect(720, 236, 930, 292, PART, "#8B6B40", 3, 2)
    d.rect(735, 230, 905, 236, TEXT, None, 0, 1)
    d.tool(825, 229, 80, 20)
    d.arrow(880, 130, 880, 212, BLUE, 4)
    d.text(716, 206, t("papier", "paper"), 16, TEXT)
    d.text(822, 330, t("Le papier frotte à peine :\nWORK Z  ZERO", "The paper just drags:\nWORK Z  ZERO"), 19, TEXT, "mm")


def longueur(d, t):
    base = 220
    d.rect(20, 300, 620, 350, PART, "#8B6B40", 3, 2)
    d.text(320, 326, t("pièce", "part"), 18, "#D9BC90", "mm")
    d.line([(20, base), (640, base)], AMBER, 2, 9)
    for x, n, dh, h, c in [(110, "T1", 0, "H = 0", TEXT), (320, "T2", -38, "H = -4.2", BLUE), (500, "T3", 62, "H = +11.35", GREEN)]:
        d.tool(x, base + dh, 120 + dh, 18)
        d.text(x, 36, n, 24, c, "mm", bold=True)
        if dh:
            d.line([(x, base + dh), (x + 56, base + dh)], c, 2)
            d.arrow(x + 48, base, x + 48, base + dh, c, 3)
            d.text(x + 60, base + dh / 2, h, 17, c, mono=False, bold=True)
        else:
            d.text(x + 20, base + 22, h, 17, c, bold=True)
    d.text(660, 52, t("T1 = outil de référence", "T1 = reference tool"), 20, AMBER, bold=True)
    d.text(660, 108, t("Le premier outil mesuré.\nSa longueur devient H = 0.", "The first tool measured.\nIts length becomes H = 0."), 17, DIM)
    d.text(660, 190, t("T2 est plus court : H négatif.\nT3 est plus long : H positif.", "T2 is shorter: negative H.\nT3 is longer: positive H."), 18, TEXT)
    d.text(660, 280, t("Au changement d'outil, VANADIUM\ncorrige Z tout seul :\nla pointe arrive toujours\nà la même place.", "At the tool change, VANADIUM\ncorrects Z by itself:\nthe tip always ends up\nat the same place."), 17, DIM)


def dryrun(d, t):
    d.rect(30, 230, 640, 320, PART, "#8B6B40", 3, 2)
    path = [(60, 170), (110, 170), (110, 262), (270, 262), (270, 200), (380, 200), (380, 282), (560, 282), (560, 170), (610, 170)]
    d.line(path, STEEL, 3, 8)
    d.line([(x, y - 110) for x, y in path], GREEN, 5)
    d.arrow(600, 282, 600, 174, AMBER, 3, both=True)
    d.text(612, 206, "+10 mm", 18, AMBER, bold=True)
    d.line([(560, 282), (606, 282)], AMBER, 1)
    d.line([(690, 70), (740, 70)], GREEN, 5)
    d.text(752, 70, "DRY RUN", 21, GREEN, bold=True)
    d.text(690, 116, t("Le même trajet, au-dessus\nde la pièce.", "The same path, above\nthe part."), 17, DIM)
    d.line([(690, 172), (740, 172)], STEEL, 3, 8)
    d.text(752, 172, t("Le vrai trajet", "The real path"), 21, STEEL, bold=True)
    d.text(690, 250, t("⚠ La broche tourne.\nLes lignes G53 ne sont\npas remontées.", "⚠ The spindle turns.\nG53 lines are not\nraised.").replace("⚠", "!"), 18, AMBER)
    d.text(46, 304, t("pièce", "part"), 17, "#D9BC90")


def arrets(d, t):
    cols = [(t("Bouton E-STOP", "E-STOP button"), RED, t("câblé sur la machine", "wired to the machine")), ("FEED HOLD", AMBER, t("à l'écran", "on the screen")), ("RESET", STEEL, t("à l'écran", "on the screen"))]
    rows = [(t("Les axes", "The axes"), [(t("courant coupé", "power cut"), GREEN), (t("s'arrêtent en douceur", "stop smoothly"), GREEN), (t("s'arrêtent net", "stop at once"), GREEN)]),
            (t("La broche", "The spindle"), [(t("coupée si câblée", "cut if wired"), GREEN), (t("CONTINUE DE TOURNER", "KEEPS TURNING"), RED), (t("arrêt demandé", "asked to stop"), GREEN)]),
            (t("Le programme", "The program"), [(t("perdu", "lost"), RED), (t("gardé", "kept"), GREEN), (t("annulé", "cancelled"), RED)]),
            (t("La position", "The position"), [(t("perdue", "lost"), RED), (t("gardée", "kept"), GREEN), (t("perdue si ça bougeait", "lost if it was moving"), AMBER)]),
            (t("Si l'ordinateur fige", "If the computer freezes"), [(t("marche toujours", "still works"), GREEN), (t("NE MARCHE PAS", "DOES NOT WORK"), RED), (t("NE MARCHE PAS", "DOES NOT WORK"), RED)]),
            (t("Pour repartir", "To go on"), [("ZERO RET", TEXT), ("CYCLE START", TEXT), (t("ZERO RET si perdu", "ZERO RET if lost"), TEXT)])]
    for i, (a, c, b) in enumerate(cols):
        x = 220 + i * 258
        d.rect(x, 12, x + 246, 74, c, None, 0, 8)
        d.text(x + 123, 34, a, 22, "#000000", "mm", bold=True)
        d.text(x + 123, 58, b, 15, "#000000", "mm")
    for j, (a, cells) in enumerate(rows):
        y = 84 + j * 48
        d.rect(12, y, 982, y + 42, CARD, None, 0, 4)
        d.text(24, y + 21, a, 18, TEXT, bold=True)
        for i, (b, c) in enumerate(cells):
            d.text(220 + i * 258 + 123, y + 21, b, 18, c, "mm", bold=True)


def percage(d, t):
    names = [("G81", t("d'un seul coup", "in one go"), t("trou peu profond", "shallow hole")), ("G73", t("recule un peu à chaque palier", "backs up a little each step"), t("casse le copeau", "breaks the chip")), ("G83", t("ressort à R à chaque palier", "comes out to R each step"), t("vide le copeau : trou profond", "clears the chip: deep hole"))]
    top, bot, r = 150, 320, 118
    for i, (g, a, b) in enumerate(names):
        x = 14 + i * 326
        d.rect(x, 12, x + 312, 420, CARD, LINE)
        d.text(x + 16, 38, g, 26, AMBER, bold=True)
        d.text(x + 72, 38, a, 16, TEXT)
        d.rect(x + 16, top, x + 296, 350, PART, "#8B6B40", 2, 1)
        d.rect(x + 66, top - 2, x + 246, bot, "#120E09", None, 0, 1)
        d.line([(x + 16, r), (x + 296, r)], DIM, 1, 6)
        d.text(x + 20, r - 11, "R", 16, DIM, bold=True)
        if g == "G81":
            pts = [("f", x + 130, r, bot), ("r", x + 170, bot, r)]
        else:
            q = [top + 28, top + 84, top + 140, bot]
            q = [r + (bot - r) * k / 4 for k in (1, 2, 3, 4)]
            pts, px, y0 = [], x + 78, r
            for k, y in enumerate(q):
                pts.append(("f", px, y0, y))
                back = r if g == "G83" or k == 3 else y - 14
                pts.append(("r", px + 14, y, back))
                if g == "G83" and k < 3:
                    pts.append(("r", px + 28, r, y - 8))
                y0 = y - 8 if g == "G83" else back
                px += 42
        for kind, px, a0, a1 in pts:
            d.arrow(px, a0, px, a1, BLUE if kind == "f" else AMBER, 3, dash=0 if kind == "f" else 6)
        d.text(x + 156, 384, b, 18, TEXT, "mm")
    d.arrow(300, 440, 340, 440, BLUE, 3)
    d.text(350, 440, t("perce (avance F)", "drills (feed F)"), 16, BLUE)
    d.arrow(540, 440, 580, 440, AMBER, 3, dash=6)
    d.text(590, 440, t("rapide", "rapid"), 16, AMBER)


def retour(d, t):
    for i, (g, s, y, c) in enumerate([("G98", t("remonte au Z de départ : passe au-dessus de la bride", "back to the start Z: clears the clamp"), 90, GREEN), ("G99", t("remonte à R : rapide, mais TOUCHE la bride", "back to R: fast, but HITS the clamp"), 176, RED)]):
        x = 14 + i * 490
        d.rect(x, 12, x + 476, 330, CARD, LINE)
        d.text(x + 16, 38, g, 26, c, bold=True)
        d.text(x + 72, 38, s, 16, TEXT)
        d.rect(x + 20, 210, x + 456, 300, PART, "#8B6B40", 2, 1)
        d.rect(x + 196, 130, x + 280, 210, "#5E7286", TEXT, 2, 3)
        d.text(x + 238, 170, t("bride", "clamp"), 17, "#000000", "mm", bold=True)
        for hx in (90, 386):
            d.rect(x + hx - 12, 208, x + hx + 12, 276, "#120E09", None, 0, 1)
        d.line([(x + 20, 176), (x + 456, 176)], DIM, 1, 6)
        d.text(x + 24, 166, "R", 15, DIM, bold=True)
        d.line([(x + 20, 90), (x + 456, 90)], DIM, 1, 6)
        d.text(x + 24, 79, t("Z de départ", "start Z"), 15, DIM, bold=True)
        d.arrow(x + 90, 270, x + 90, y, c, 3)
        d.arrow(x + 90, y, x + 386, y, c, 3)
        d.arrow(x + 386, y, x + 386, 270, c, 3)


def arc(d, t):
    cx, cy, r = 250, 200, 140
    d.circle(cx, cy, r, None, LINE, 2)
    d.arc(cx, cy, r, 180, 90, BLUE, 6, True)
    d.arc(cx, cy, r, 180, 270, GREEN, 6, True)
    d.arrow(cx - r, cy, cx - 6, cy, AMBER, 4)
    d.text(cx - 70, cy + 20, "I = +10", 20, AMBER, "mm", bold=True)
    d.circle(cx, cy, 7, AMBER)
    d.text(cx + 14, cy, t("centre", "center"), 18, AMBER)
    d.circle(cx - r, cy, 9, TEXT)
    d.text(cx - r - 16, cy, t("départ", "start"), 18, TEXT, "rm")
    d.circle(cx, cy - r, 6, BLUE)
    d.circle(cx, cy + r, 6, GREEN)
    d.text(cx - 128, cy - 118, "G2", 28, BLUE, "mm", bold=True)
    d.text(cx - 128, cy + 118, "G3", 28, GREEN, "mm", bold=True)
    d.text(cx + 14, cy - r - 18, t("arrivée", "end"), 18, BLUE)
    d.text(cx + 14, cy + r + 18, t("arrivée", "end"), 18, GREEN)
    d.text(500, 60, t("G2 = sens des aiguilles d'une montre", "G2 = clockwise"), 21, BLUE, bold=True)
    d.text(500, 98, t("G3 = sens contraire", "G3 = counter-clockwise"), 21, GREEN, bold=True)
    d.text(500, 170, t("I et J : du DÉPART vers le centre.\nI va en X, J va en Y.", "I and J: from the START to the center.\nI goes along X, J along Y."), 19, AMBER)
    d.text(500, 240, t("Ici le centre est 10 mm à droite", "Here the center is 10 mm to the right"), 18, TEXT)
    d.text(500, 266, t("du départ, à la même hauteur :", "of the start, at the same height:"), 18, TEXT)
    d.text(500, 306, "G2 X20 Y30 I10 J0 F500", 20, TEXT, mono=True)


def compensation(d, t):
    for i, (g, s, off, c, cut) in enumerate([
            ("G40", t("l'outil suit la ligne", "the tool follows the line"), 0, DIM, t("pièce trop petite d'un rayon", "part too small by one radius")),
            ("G41", t("outil à gauche du trajet", "tool on the left of the path"), -26, GREEN, t("contour extérieur, sens horaire", "outside contour, clockwise")),
            ("G42", t("outil à droite du trajet", "tool on the right of the path"), 26, BLUE, t("ici : l'intérieur du contour", "here: the inside of the contour"))]):
        x = 14 + i * 326
        d.rect(x, 12, x + 312, 360, CARD, LINE)
        d.text(x + 16, 38, g, 26, c if off else TEXT, bold=True)
        d.text(x + 72, 38, s, 16, TEXT)
        x0, y0, x1, y1 = x + 76, 104, x + 236, 264
        if off <= 0:
            d.rect(x0, y0, x1, y1, PART, None, 0, 1)
        else:
            d.rect(x0 - 36, y0 - 36, x1 + 36, y1 + 36, PART, None, 0, 1)
            d.rect(x0, y0, x1, y1, "#120E09", None, 0, 1)
        d.line([(x0, y1), (x0, y0), (x1, y0), (x1, y1), (x0, y1)], AMBER, 3)
        d.head(x0, y0 + 70, -math.pi / 2, AMBER, 15)
        d.head(x0 + 100, y0, 0, AMBER, 15)
        k = off
        d.line([(x0 + k, y1 - k), (x0 + k, y0 + k), (x1 - k, y0 + k), (x1 - k, y1 - k), (x0 + k, y1 - k)], c if off else DIM, 2, 7)
        d.circle(x0 + k, y0 + 130, 26, None, TEXT, 3)
        d.circle(x0 + k, y0 + 130, 3, TEXT)
        d.text(x + 156, 330, cut, 16, DIM, "mm")


def absolu(d, t):
    for i, (g, s, labs) in enumerate([
            ("G90", t("les nombres sont des POSITIONS", "the numbers are POSITIONS"), ["X10 Y10", "X40 Y10", "X40 Y30"]),
            ("G91", t("les nombres sont des PAS", "the numbers are STEPS"), [t("départ", "start"), "X30 Y0", "X0 Y20"])]):
        x = 14 + i * 490
        c = BLUE if i == 0 else GREEN
        d.rect(x, 12, x + 476, 340, CARD, LINE)
        d.text(x + 16, 38, g, 26, c, bold=True)
        d.text(x + 72, 38, s, 17, TEXT)
        ox, oy, u = x + 60, 300, 7.2
        for k in range(0, 51, 10):
            d.line([(ox + k * u, oy), (ox + k * u, oy - 30 * u)], "#26313D", 1)
            d.text(ox + k * u, oy + 16, str(k), 14, DIM, "mm")
            if k <= 30:
                d.line([(ox, oy - k * u), (ox + 50 * u, oy - k * u)], "#26313D", 1)
                d.text(ox - 18, oy - k * u, str(k), 14, DIM, "mm")
        p = [(ox + a * u, oy - b * u) for a, b in ((10, 10), (40, 10), (40, 30))]
        if i == 0:
            for q in p:
                d.arrow(ox, oy, q[0], q[1], "#345A78", 2, dash=6)
        for a, b in zip(p, p[1:]):
            d.arrow(*a, *b, c, 5)
        for q in p:
            d.circle(*q, 7, TEXT)
        d.circle(ox, oy, 7, AMBER)
        pos = [(p[0][0] - 8, p[0][1] - 20, "mm"), (p[1][0] - 4, p[1][1] + 20, "mm"), (p[2][0] - 14, p[2][1] + 4, "rm")] if i == 0 else [(p[0][0], p[0][1] + 20, "mm"), ((p[0][0] + p[1][0]) / 2, p[0][1] - 18, "mm"), (p[2][0] - 14, (p[1][1] + p[2][1]) / 2, "rm")]
        for l, (a, b, an) in zip(labs, pos):
            d.text(a, b, l, 18, c if l[0] == "X" else TEXT, an, bold=True)


def plans(d, t):
    ex, ey, ez = (0.87, 0.35), (0.7, -0.5), (0, -1)
    for i, (g, n, u, v, c, s) in enumerate([
            ("G17", "XY", ex, ey, BLUE, t("à plat : le cas normal", "flat: the normal case")),
            ("G18", "XZ", ex, ez, GREEN, t("mur de face", "front wall")),
            ("G19", "YZ", ey, ez, VIOLET, t("mur de côté", "side wall"))]):
        x = 14 + i * 326
        d.rect(x, 12, x + 312, 330, CARD, LINE)
        d.text(x + 16, 38, f"{g}  {n}", 25, c, bold=True)
        d.text(x + 120, 38, s, 16, TEXT)
        ox, oy, k = x + 70, 254, 112
        a, b = (ox + u[0] * k, oy + u[1] * k), (ox + v[0] * k, oy + v[1] * k)
        e = (a[0] + v[0] * k, a[1] + v[1] * k)
        d.poly([(ox, oy), a, e, b], {BLUE: "#1C3A50", GREEN: "#1B4530", VIOLET: "#352D52"}[c], c)
        for w, l, cc in ((ex, "X", RED), (ey, "Y", GREEN), (ez, "Z", BLUE)):
            d.arrow(ox, oy, ox + w[0] * 140, oy + w[1] * 140, cc, 3)
            d.text(ox + w[0] * 154, oy + w[1] * 154, l, 19, cc, "mm", bold=True)
        q = [(ox + u[0] * k * (0.5 + 0.32 * math.cos(m / 30 * math.pi * 1.7)) + v[0] * k * (0.5 + 0.32 * math.sin(m / 30 * math.pi * 1.7)),
              oy + u[1] * k * (0.5 + 0.32 * math.cos(m / 30 * math.pi * 1.7)) + v[1] * k * (0.5 + 0.32 * math.sin(m / 30 * math.pi * 1.7))) for m in range(31)]
        d.line(q, AMBER, 4)


def palpage(d, t):
    names = ["SURFACE Z", t("ARÊTE X+", "EDGE X+"), t("COIN", "CORNER"), "BORE", "BOSS"]
    subs = [t("vue de côté", "side view")] + [t("vue du dessus", "seen from above")] * 4
    res = ["Z0", "X0", "X0 Y0 Z0", "X0 Y0", "X0 Y0"]
    for i in range(5):
        x = 12 + i * 196
        c = x + 92
        d.rect(x, 12, x + 184, 300, CARD, LINE)
        d.text(c, 36, names[i], 19, AMBER, "mm", bold=True)
        d.text(c, 58, subs[i], 14, DIM, "mm")
        d.text(c, 276, t("donne  ", "gives  ") + res[i], 17, GREEN, "mm", bold=True)
        if i == 0:
            d.rect(x + 24, 180, x + 160, 236, PART, "#8B6B40", 2, 1)
            d.line([(c, 84), (c, 118)], STEEL, 5)
            d.circle(c, 124, 9, RED)
            d.arrow(c, 136, c, 178, BLUE, 3)
        elif i == 1:
            d.rect(x + 92, 90, x + 168, 236, PART, "#8B6B40", 2, 1)
            d.circle(x + 30, 164, 9, RED)
            d.arrow(x + 42, 164, x + 90, 164, BLUE, 3)
        elif i == 2:
            d.rect(x + 74, 86, x + 168, 186, PART, "#8B6B40", 2, 1)
            d.circle(x + 28, 140, 9, RED)
            d.arrow(x + 40, 140, x + 72, 140, BLUE, 3)
            d.circle(x + 120, 236, 9, RED)
            d.arrow(x + 120, 224, x + 120, 188, BLUE, 3)
            d.circle(x + 74, 186, 7, AMBER)
        elif i == 3:
            d.rect(x + 16, 86, x + 168, 240, PART, "#8B6B40", 2, 1)
            d.circle(c, 163, 58, "#120E09")
            d.circle(c, 163, 9, RED)
            for a, b in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                d.arrow(c + 12 * a, 163 + 12 * b, c + 56 * a, 163 + 56 * b, BLUE, 3)
        else:
            d.circle(c, 163, 34, PART, "#8B6B40", 2)
            for a, b in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                d.circle(c + 72 * a, 163 + 72 * b, 8, RED)
                d.arrow(c + 62 * a, 163 + 62 * b, c + 37 * a, 163 + 37 * b, BLUE, 3)


def rampes(d, t):
    for i, (n, c, s) in enumerate([(t("TRAPÈZE", "TRAPEZOID"), STEEL, t("l'accélération arrive d'un coup : petit choc", "the acceleration comes at once: a small shock")), ("S-CURVE", GREEN, t("elle arrive en douceur : moins de vibrations", "it comes gently: less vibration"))]):
        x = 14 + i * 490
        d.rect(x, 12, x + 476, 350, CARD, LINE)
        d.text(x + 16, 38, n, 24, c, bold=True)
        d.text(x + 126, 38, s, 16, TEXT)
        for y, l in ((190, t("vitesse", "speed")), (300, t("accél.", "accel."))):
            d.text(x + 14, y - 46, l, 15, DIM)
        d.line([(x + 70, 200), (x + 456, 200)], DIM, 1)
        d.line([(x + 70, 280), (x + 456, 280)], DIM, 1)
        v, a = [], []
        n_, tr, ta, tt = 400, (0.0001 if i == 0 else 0.12), 0.3, 1.0
        acc = 0.0
        for k in range(n_ + 1):
            u = k / n_ * tt
            def f(w):
                return max(0, min(1, w / tr, (ta - w) / tr)) if 0 <= w <= ta else 0
            g = f(u) - f(u - (tt - ta))
            acc += g / n_
            v.append(acc)
            a.append(g)
        m = max(v)
        d.line([(x + 70 + 380 * k / n_, 200 - 116 * q / m) for k, q in enumerate(v)], c, 5)
        d.line([(x + 70 + 380 * k / n_, 280 - 42 * q) for k, q in enumerate(a)], AMBER, 4)


def plasma(d, t):
    d.rect(20, 20, 600, 340, "#232B34", LINE, 2, 2)
    d.text(36, 44, t("tôle", "sheet"), 17, DIM)
    d.rect(200, 90, 470, 290, "#3B4654", None, 0, 2)
    d.text(335, 190, t("PIÈCE", "PART"), 26, TEXT, "mm", bold=True)
    d.rect(188, 78, 482, 302, None, AMBER, 5, 4)
    d.arc(143, 190, 45, 270, 360, GREEN, 5, True)
    d.circle(143, 235, 11, RED, "#000000", 2)
    d.text(36, 262, t("1 perçage\ndans la chute", "1 pierce\nin the scrap"), 17, RED)
    d.text(60, 170, t("2 entrée", "2 lead-in"), 17, GREEN)
    d.text(330, 60, t("3 coupe : à côté de la pièce,\nd'une demi-saignée", "3 cut: beside the part,\nby half a kerf"), 16, AMBER, "mm")
    d.text(630, 70, t("Pourquoi une entrée ?", "Why a lead-in?"), 22, AMBER, bold=True)
    d.text(630, 130, t("Le perçage fait un gros trou sale.\nOn perce donc loin de la pièce,\npuis on arrive en arc.", "Piercing makes a big dirty hole.\nSo it is done away from the part,\nthen the torch arrives in an arc."), 18, TEXT)
    d.text(630, 230, t("La saignée est la largeur de\nmatière brûlée. VANADIUM décale\nle trajet pour garder la bonne cote.", "The kerf is the width of the\nburned metal. VANADIUM shifts\nthe path to keep the right size."), 18, DIM)


def tour(d, t):
    # as on the screen of the program: Z to the right, X up
    d.rect(20, 40, 110, 290, "#2C3947", LINE, 2, 4)
    for y in (86, 216):
        d.rect(110, y, 160, y + 34, STEEL, None, 0, 3)
    d.rect(110, 120, 430, 216, PART, "#8B6B40", 2, 1)
    d.line([(20, 168), (600, 168)], TEXT, 2, 12)
    d.text(520, 184, t("axe : X0", "axis: X0"), 16, TEXT)
    d.poly([(430, 120), (452, 88), (500, 88), (500, 58), (430, 58)], "#5E7286", TEXT)
    d.arrow(350, 122, 350, 214, AMBER, 4, both=True)
    d.text(362, 194, "Ø 20", 20, AMBER, bold=True)
    d.arrow(270, 168, 270, 122, STEEL, 3, both=True)
    d.text(282, 144, "10", 18, STEEL)
    d.arrow(540, 120, 540, 50, RED, 4)
    d.text(552, 56, "X+", 20, RED, bold=True)
    d.arrow(540, 120, 600, 120, BLUE, 4)
    d.text(604, 120, "Z+", 20, BLUE, bold=True)
    d.text(660, 80, "G0 X20", 26, AMBER, mono=True)
    d.text(660, 140, t("veut dire « diamètre 20 »,\npas « 20 mm de l'axe ».", "means \"diameter 20\",\nnot \"20 mm from the axis\"."), 19, TEXT)
    d.text(660, 236, t("La pointe est donc à 10 mm\nde l'axe de la broche.\nX+ éloigne l'outil de la pièce.", "So the tip is 10 mm\nfrom the spindle axis.\nX+ moves the tool away."), 18, DIM)


def calibration(d, t):
    d.rect(40, 130, 640, 160, "#2C3947", LINE, 2, 2)
    for k in range(0, 101, 10):
        x = 60 + k * 5.4
        d.line([(x, 130), (x, 146)], DIM, 2)
        d.text(x, 152 + 22, str(k), 14, DIM, "mm")
    d.line([(60, 60), (60, 128)], TEXT, 3)
    d.line([(600, 60), (600, 128)], BLUE, 3)
    d.line([(589, 90), (589, 128)], AMBER, 3)
    d.arrow(60, 66, 600, 66, BLUE, 3, both=True)
    d.text(330, 46, t("MOVE : 100 mm demandés", "MOVE: 100 mm asked"), 18, BLUE, "mm", bold=True)
    d.arrow(60, 100, 589, 100, AMBER, 3, both=True)
    d.text(330, 84, t("ta règle dit : 98 mm", "your ruler says: 98 mm"), 18, AMBER, "mm", bold=True)
    d.text(670, 60, t("Tu tapes 98,\nVANADIUM calcule :", "You type 98,\nVANADIUM computes:"), 18, TEXT)
    d.text(670, 116, "800 x 100 / 98", 19, DIM, mono=True)
    d.text(670, 146, t("= 816.327 pas/mm", "= 816.327 steps/mm"), 19, GREEN, mono=True)


def cotes(d, t):
    """Reference point, stepover, corner radius."""
    names = [t("Référence X Y", "X Y reference"), t("Pas latéral", "Stepover"), t("Rayon de coin", "Corner radius")]
    for i in range(3):
        x = 12 + i * 328
        d.rect(x, 12, x + 312, 330, CARD, LINE)
        d.num(x + 28, 40, i + 1, 14)
        d.text(x + 52, 40, names[i], 19, TEXT, bold=True)
    # the same X0 Y0, two references
    for x, lab, cx, cy in ((36, t("au coin", "corner"), 0, 1), (184, t("au centre", "center"), 0.5, 0.5)):
        px, py = x + 58, 190
        x0, y0 = px - cx * 84, py - cy * 60
        d.rect(x0, y0, x0 + 84, y0 + 60, "#0B4F78", BLUE, 2, 1)
        d.line([(px - 24, py), (px + 24, py)], AMBER, 2)
        d.line([(px, py - 24), (px, py + 24)], AMBER, 2)
        d.circle(px, py, 6, AMBER)
        d.text(px, 250, "X0 Y0", 16, AMBER, "mm", mono=True)
        d.text(px, 276, lab, 17, TEXT, "mm")
    # stepover: two passes side by side
    for x, k, lab, c in ((360, 0.4, "40 %", GREEN), (510, 0.85, "85 %", AMBER)):
        r = 30
        d.circle(x + 40, 150, r, None, STEEL, 3)
        d.circle(x + 40 + 2 * r * k, 150, r, None, c, 4)
        d.line([(x + 40, 112), (x + 40, 212)], DIM, 2, 5)
        d.line([(x + 40 + 2 * r * k, 112), (x + 40 + 2 * r * k, 212)], c, 2, 5)
        d.arrow(x + 40, 206, x + 40 + 2 * r * k, 206, c, 3)
        d.text(x + 62, 236, lab, 19, c, "mm", bold=True)
        d.text(x + 62, 264, t("doux, long", "gentle, long") if k < 0.5 else t("rapide, dur", "fast, hard"), 16, TEXT, "mm")
    d.text(496, 304, t("cercle = l'outil vu du dessus", "circle = the tool from above"), 14, DIM, "mm")
    # inside corner: the round tool cannot reach the point
    x, y, r = 700, 90, 44
    d.rect(x, y, x + 250, y + 160, PART, None, 0, 1)
    d.poly([(x + 36, y + 160), (x + 36, y + 36), (x + 250, y + 36), (x + 250, y + 160)], "#120E09")
    d.poly([(x + 36, y + 36 + r), (x + 36, y + 36), (x + 36 + r, y + 36)], RED)
    d.circle(x + 36 + r, y + 36 + r, r, "#120E09", STEEL, 3)
    d.arrow(x + 180, y + 78, x + 50, y + 44, RED, 3)
    d.text(x + 168, y + 100, t("reste ici", "left here"), 16, RED, "mm", bold=True)
    d.text(824, 286, t("la fraise ronde laisse un\narrondi dans le coin", "a round cutter leaves a\nrounding in the corner"), 16, TEXT, "mm")


def cotes_outil(d, t):
    """Side of the tool on a contour, lead-in arc."""
    names = ["OUTSIDE", "INSIDE", "ON LINE", t("Entrée (arc)", "Lead-in (arc)")]
    subs = [t("la pièce reste\nà la cote", "the part stays\nat the size"), t("l'ouverture est\nà la cote", "the opening is\nat the size"),
            t("le centre suit\nla ligne", "the center follows\nthe line"), t("entre en courbe,\nsans marque", "enters in a curve,\nleaves no mark")]
    for i in range(4):
        x = 12 + i * 246
        c = x + 115
        d.rect(x, 12, x + 230, 320, CARD, LINE)
        d.text(c, 38, names[i], 19, AMBER, "mm", bold=True)
        d.text(c, 284, subs[i], 16, TEXT, "mm")
        if i == 3:
            d.rect(x + 16, 176, x + 214, 246, PART, "#8B6B40", 2, 1)
            d.line([(x + 24, 158), (x + 206, 158)], BLUE, 3)
            d.arc(c - 0, 108, 50, 180, 270, GREEN, 4, True)
            d.circle(c - 50, 108, 17, None, RED, 3)
            d.head(x + 206, 158, 0, BLUE, 13)
            continue
        x0, y0, x1, y1 = x + 55, 90, x + 175, 210
        if i == 1:
            d.rect(x + 22, 62, x + 208, 240, PART, "#8B6B40", 2, 1)
            d.rect(x0, y0, x1, y1, "#120E09", TEXT, 2, 1)
        else:
            d.rect(x0, y0, x1, y1, PART, TEXT, 2, 1)
        k = (18, -18, 0)[i]
        a, b, e, f = x0 - k, y0 - k, x1 + k, y1 + k
        d.line([(a, b), (e, b), (e, f), (a, f), (a, b)], BLUE, 3, 6)
        d.circle(c, f, 17, None, RED, 3)
        d.circle(c, f, 3, RED)


def attaches(d, t):
    """Tabs seen from the side, both shapes."""
    for i, (name, sl) in enumerate((("TRAPEZOID", 26), ("RECT", 0))):
        x = 12 + i * 492
        d.rect(x, 12, x + 476, 320, CARD, LINE)
        d.text(x + 20, 40, name, 19, AMBER, bold=True)
        d.text(x + 456, 40, t("vue de côté", "side view"), 14, DIM, "rm")
        d.rect(x + 24, 90, x + 452, 230, PART, "#8B6B40", 2, 1)
        a, b, top = x + 176, x + 300, 178
        d.poly([(x + 24, 92), (x + 452, 92), (x + 452, 230), (b + sl, 230), (b, top), (a, top), (a - sl, 230), (x + 24, 230)], "#120E09")
        d.line([(x + 40, 222), (a - sl - 6, 222), (a - 4, top - 8), (b + 4, top - 8), (b + sl + 6, 222), (x + 436, 222)], BLUE, 4)
        d.head(x + 440, 222, 0, BLUE, 13)
        d.text((a + b) / 2, 206, t("attache", "tab"), 17, TEXT, "mm", bold=True)
        d.arrow(a, 252, b, 252, AMBER, 3, both=True)
        d.text((a + b) / 2, 276, t("Largeur d'attache", "Tab width"), 17, AMBER, "mm", bold=True)
        d.arrow(x + 384, top, x + 384, 230, GREEN, 3, both=True)
        d.text(x + 384, 160, t("Hauteur d'attache", "Tab height"), 16, GREEN, "mm", bold=True)
        d.text(x + 40, 112, t("matière enlevée", "material removed"), 15, DIM)
        d.text(x + 40, 250, t("trajet de l'outil", "tool path"), 15, BLUE)


def palpage_cotes(d, t):
    """Probing distances, side view: approach on top, then a side."""
    d.rect(300, 200, 760, 340, PART, "#8B6B40", 2, 1)
    d.text(530, 300, t("PIÈCE", "PART"), 20, TEXT, "mm", bold=True)

    def probe(x, y, c=RED):
        d.line([(x, y - 78), (x, y)], STEEL, 5)
        d.circle(x, y, 9, c)
    probe(620, 100)
    d.arrow(620, 114, 620, 196, BLUE, 3)
    d.arrow(660, 100, 660, 198, BLUE, 3, both=True)
    d.num(686, 150, 1, 14)
    probe(420, 160)
    d.arrow(446, 160, 446, 198, AMBER, 3, both=True)
    d.num(470, 178, 2, 14)
    probe(130, 280)
    d.arrow(144, 280, 294, 280, BLUE, 3)
    d.line([(100, 200), (300, 200)], DIM, 2, 6)
    d.line([(100, 110), (420, 110)], DIM, 2, 6)
    d.arrow(230, 112, 230, 198, GREEN, 3, both=True)
    d.num(256, 154, 3, 14)
    d.arrow(84, 200, 84, 280, VIOLET, 3, both=True)
    d.num(56, 240, 4, 14)
    d.line([(130, 292), (130, 356)], DIM, 2, 6)
    d.line([(300, 342), (300, 356)], DIM, 2, 6)
    d.arrow(130, 350, 300, 350, RED, 3, both=True)
    d.num(215, 326, 5, 14)
    rows = [t("Distance max", "Max distance"), t("Recul entre\n2 touches", "Back-off between\n2 touches"), t("Dégagement Z", "Z clearance"),
            t("Profondeur\ndes côtés", "Side depth"), t("Dégagement XY", "XY clearance")]
    for i, (r, c) in enumerate(zip(rows, (BLUE, AMBER, GREEN, VIOLET, RED))):
        d.num(804, 50 + i * 66, i + 1, 14)
        d.text(828, 50 + i * 66, r, 17, c, bold=True)


def vps_trous(d, t):
    """SIMPLE, PECK, HELIX."""
    subs = [t("un seul coup", "one go"), t("par coups, vide\nles copeaux", "by pecks, clears\nthe chips"),
            t("la fraise tourne : trou\nplus grand qu'elle", "the end mill turns: hole\nlarger than itself")]
    for i, name in enumerate(("SIMPLE", "PECK", "HELIX")):
        x = 12 + i * 328
        c = x + 156
        d.rect(x, 12, x + 312, 330, CARD, LINE)
        d.text(c, 38, name, 19, AMBER, "mm", bold=True)
        d.rect(x + 40, 130, x + 272, 256, PART, "#8B6B40", 2, 1)
        w = 50 if i == 2 else 14
        d.rect(c - w, 128, c + w, 236, "#120E09", None, 0, 1)
        d.text(c, 294, subs[i], 16, TEXT, "mm")
        if i == 0:
            d.arrow(c, 76, c, 232, BLUE, 4)
        elif i == 1:
            for k, y in enumerate((164, 200, 232)):
                d.arrow(c - 34 + k * 34, 92, c - 34 + k * 34, y, BLUE, 4, both=True)
            d.arrow(c + 74, 132, c + 74, 164, GREEN, 3, both=True)
            d.text(c + 84, 148, t("1 coup", "1 peck"), 15, GREEN)
        else:
            n = 160
            d.line([(c + 34 * math.cos(k / n * 6 * math.pi), 100 + 126 * k / n + 17 * math.sin(k / n * 6 * math.pi)) for k in range(n + 1)], BLUE, 4)
            d.arrow(c + 66, 142, c + 66, 184, GREEN, 3, both=True)
            d.text(c + 74, 163, t("1 tour", "1 turn"), 15, GREEN)


def vps_finition(d, t):
    """Section of a pocket: roughing, floor, walls."""
    names = [t("1. ÉBAUCHE", "1. ROUGHING"), t("2. FOND", "2. FLOOR"), t("3. PAROIS", "3. WALLS")]
    subs = [t("laisse une peau", "leaves a skin"), t("enlève la peau du fond", "removes the skin of the floor"),
            t("un tour, toute la hauteur", "one turn, the full height")]
    for i in range(3):
        x = 12 + i * 328
        d.rect(x, 12, x + 312, 288, CARD, LINE)
        d.text(x + 156, 38, names[i], 19, AMBER, "mm", bold=True)
        d.rect(x + 30, 110, x + 282, 236, PART, "#8B6B40", 2, 1)
        l, r, b = x + 76, x + 236, 206  # finished pocket
        s = 12 if i < 2 else 0
        f = 10 if i == 0 else 0
        d.rect(l, 108, r, b, "#120E09", None, 0, 1)
        if s:
            d.rect(l, 111, l + s, b, GREEN, None, 0, 1)
            d.rect(r - s, 111, r, b, GREEN, None, 0, 1)
        if f:
            d.rect(l, b - f, r, b, GREEN, None, 0, 1)
        c = (x + 156, x + 156, r - 18)[i]
        d.rect(c - 18, 66, c + 18, b - f, "#5C6B7A", TEXT, 2, 1)
        if i < 2:
            d.arrow(c + 26, 150, c + 58, 150, BLUE, 4, both=False)
            d.arrow(c - 26, 150, c - 58, 150, BLUE, 4, both=False)
        d.text(x + 156, 262, subs[i], 16, TEXT, "mm")


DRAWINGS = {"cotes": (992, 342), "cotes-outil": (992, 332), "attaches": (992, 332), "palpage-cotes": (992, 376), "vps-trous": (992, 342), "vps-finition": (992, 300),
            "etapes": (996, 184), "couleurs": (900, 330), "zeros": (960, 410), "zeropiece": (992, 386),
            "longueur": (960, 370), "dryrun": (930, 340), "arrets": (996, 380), "percage": (992, 460),
            "retour": (994, 344), "arc": (930, 400), "compensation": (992, 374), "absolu": (994, 354),
            "plans": (992, 344), "palpage": (992, 314), "rampes": (994, 364), "plasma": (940, 360),
            "tour": (960, 330), "calibration": (930, 200)}

# Screens: cut (x0 y0 x1 y1) and where the numbers go, on the 1280 x 720 capture.
# L: in the margin added on the left of the page.
PAGE, L = (126, 96, 1280, 628), 106
SCREENS = {
    "start": ((270, 90, 1000, 592), [(330, 462), (610, 462), (784, 462), (330, 534)]),
    "memory": ((0, 0, 1280, 720), [(925, 24), (1262, 69), (112, 236), (1262, 116), (384, 178), (727, 178), (150, 420), (952, 232), (22, 684), (145, 684), (234, 684), (346, 684), (424, 650), (862, 650)]),
    "jog": (PAGE, [(160, 130), (590, 130), (918, 130), (L, 294), (L, 346), (740, 286), (965, 288), (1136, 296)]),
    "edit": (PAGE, [(365, 112), (595, 112), (825, 112), (L, 164), (960, 164), (L, 202), (L, 300)]),
    "mdi": (PAGE, [(L, 279), (L, 438), (796, 108), (914, 293), (883, 433), (L, 531)]),
    "offset": (PAGE, [(160, 130), (556, 130), (954, 130), (L, 331), (L, 373), (558, 350), (634, 350), (800, 320), (800, 571)]),
    "tool": (PAGE, [(L, 284), (350, 222), (745, 222), (980, 250), (1072, 250), (1210, 258), (L, 407), (L, 457), (662, 190), (640, 407)]),
    "probe": (PAGE, [(L, 207), (L, 271), (L, 358), (L, 445), (L, 494), (686, 207), (686, 320)]),
    "vps": (PAGE, [(L, 177), (L, 397), (576, 220), (576, 350), (616, 587), (782, 587), (948, 587), (1114, 587)]),
    "vps-plan": (PAGE, [(L, 208), (462, 180), (L, 463), (640, 210), (596, 464), (596, 517), (596, 550), (596, 592)]),
    "listprog": (PAGE, [(874, 122), (1006, 112), (586, 207), (674, 239), (937, 219), (1048, 219), (1164, 239), (1104, 282), (674, 548)]),
    "setting": (PAGE, [(L, 193), (L, 269), (L, 320), (L, 399), (L, 457)]),
    "params": (PAGE, [(471, 145), (568, 145), (670, 145), (784, 145), (1000, 163), (568, 238), (L, 417)]),
    "calib": (PAGE, [(L, 231), (700, 231), (L, 272), (208, 314), (548, 340), (L, 519)]),
    "diagnostic": (PAGE, [(L, 238), (428, 220), (576, 238), (576, 319), (576, 510), (902, 234)]),
    "motors": (PAGE, [(L, 249), (L, 291), (462, 291), (L, 350), (L, 445), (1262, 282), (1262, 440), (513, 145)]),
    "inputs": (PAGE, [(L, 323), (251, 334), (404, 334), (556, 334), (L, 517), (L, 559)]),
    "outputs": (PAGE, [(L, 333), (L, 412), (L, 491), (L, 529)]),
    "homing": (PAGE, [(L, 370), (392, 370), (L, 530), (L, 606)]),
}


def screen(src, lang, name):
    cut, nums = SCREENS[name]
    pad = 40 if cut == PAGE else 0
    im = Image.open(os.path.join(src, f"{lang}-{name}.png")).convert("RGB").crop(cut)
    d = Draw(im.width + pad, im.height)
    d.im.paste(im.resize((im.width * S, im.height * S), Image.LANCZOS), (pad * S, 0))
    for i, (x, y) in enumerate(nums):
        d.num(x - cut[0] + pad, y - cut[1], i + 1, 15)
    w = 1000
    store(d.im.resize((w, round(d.im.height * w / d.im.width)), Image.LANCZOS), lang, name)


VPS = ["facing", "rectpocket", "circpocket", "rectcontour", "circcontour", "slot", "drillgrid", "boltcircle", "engrave", "import", "rectboss", "circboss", "holelist", "chamfer"]
PARAMS = ["feed", "plunge", "depth", "stepz", "safez", "climb"]


def vps(src, lang):
    """Form and sketch of each template; the sketches of six common parameters, numbered."""
    def shot(n):
        return Image.open(os.path.join(src, f"{lang}-vps-{n}.png")).convert("RGB")
    for n in VPS:
        im = shot(n).crop((126, 200, 1280, 562))
        store(im.resize((1000, round(im.height * 1000 / im.width)), Image.LANCZOS), lang, "vps-" + n)
    im = shot("plan-sim").crop((606, 158, 1274, 480))
    store(im.resize((1000, round(im.height * 1000 / im.width)), Image.LANCZOS), lang, "vps-plan-sim")
    w, h = 496, 197
    d = Draw(2 * w + 8, 3 * (h + 8) - 8)
    for i, n in enumerate(PARAMS):
        im = shot("p-" + n).crop((594, 261, 1272, 528))  # without its title, the same on all six
        x, y = i % 2 * (w + 8), i // 2 * (h + 8)
        d.im.paste(im.resize((w * S, h * S), Image.LANCZOS), (x * S, y * S))
        d.num(x + 20, y + 20, i + 1, 14)
    d.save(lang, "vps-params")


def images(k):
    lang = ("fr", "en")[k]
    for name, size in DRAWINGS.items():
        d = Draw(*size)
        globals()[name.replace("-", "_")](d, lambda *tr: tr[k])
        d.save(lang, name)
    if len(sys.argv) > 1:
        for name in SCREENS:
            screen(sys.argv[1], lang, name)
        vps(sys.argv[1], lang)


def main():
    os.makedirs(os.path.join(HERE, "img"), exist_ok=True)
    with Pool(2) as p:
        p.map(images, (0, 1))


if __name__ == "__main__":
    main()
