"""Renders the pictures Persistent Cars draws its menu from (mockup v3, 2026-12-17: the CARS card with the car you are
in, and the MY CARS card with every kept car). Everything fixed is a picture; only distances are drawn as text.
Car photos are not made here: the mod loads them from GhostMenu\\cars (private use: they come from the game's models).

Pictures are K times their size in game-window pixels (at 1013 tall); `sizes.txt` has "name width height".

    python -I tools/cars_ui_art.py <out dir> <catalog.rs> [art dir with apizpudin.png and penipu-my.png]
"""
import re
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

sys.path.insert(0, str(Path(__file__).parent))
import light_art  # noqa: E402

K = 3
FONT = 'C:/Windows/Fonts/BarlowCondensed-{}.ttf'
WHITE = (250, 250, 252, 255)
GREY = (160, 154, 174, 255)
DIM = (110, 104, 124, 255)
PINK = (246, 112, 210, 255)
ORANGE = (255, 150, 90, 255)
PURPLE = (140, 90, 255, 255)
TEAL = (60, 220, 190, 255)
PANEL = (16, 13, 24, 238)
INK = (24, 10, 30, 255)

MOST = 12
PW, CW = 440, 450                     # the two cards' widths
HERO_H, ROW_H = 230, 38               # CARS card
LR, ACT = 54, 46                      # MY CARS: a car's row, the picked car's action line
ROWS = {'keep': 'KEEP THIS CAR', 'forget': 'FORGET THIS CAR', 'slots': 'SET PARKING SLOTS HERE', 'copies': 'REMOVE EXTRA COPIES'}
ACTIONS = {'map': 'SHOW ON MAP', 'there': 'TELEPORT THERE', 'here': 'BRING IT HERE'}
FOOT = {'move': 'MOVE', 'card': 'SWITCH CARD', 'close': 'CLOSE', 'pick': 'PICK A CAR', 'do': 'DO IT'}
CAPS = [chr(c) for c in range(ord('A'), ord('Z') + 1)] + [str(d) for d in range(10)] + [f'F{n}' for n in range(1, 13)] + [
    'ENTER', 'BKSP', 'SPACE', 'TAB', 'ESC', 'UP', 'DOWN', 'LEFT', 'RIGHT', 'INS', 'DEL', 'HOME', 'END', 'PGUP', 'PGDN',
    'NUM0', 'NUM1', 'NUM2', 'NUM3', 'NUM4', 'NUM5', 'NUM6', 'NUM7', 'NUM8', 'NUM9', 'LMB', 'RMB', 'MMB', 'M4', 'M5']


def px(v):
    return round(v * K)


def f(weight, size):
    return ImageFont.truetype(FONT.format(weight), round(size * K))


class Out:
    def __init__(self, folder: Path):
        self.folder = folder
        self.sizes = []

    def save(self, name, im):
        im.save(self.folder / f'{name}.png')
        self.sizes.append(f'{name} {im.width / K:.1f} {im.height / K:.1f}')


def gradient(w, h, stops, horizontal=True):
    im = Image.new('RGBA', (w, h))
    n = w if horizontal else h
    d = ImageDraw.Draw(im)
    for i in range(n):
        t = i / max(1, n - 1) * (len(stops) - 1)
        a, b = stops[int(t)], stops[min(len(stops) - 1, int(t) + 1)]
        u = t - int(t)
        c = tuple(round(a[j] + (b[j] - a[j]) * u) for j in range(4))
        d.line((i, 0, i, h) if horizontal else (0, i, w, i), fill=c)
    return im


def rounded(im, r):
    m = Image.new('L', im.size, 0)
    ImageDraw.Draw(m).rounded_rectangle((0, 0, im.width - 1, im.height - 1), radius=r, fill=255)
    out = Image.new('RGBA', im.size, (0, 0, 0, 0))
    out.paste(im, (0, 0), m)
    return out


