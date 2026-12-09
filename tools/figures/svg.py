"""Small helpers for hand-laid-out SVG figures. Output is plain, readable SVG."""
from xml.sax.saxutils import escape

INK = "#1f2933"
MUTED = "#52606d"
LINE = "#52606d"
FONT = "Inter, 'Segoe UI', Helvetica, Arial, sans-serif"

# kind -> (fill, stroke)
KINDS = {
    "controller": ("#eaf2ff", "#2b6cd4"),
    "auth": ("#f3ecff", "#7446c9"),
    "asset": ("#e8f6ee", "#2a8f55"),
    "token": ("#fff4d9", "#b97f00"),
    "plain": ("#f4f5f7", "#7b8794"),
    "person": ("#ffffff", "#52606d"),
    "frame": ("#fbfbfc", "#cbd2d9"),
    "white": ("#ffffff", "#2b6cd4"),
}

NARROW = set("iljtfI.,:;'|!()[] ")
WIDE = set("mwMW@")


def width(s, size, bold=False):
    """Rough rendered width, generous on purpose."""
    total = 0.0
    for ch in s:
        if ch in NARROW:
            total += 0.34
        elif ch in WIDE:
            total += 0.9
        elif ch.isupper() or ch.isdigit():
            total += 0.68
        else:
            total += 0.57
    return total * size * (1.06 if bold else 1.0)


class Fig:
    def __init__(self, name, w, h, title, desc):
        self.name, self.w, self.h, self.title, self.desc = name, w, h, title, desc
        self.items = []
        self.warnings = []

    def comment(self, s):
        self.items.append(f"\n  <!-- {s} -->")

    def raw(self, s):
        self.items.append("  " + s)

    def rect(self, x, y, w, h, kind, dashed=False, rx=8, sw=1.5, fill=None, stroke=None):
        f, s = KINDS[kind]
        f, s = fill or f, stroke or s
        dash = ' stroke-dasharray="6 4"' if dashed else ""
        self.raw(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="{f}" stroke="{s}" stroke-width="{sw}"{dash}/>')

    def text(self, x, y, s, size=14, bold=False, anchor="start", fill=INK, limit=None):
        if limit is not None and width(s, size, bold) > limit:
            self.warnings.append(f"{self.name}: '{s}' ~{width(s, size, bold):.0f} > {limit:.0f}")
        weight = ' font-weight="600"' if bold else ""
        anc = "" if anchor == "start" else f' text-anchor="{anchor}"'
        col = "" if fill == INK else f' fill="{fill}"'
        self.raw(f'<text x="{x}" y="{y}" font-size="{size}"{weight}{anc}{col}>{escape(s)}</text>')

    def box(self, x, y, w, h, kind, title, lines=(), size=13, title_size=15, pad=14, dashed=False, line_fill=INK):
        """A filled box with a bold title and lines under it, centred vertically."""
        self.rect(x, y, w, h, kind, dashed=dashed)
        gap = size + 5
        block = title_size + len(lines) * gap
        ty = y + (h - block) / 2 + title_size - 2
        self.text(x + pad, round(ty, 1), title, title_size, bold=True, limit=w - 2 * pad)
        for i, line in enumerate(lines):
            self.text(x + pad, round(ty + (i + 1) * gap, 1), line, size, limit=w - 2 * pad, fill=line_fill)

    def arrow(self, pts, dashed=False, color=LINE, sw=1.5):
        d = "M" + " L".join(f"{x},{y}" for x, y in pts)
        dash = ' stroke-dasharray="5 4"' if dashed else ""
        marker = "arrow-blue" if color != LINE else "arrow"
        self.raw(f'<path d="{d}" fill="none" stroke="{color}" stroke-width="{sw}"{dash} marker-end="url(#{marker})"/>')

    def line(self, pts, dashed=False, color=LINE, sw=1.5):
        d = "M" + " L".join(f"{x},{y}" for x, y in pts)
        dash = ' stroke-dasharray="5 4"' if dashed else ""
        self.raw(f'<path d="{d}" fill="none" stroke="{color}" stroke-width="{sw}"{dash}/>')

    def badge(self, cx, cy, n):
        self.raw(f'<circle cx="{cx}" cy="{cy}" r="11" fill="{INK}"/>')
        self.raw(f'<text x="{cx}" y="{cy + 4.5}" font-size="13" font-weight="600" text-anchor="middle" fill="#ffffff">{n}</text>')

    def render(self):
        head = (
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {self.w} {self.h}" width="{self.w}" height="{self.h}" '
            f'role="img" aria-labelledby="t d" font-family="{FONT}" fill="{INK}">\n'
            f'  <title id="t">{escape(self.title)}</title>\n'
            f'  <desc id="d">{escape(self.desc)}</desc>\n'
            "  <defs>\n"
            f'    <marker id="arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" fill="{LINE}"/></marker>\n'
            '    <marker id="arrow-blue" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" fill="#2b6cd4"/></marker>\n'
            "  </defs>\n"
            f'  <rect x="0.5" y="0.5" width="{self.w - 1}" height="{self.h - 1}" rx="10" fill="#ffffff" stroke="#e4e7eb"/>'
        )
        return head + "\n" + "\n".join(self.items) + "\n</svg>\n"
