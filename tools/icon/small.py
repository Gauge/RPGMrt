"""The 32, 24 and 16 px icons, drawn on each size's pixel grid.

Each size gives the tome's boxes in whole pixels and the gold details as
pixel art. Colours are the master's; the background is the master's own
wine gradient and rounded corners rendered at that size.

Pixel art keys:
  G gold ring and corner pieces      #d9b65a
  g the A and the corner studs       #f2d68a
  h the あ: light gold at 60%, as in the master
  q gold at 50%, y light gold at 50% (hand-placed edge pixels)
  . nothing
"""

WINE_STOPS = ("#8a2f3c", "#3c0f1a")
LEATHER = ("#2f4a7a", "#172645")
PAGE = ("#f6ead0", "#e3cfa0")
SPINE = ("#0e1830", 0.6)
SHADOW = ("#120a10", 0.6)
INK = {"G": ("#d9b65a", 1.0), "g": ("#f2d68a", 1.0), "h": ("#f2d68a", 0.6),
       "q": ("#d9b65a", 0.5), "y": ("#f2d68a", 0.5)}

# Corner piece, top-left orientation; the others are mirrors.
CORNER_32 = ["GGGG",
             "Gg..",
             "G...",
             "G..."]
CORNER_24 = ["GGG",
             "Gg.",
             "G.."]
CORNER_16 = ["G"]

RING_16 = [".....GGGGGG.....",
           "...GGG....GGG...",
           "..GG........GG..",
           ".GG..........GG.",
           ".G............G.",
           "GG............GG",
           "G..............G",
           "G..............G",
           "G..............G",
           "G..............G",
           "GG............GG",
           ".G............G.",
           ".GG..........GG.",
           "..GG........GG..",
           "...GGG....GGG...",
           ".....GGGGGG....."]
RING_12 = ["....GGGG....",
           "..GG....GG..",
           ".G........G.",
           ".G........G.",
           "G..........G",
           "G..........G",
           "G..........G",
           "G..........G",
           ".G........G.",
           ".G........G.",
           "..GG....GG..",
           "....GGGG...."]
RING_8 = ["..GGGG..",
          ".G....G.",
          "G......G",
          "G......G",
          "G......G",
          "G......G",
          ".G....G.",
          "..GGGG.."]

SIZES = {
    32: {
        "leather": (5, 2, 26, 30),  # x0, y0, x1, y1 (exclusive)
        "spine": 2, "round": True,
        "corners": (CORNER_32, (8, 4), (21, 4), (8, 24), (21, 24)),
        "art": [
            (8, 8, RING_16),
            (11, 10, [".h....",
                      "hhhh..",
                      ".hhhh.",
                      "hhh..h",
                      ".h.hh."]),
            (14, 14, ["..gg..",
                      ".gggg.",
                      ".g..g.",
                      "gggggg",
                      "gg..gg",
                      "gg..gg"]),
        ],
    },
    24: {
        "leather": (4, 1, 19, 22),
        "spine": 2, "round": True,
        "corners": (CORNER_24, (6, 2), (15, 2), (6, 18), (15, 18)),
        "art": [
            (6, 6, RING_12),
            (9, 7, [".h...",
                    "hhhh.",
                    ".hhh.",
                    "hhh.h",
                    "h.hh."]),
            (11, 10, ["..g..",
                      ".ggg.",
                      ".g.g.",
                      "ggggg",
                      "gg.gg"]),
        ],
    },
    16: {
        "leather": (2, 1, 13, 14),
        "spine": 1, "round": False,
        "corners": (CORNER_16, (4, 2), (10, 2), (4, 12), (10, 12)),
        "art": [
            (4, 4, RING_8),
            (6, 5, ["hh",
                    "hh",
                    "h."]),
            (8, 6, [".g.",
                    "g.g",
                    "ggg",
                    "g.g"]),
        ],
    },
}


def rgb(hex_colour):
    return tuple(int(hex_colour[i:i + 2], 16) for i in (1, 3, 5))


def mix(a, b, t):
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def over(base, colour, alpha):
    """Paint an opaque-colour layer at `alpha` over an RGBA pixel."""
    r, g, b, a = base
    out_a = alpha + a / 255 * (1 - alpha)
    if out_a == 0:
        return (0, 0, 0, 0)
    blend = [(c * alpha + bc * a / 255 * (1 - alpha)) / out_a for c, bc in zip(colour, (r, g, b))]
    return (*[round(v) for v in blend], round(out_a * 255))


def draw(size, background):
    """`background`: the master's wine square at this size (RGBA, rounded)."""
    spec = SIZES[size]
    image = background.copy()
    px = image.load()
    x0, y0, x1, y1 = spec["leather"]

    def box(bx0, by0, bx1, by1, paint, round_corners):
        for y in range(by0, by1):
            for x in range(bx0, bx1):
                corner = round_corners and x in (bx0, bx1 - 1) and y in (by0, by1 - 1)
                colour, alpha = paint(x, y)
                px[x, y] = over(px[x, y], colour, alpha * (0.5 if corner else 1))

    def leather(x, y):
        t = ((x + 0.5 - x0) / (x1 - x0) + (y + 0.5 - y0) / (y1 - y0)) / 2
        return mix(rgb(LEATHER[0]), rgb(LEATHER[1]), t), 1.0

    def page(x, y):
        t = (y + 0.5 - y0 - 1) / (y1 - y0)
        return mix(rgb(PAGE[0]), rgb(PAGE[1]), t), 1.0

    rounded = spec["round"]
    # Shadow: the page and cover moved one more pixel, painted once.
    shadow = set()
    for dx, dy in ((1, 1), (2, 2)):  # cover + 1, page + 1
        for y in range(y0 + dy, min(y1 + dy, size)):
            for x in range(x0 + dx, min(x1 + dx, size)):
                shadow.add((x, y))
    for x, y in shadow:
        px[x, y] = over(px[x, y], rgb(SHADOW[0]), SHADOW[1])
    box(x0 + 1, y0 + 1, x1 + 1, y1 + 1, page, rounded)
    box(x0, y0, x1, y1, leather, rounded)
    for y in range(y0, y1):
        for x in range(x0, x0 + spec["spine"]):
            corner = rounded and x == x0 and y in (y0, y1 - 1)
            if not corner:
                px[x, y] = over(px[x, y], rgb(SPINE[0]), SPINE[1])

    def stamp(ox, oy, rows):
        for dy, row in enumerate(rows):
            for dx, key in enumerate(row):
                if key != ".":
                    colour, alpha = INK[key]
                    px[ox + dx, oy + dy] = over(px[ox + dx, oy + dy], rgb(colour), alpha)

    piece, *places = spec["corners"]
    flips = ((False, False), (True, False), (False, True), (True, True))
    for (ox, oy), (fx, fy) in zip(places, flips):
        rows = piece[::-1] if fy else piece
        rows = [r[::-1] for r in rows] if fx else rows
        stamp(ox, oy, rows)
    for ox, oy, rows in spec["art"]:
        stamp(ox, oy, rows)

    # Clip to the rounded square, as the master does.
    mask = background.getchannel("A")
    image.putalpha(mask)
    return image