def words(text, weight, size, fill, height=30, tracking=0.0):
    fo = f(weight, size)
    probe = ImageDraw.Draw(Image.new('RGBA', (1, 1)))
    width = sum(probe.textlength(ch, font=fo) + tracking * K for ch in text) if tracking else probe.textlength(text, font=fo)
    im = Image.new('RGBA', (round(width + px(4)), px(height)), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    x = px(2)
    if tracking:
        for ch in text:
            d.text((x, px(height) / 2 + px(0.5)), ch, font=fo, fill=fill, anchor='lm')
            x += d.textlength(ch, font=fo) + tracking * K
    else:
        d.text((x, px(height) / 2 + px(0.5)), text, font=fo, fill=fill, anchor='lm')
    return im


def key_cap(label):
    fo = f('ExtraBold', 13 if len(label) > 1 else 14)
    probe = ImageDraw.Draw(Image.new('RGBA', (1, 1)))
    w = max(px(20), probe.textlength(label, font=fo) + px(10))
    im = Image.new('RGBA', (round(w), px(20)), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, im.width - 1, im.height - 1), radius=px(4), fill=WHITE)
    d.text((im.width / 2, im.height / 2 + px(0.5)), label, font=fo, fill=(18, 16, 24, 255), anchor='mm')
    return im


def card(w, h, stops, title_small, title):
    im = Image.new('RGBA', (px(w), px(h)), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, im.width - 1, im.height - 1), radius=px(18), fill=PANEL)
    band = rounded(gradient(px(w), px(5), stops), px(2))
    im.alpha_composite(band, (0, 0))
    m = Image.new('L', im.size, 0)
    ImageDraw.Draw(m).rounded_rectangle((0, 0, im.width - 1, im.height - 1), radius=px(18), fill=255)
    x = px(22)
    fo = f('Bold', 14)
    for ch in title_small:
        d.text((x, px(30)), ch, font=fo, fill=PINK, anchor='ls')
        x += d.textlength(ch, font=fo) + 3.2 * K
    d.text((px(20), px(64)), title, font=f('BlackItalic', 44), fill=WHITE, anchor='ls')
    # The line over the keys.
    d.line((px(20), px(h - 44), px(w - 20), px(h - 44)), fill=(255, 255, 255, 30), width=K)
    out = Image.new('RGBA', im.size, (0, 0, 0, 0))
    out.paste(im, (0, 0), m)
    return out


def chip(label, fill, ink, dot=None):
    fo = f('ExtraBold', 13)
    probe = ImageDraw.Draw(Image.new('RGBA', (1, 1)))
    w = probe.textlength(label, font=fo) + px(18 + (12 if dot else 0))
    im = Image.new('RGBA', (round(w), px(22)), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, im.width - 1, im.height - 1), radius=px(11), fill=fill)
    x = px(9)
    if dot:
        d.ellipse((x, px(8), x + px(7), px(15)), fill=dot)
        x += px(12)
    d.text((x, px(11.5)), label, font=fo, fill=ink, anchor='lm')
    return im


def corner(r, which, colour=PANEL):
    """A corner of `r` that rounds a square photo on the panel: panel colour outside the quarter circle."""
    s = px(r)
    im = Image.new('RGBA', (s, s), colour)
    d = ImageDraw.Draw(im)
    cx = s if 'l' in which else 0
    cy = s if 't' in which else 0
    d.ellipse((cx - s, cy - s, cx + s, cy + s), fill=(0, 0, 0, 0))
    return im


