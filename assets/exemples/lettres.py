"""Builds essai-vanadium.dxf / .svg: rounded outside contour + block letters
"VANADIUM" / "NC <FMT>" as closed outlines to pocket with a 1/4 in tool."""
import sys, math
from shapely.geometry import LineString, Polygon, box
from shapely.ops import unary_union
from shapely import affinity

H, T = 30.0, 8.0            # letter height, stroke width (tool 6.35 fits)
L, B, TOP = T/2, T/2, H - T/2
def W(c): return {'I': 8.0, 'A': 28.0, 'V': 24.0, 'M': 28.0, 'N': 23.0, 'X': 24.0}.get(c, 21.0)
def glyph(c):
    R = W(c) - T/2; m = W(c)/2
    g = {
      'V': [[(L,TOP+6),(m,B-2),(R,TOP+6)]],
      'A': [[(L,B-6),(m,TOP+2),(R,B-6)], [(L+3,9),(R-3,9)]],
      'N': [[(L,B-T/2),(L,TOP),(R,B),(R,TOP+T/2)]],
      'D': [[(L,B),(L,TOP),(R-5,TOP),(R,TOP-5),(R,B+5),(R-5,B),(L,B)]],
      'I': [[(m,-1),(m,H+1)]],
      'U': [[(L,H+1),(L,B),(R,B),(R,H+1)]],
      'M': [[(L,-1),(L,TOP),(m,12),(R,TOP),(R,-1)]],
      'C': [[(W(c)+1,TOP),(L,TOP),(L,B),(W(c)+1,B)]],
      'X': [[(L,B-4),(R,TOP+4)], [(L,TOP+4),(R,B-4)]],
      'F': [[(L,-1),(L,TOP),(W(c)+1,TOP)], [(L,15),(R,15)]],
      'S': [[(W(c)+1,TOP),(L,TOP),(L,15),(R,15),(R,B),(-1,B)]],
      'G': [[(W(c)+1,TOP),(L,TOP),(L,B),(R,B),(R,14),(m,14)]],
    }[c]
    shp = unary_union([LineString(p).buffer(T/2, cap_style='flat', join_style='mitre', mitre_limit=3) for p in g])
    return shp.intersection(box(0, 0, W(c), H))
def word(text, x, y, gap=6.0, space=14.0):
    out = []
    for c in text:
        if c == ' ': x += space; continue
        out.append(affinity.translate(glyph(c), x, y)); x += W(c) + gap
    return out, x - gap
fmt = sys.argv[1].upper()     # DXF or SVG
M = 20.0
l1, w1 = word("VANADIUM", 0, 0)
l2, w2 = word("NC " + fmt, 0, 0)
wid = max(w1, w2)
y2, y1 = M, M + H + 15
letters = [affinity.translate(g, M + (wid - w1)/2, y1) for g in l1] + [affinity.translate(g, M + (wid - w2)/2, y2) for g in l2]
PW, PH, RC = wid + 2*M, y1 + H + M, 10.0
rings = []
for g in letters:
    for poly in getattr(g, 'geoms', [g]):
        rings.append(list(poly.exterior.coords)[:-1])
        for h in poly.interiors:
            if Polygon(h).area > 40: rings.append(list(h.coords)[:-1])  # holes the 1/4 in tool can go around
print(f"{fmt}: plaque {PW:.1f} x {PH:.1f} mm, {len(rings)} contours de lettres", file=sys.stderr)
if fmt == 'DXF':
    out = ["0","SECTION","2","HEADER","9","$ACADVER","1","AC1015","9","$INSUNITS","70","4","0","ENDSEC","0","SECTION","2","ENTITIES"]
    def lw(pts, bulges=None):
        nonlocal_out = ["0","LWPOLYLINE","8","0","90",str(len(pts)),"70","1"]
        for i,(x,y) in enumerate(pts):
            nonlocal_out += ["10",f"{x:.4f}","20",f"{y:.4f}"]
            if bulges and bulges[i]: nonlocal_out += ["42",f"{bulges[i]:.8f}"]
        return nonlocal_out
    k = math.tan(math.pi/8)
    plate = [(RC,0),(PW-RC,0),(PW,RC),(PW,PH-RC),(PW-RC,PH),(RC,PH),(0,PH-RC),(0,RC)]
    out += lw(plate, [0,k,0,k,0,k,0,k])
    for r in rings: out += lw(r)
    out += ["0","ENDSEC","0","EOF"]
    open("essai-vanadium.dxf","w").write("\n".join(out)+"\n")
else:
    f = lambda x,y: f"{x:.3f} {PH-y:.3f}"
    paths = "".join(f'  <path d="M{f(*r[0])} ' + " ".join("L"+f(x,y) for x,y in r[1:]) + ' Z" fill="none" stroke="black" stroke-width="0.2"/>\n' for r in rings)
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{PW:.3f}mm" height="{PH:.3f}mm" viewBox="0 0 {PW:.3f} {PH:.3f}">\n'
           f'  <title>Essai VANADIUM NC</title>\n'
           f'  <rect x="0" y="0" width="{PW:.3f}" height="{PH:.3f}" rx="{RC}" fill="none" stroke="black" stroke-width="0.2"/>\n'
           + paths + '</svg>\n')
    open("essai-vanadium.svg","w").write(svg)
# preview
import matplotlib; matplotlib.use("Agg"); import matplotlib.pyplot as plt
fig, ax = plt.subplots(figsize=(10, 10*PH/PW))
for r in rings: xs,ys = zip(*(r+[r[0]])); ax.plot(xs, ys, 'b-', lw=0.8)
ax.plot([0,PW,PW,0,0],[0,0,PH,PH,0],'k-',lw=0.5); ax.set_aspect('equal'); fig.savefig(f"apercu-{fmt}.png", dpi=90)