def banner(art: Path):
    """The load banner, Persistent Bodyguard's layout (tools/ui_art.py banner) with the CARS title in place of the logo:
    "PERSISTENT" small, "CARS" big, then the card: MOD BY + apizpudin, SPONSORED SEMAK SCAMMER DI + penipu.my."""
    cw, th, ch = 284, 66, 78

    def mark(name, height):
        m = Image.open(art / name).convert('RGBA')
        return m.resize((round(m.width * height * K / m.height), round(height * K)), Image.LANCZOS)

    apiz, penipu = mark('apizpudin.png', 26), mark('penipu-my.png', 15)
    im = Image.new('RGBA', (px(cw + 6), px(th + 4 + ch)), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    # Title, with a soft dark edge so it reads over any scene.
    fo_small, fo_big = f('Bold', 15), f('BlackItalic', 52)
    x = px(10)
    for ch_ in 'PERSISTENT':
        d.text((x, px(20)), ch_, font=fo_small, fill=PINK, anchor='ls', stroke_width=px(1.5), stroke_fill=(12, 10, 18, 200))
        x += d.textlength(ch_, font=fo_small) + 3.4 * K
    d.text((px(7), px(62)), 'CARS', font=fo_big, fill=WHITE, anchor='ls', stroke_width=px(2), stroke_fill=(12, 10, 18, 220))
    bar = rounded(gradient(px(cw), px(4), [ORANGE, PINK, PURPLE]), px(2))
    c = Image.new('RGBA', (px(cw), px(ch)), (0, 0, 0, 0))
    cd = ImageDraw.Draw(c)
    cd.rounded_rectangle((0, 0, c.width - 1, c.height - 1), radius=px(10), fill=PANEL, outline=PINK, width=round(1.5 * K))
    small = f('Bold', 12)

    def spaced(x, y, text, fill, tracking):
        for ch_ in text:
            cd.text((x, y), ch_, font=small, fill=fill, anchor='ls')
            x += cd.textlength(ch_, font=small) + tracking * K
        return x

    end = spaced(px(14), px(26), 'MOD BY', PINK, 2.0)
    c.alpha_composite(apiz, (round(end + px(8)), round(px(22) - apiz.height / 2)))
    cd.line((px(14), px(41), px(cw - 14), px(41)), fill=(255, 255, 255, 40), width=K)
    end = spaced(px(14), px(63), 'SPONSORED', GREY, 1.6)
    end = spaced(end + px(8), px(63), 'SEMAK SCAMMER DI', WHITE, 1.0)
    c.alpha_composite(penipu, (round(end + px(5)), round(px(59.5) - penipu.height / 2)))
    im.alpha_composite(c, (px(6), px(th + 4)))
    im.alpha_composite(bar, (px(6), px(th + 4)))
    return im


def catalog(path):
    """(model key, name, class) for every vehicle of the spawner's catalog (src/menu/catalog.rs)."""
    src = Path(path).read_text(encoding='utf-8')
    found = []
    for m in re.finditer(r'name:\s*"([^"]+)",\s*names:\s*&\[(.*?)\],\s*keys:\s*&\[(.*?)\]', src, re.S):
        names = re.findall(r'"((?:[^"\\]|\\.)*)"', m.group(2))
        keys = re.findall(r'0x([0-9A-Fa-f]+)', m.group(3))
        found += [(k.upper().zfill(16), n.replace("\\'", "'"), m.group(1)) for n, k in zip(names, keys)]
    return found


def main():
    out = Out(Path(sys.argv[1]))
    out.folder.mkdir(parents=True, exist_ok=True)
    # Cards.
    ph = 74 + HERO_H + 14 + ROW_H * len(ROWS) + 16 + 44
    out.save('cars-card', card(PW, ph, [ORANGE, PINK, PURPLE], 'PERSISTENT', 'CARS'))
    for n in range(MOST + 1):
        ch = 74 + (LR * n + ACT if n else 40) + 12 + 44
        im = card(CW, ch, [PINK, PURPLE], 'WHERE THEY ARE', 'MY CARS')
        d = ImageDraw.Draw(im)
        lx = CW - 22
        for label, col in [('AWAY', DIM), ('OUT', PINK), ('PARKED', TEAL)]:
            fo = f('Bold', 13)
            w = d.textlength(label, font=fo) / K
            d.text((px(lx), px(60)), label, font=fo, fill=GREY, anchor='rs')
            d.ellipse((px(lx - w - 10), px(52), px(lx - w - 4), px(58)), fill=col)
            lx -= w + 22
        if n == 0:
            d.text((px(24), px(74 + 26)), 'Keep a car and it shows here', font=f('Bold', 17), fill=GREY, anchor='ls')
        out.save(f'mycars-{n}', im)
        out.save(f'count-{n}', chip(f'{n} / {MOST} KEPT', (255, 255, 255, 22), WHITE))
    # CARS card rows.
    for name, text in ROWS.items():
        out.save(f'row-{name}-on', words(text, 'ExtraBold', 21, WHITE))
        out.save(f'row-{name}-off', words(text, 'Bold', 21, GREY))
    for n in range(MOST + 1):
        out.save(f'slots-{n}-on', words(f'{n} SLOTS', 'Bold', 17, PINK, height=24))
        out.save(f'slots-{n}-off', words(f'{n} SLOTS', 'Bold', 17, DIM, height=24))
    pick = rounded(gradient(px(PW - 32), px(ROW_H - 4), [(246, 112, 210, 120), (140, 90, 255, 40)]), px(10))
    ImageDraw.Draw(pick).rounded_rectangle((0, px(8), px(3), px(ROW_H - 12)), radius=px(2), fill=WHITE)
    out.save('pick-row', pick)
    pick = rounded(gradient(px(CW - 24), px(LR + ACT - 4), [(246, 112, 210, 95), (140, 90, 255, 30)]), px(12))
    ImageDraw.Draw(pick).rounded_rectangle((0, px(12), px(3), px(LR - 14)), radius=px(2), fill=WHITE)
    out.save('pick-car', pick)
    dim = rounded(gradient(px(CW - 24), px(LR + ACT - 4), [(255, 255, 255, 14), (255, 255, 255, 6)]), px(12))
    out.save('pick-car-idle', dim)
    # Hero.
    out.save('hero-shade', gradient(px(PW - 32), px(HERO_H), [(10, 8, 16, 0), (10, 8, 16, 0), (10, 8, 16, 215)], horizontal=False))
    out.save('hero-empty', rounded(Image.new('RGBA', (px(PW - 32), px(HERO_H)), (255, 255, 255, 14)), px(14)))
    out.save('hero-walk', words('GET IN A CAR TO KEEP IT', 'Bold', 20, GREY))
    out.save('chip-in', chip('YOU ARE IN', (16, 13, 24, 210), WHITE))
    out.save('chip-notkept', chip('NOT KEPT', (255, 255, 255, 40), WHITE))
    for n in range(1, MOST + 1):
        out.save(f'chip-kept-{n}', chip(f'KEPT  ·  SLOT {n}', (60, 220, 190, 235), (14, 40, 36, 255), dot=(14, 40, 36, 255)))
        b = Image.new('RGBA', (px(15), px(14)), (0, 0, 0, 0))
        bd = ImageDraw.Draw(b)
        bd.rounded_rectangle((0, 0, b.width - 1, b.height - 1), radius=px(4), fill=(16, 13, 24, 220))
        bd.text((b.width / 2, b.height / 2 + px(0.5)), str(n), font=f('ExtraBold', 11), fill=WHITE, anchor='mm')
        out.save(f'badge-{n}', b)
        # The same number on the ground, at its parking spot (style A, 2026-12-29).
        s = Image.new('RGBA', (px(32), px(32)), (0, 0, 0, 0))
        d = ImageDraw.Draw(s)
        d.ellipse((1, 1, px(32) - 2, px(32) - 2), fill=PANEL)
        d.ellipse((px(2.6), px(2.6), px(32 - 2.6), px(32 - 2.6)), fill=PINK)
        d.text((px(16), px(16)), str(n), font=f('ExtraBold', 22 if n < 10 else 19), fill=INK, anchor='mm')
        out.save(f'spot-{n}', s)
        out.save(f'loc-home-{n}', words(f'Safehouse  ·  slot {n}', 'Medium', 15, GREY, height=20))
    out.save('loc-in', words('You are in it', 'Medium', 15, GREY, height=20))
    out.save('loc-out', words('Out on the streets', 'Medium', 15, GREY, height=20))
    out.save('loc-away', words('Comes when you get near its slot', 'Medium', 15, GREY, height=20))
    for r in (14, 8):
        for which in ('tl', 'tr', 'bl', 'br'):
            out.save(f'c{r}-{which}', corner(r, which))
    for name, col in {'here': PINK, 'parked': TEAL, 'out': PINK, 'away': DIM}.items():
        dot = Image.new('RGBA', (px(6), px(6)), (0, 0, 0, 0))
        ImageDraw.Draw(dot).ellipse((0, 0, px(6) - 1, px(6) - 1), fill=col)
        out.save(f'dot-{name}', dot)
    # The picked car's three buttons.
    for name, text in ACTIONS.items():
        for on in (True, False):
            fo = f('ExtraBold', 14)
            probe = ImageDraw.Draw(Image.new('RGBA', (1, 1)))
            w = probe.textlength(text, font=fo) + px(26)
            im = Image.new('RGBA', (round(w), px(30)), (0, 0, 0, 0))
            d = ImageDraw.Draw(im)
            d.rounded_rectangle((0, 0, im.width - 1, im.height - 1), radius=px(15), fill=PINK if on else (255, 255, 255, 26))
            d.text((im.width / 2, px(15.5)), text, font=fo, fill=INK if on else WHITE, anchor='mm')
            out.save(f'act-{name}-{"on" if on else "off"}', im)
    # Keys.
    for label in CAPS:
        out.save(f'mcap-{label}', key_cap(label))
    for name, text in FOOT.items():
        out.save(f'f-{name}', words(text, 'Bold', 14, GREY, height=20))
    # Car names and classes, from the spawner's catalog.
    cars = catalog(sys.argv[2])
    for key, name, cls in cars:
        up = name.upper()
        out.save(f'hn-{key}', words(up, 'BlackItalic', 30, WHITE, height=36))
        out.save(f'hc-{key}', words(cls.upper(), 'Bold', 13, PINK, height=18, tracking=2.4))
        out.save(f'ln-{key}-on', words(up, 'ExtraBold', 19, WHITE, height=26))
        out.save(f'ln-{key}-off', words(up, 'Bold', 19, WHITE, height=26))
        out.save(f'ln-{key}-dim', words(up, 'Bold', 19, GREY, height=26))
    out.save('hn-unknown', words('YOUR CAR', 'BlackItalic', 30, WHITE, height=36))
    out.save('ln-unknown-on', words('KEPT CAR', 'ExtraBold', 19, WHITE, height=26))
    out.save('ln-unknown-off', words('KEPT CAR', 'Bold', 19, WHITE, height=26))
    out.save('ln-unknown-dim', words('KEPT CAR', 'Bold', 19, GREY, height=26))
    if len(sys.argv) > 3:
        art = Path(sys.argv[3])
        logo = art / 'cars-logo.png'
        if logo.is_file():
            # The user's logo (vi-text-generator, 2026-12-17), in Persistent Bodyguard's own banner layout.
            sys.path.insert(0, str(Path(__file__).parent))
            import ui_art
            im = Image.open(logo).convert('RGBA')
            # As tall as the Bodyguard logo looks (it is ~2.8 wide to 1): padded at the sides, centred.
            wide = round(im.height * 2.6)
            if wide > im.width:
                padded = Image.new('RGBA', (wide, im.height), (0, 0, 0, 0))
                padded.alpha_composite(im, ((wide - im.width) // 2, 0))
                im = padded
            out.save('banner', ui_art.banner(im, art))
        else:
            out.save('banner', banner(art))
    light_art.save(out.folder)  # no sizes: they are stretched
    (out.folder / 'sizes.txt').write_text('\n'.join(out.sizes) + '\n', encoding='ascii')
    print('made', len(out.sizes), 'pictures for', len(cars), 'cars in', out.folder)


if __name__ == '__main__':
    main()
