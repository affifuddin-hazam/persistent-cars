"""Renders the pictures Persistent Bodyguard draws its menu, banner and aim prompts from (Barlow Condensed, a free
font). The aim prompts are in the game's own style (measured against its GREET row in a 1850x1013 window); the menu
and banner are the logo over one flat dark card with a pink edge (the user's pick, 2026-12-09). Words and key caps are
separate pictures so the caps can follow the keys in the ini: `cap-<LABEL>` for the prompts, `mcap-<LABEL>` in the menu.

Every picture is drawn at K times its size in game-window pixels (at 1013 tall). The size each one takes on screen
is in `sizes.txt` beside them ("name width height", game-window pixels), which the mod reads.

    python -I tools/ui_art.py <out dir> [logo.png]
"""
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

K = 3
WHITE = (250, 250, 252, 255)
GREY = (168, 164, 176, 255)
PINK = (246, 112, 210, 255)
PANEL = (18, 16, 24, 225)
PICK = (246, 112, 210, 46)
DARK = (12, 12, 12, 255)
FONT = 'C:/Windows/Fonts/BarlowCondensed-{}.ttf'

# Aim prompt words (white, right aligned against the cap; the game's style).
PROMPTS = {'stay': 'STAY', 'follow': 'FOLLOW', 'holster': 'HOLSTER', 'arm': 'ARM', 'post': 'BACK TO POST', 'takedown': 'TAKEDOWN', 'mark': 'MARK', 'unmark': 'UNMARK'}
# Menu rows: white when picked, grey when not.
ROWS = {'hire': 'HIRE A BODYGUARD', 'who': 'MODEL', 'weapon': 'WEAPON', 'god': 'GODMODE', 'ff': 'FRIENDLY FIRE', 'posthere': 'POST A GUARD HERE', 'remove': 'REMOVE NEAREST POST',
        'dismiss': 'DISMISS ALL'}
MODELS = [  # persistent-bodyguard-src/src/menu.rs GUARDS, same order
    'PRIVATE SECURITY',
    'ELITE COAST GUARD',
    'PENTHOUSE SECURITY',
    'BOUNCER',
    'GUARDIA',
    'HITMAN',
    "VALENTINA'S BODYGUARD",
    'FEMALE SECURITY',
    'MAFIA ENFORCER',
    'MAFIA ENFORCER 2',
    'CARTEL',
    'CARTEL HOTEL',
    'BIKER',
    'BIKER (FEMALE)',
    'BIKER BAR',
    'M7 MARA',
    'M7 MARA (FEMALE)',
    'KINGFISHERS',
    'CASH CITY',
    'CASH CITY (FEMALE)',
    'GUARDIA (FEMALE)',
    'SAN 4 SAN',
    'LA POLILLA NEGRA',
    'FINAL CHAPTER',
    'BAYVIEW GANG',
    'CHOP SHOP GANG',
    'RECOVERY MERC',
    'NAVY COMBAT SOLDIER',
    'CLUB BOUNCER',
    'HITMAN (STORY)',
    'RAUL',
    'BOOBIE IKE',
]
# The Weapon row's choices: DEFAULT, then the weapons of these classes in the mod's catalog order
# (persistent-bodyguard-src/src/mods/people.rs WEAPON_CLASSES).
WEAPON_CLASSES = ['Pistols', 'Revolvers', 'SMGs', 'Shotguns', 'Assault rifles', 'Tactical rifles', 'Sniper rifles',
                  'Machine guns', 'Launchers', 'Special', 'Melee']
CATALOG = Path(__file__).resolve().parents[2] / 'persistent-bodyguard-src' / 'src' / 'menu' / 'catalog.rs'


def weapon_names() -> list[str]:
    import re
    text = CATALOG.read_text(encoding='utf-8')
    classes = {m.group(1): re.findall(r'"([^"]+)"', m.group(2))
               for m in re.finditer(r'name: "([^"]+)",\s*names: &\[(.*?)\]', text, re.S)}
    return ['DEFAULT'] + [n.upper() for c in WEAPON_CLASSES for n in classes[c]]


FOOT = {'move': 'MOVE', 'choose': 'CHOOSE', 'close': 'CLOSE'}
# Key caps: letters, digits, F keys, and the named keys the ini can use.
CAPS = [chr(c) for c in range(ord('A'), ord('Z') + 1)] + [str(d) for d in range(10)] + [f'F{n}' for n in range(1, 13)] + [
    'ENTER', 'BKSP', 'SPACE', 'TAB', 'ESC', 'UP', 'DOWN', 'LEFT', 'RIGHT', 'INS', 'DEL', 'HOME', 'END', 'PGUP', 'PGDN',
    'NUM0', 'NUM1', 'NUM2', 'NUM3', 'NUM4', 'NUM5', 'NUM6', 'NUM7', 'NUM8', 'NUM9', 'LMB', 'RMB', 'MMB', 'M4', 'M5']

# The menu card (game-window pixels): width, row height, rows from the top, the key line under them.
CARD_W, ROW_H, ROWS_TOP = 360, 40, 10
CARD_H = ROWS_TOP + ROW_H * len(ROWS) + 6 + 44


def font(weight: str, size: float) -> ImageFont.FreeTypeFont:
    return ImageFont.truetype(FONT.format(weight), size * K)


class Out:
    def __init__(self, folder: Path):
        self.folder = folder
        self.sizes: list[str] = []

    def save(self, name: str, im: Image.Image) -> None:
        im.save(self.folder / f'{name}.png')
        self.sizes.append(f'{name} {im.width / K:.1f} {im.height / K:.1f}')


def words(text: str, weight: str, size: float, fill, edge: float = 0, height: float = 30) -> Image.Image:
    """`text` on a transparent picture just wide enough, its middle at half the height."""
    f = font(weight, size)
    probe = ImageDraw.Draw(Image.new('RGBA', (1, 1)))
    width = probe.textlength(text, font=f) + 2 * edge * K + 4 * K
    im = Image.new('RGBA', (round(width), round(height * K)), (0, 0, 0, 0))
    ImageDraw.Draw(im).text((2 * K + edge * K, height * K / 2 + 0.5 * K), text, font=f, fill=fill, anchor='lm',
                            stroke_width=round(edge * K), stroke_fill=DARK)
    return im


def key_cap(label: str, height: float = 25, single: float = 20, many: float = 15, fill=(245, 245, 245, 255)) -> Image.Image:
    """A light key cap, as wide as its label needs (25 tall for the game-style prompts, 20 in the menu)."""
    f = font('ExtraBold', single if len(label) == 1 else many)
    probe = ImageDraw.Draw(Image.new('RGBA', (1, 1)))
    width = max(height * K, probe.textlength(label, font=f) + 10 * K)
    im = Image.new('RGBA', (round(width), round(height * K)), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, im.width - 1, im.height - 1), radius=4 * K, fill=fill)
    d.text((im.width / 2, im.height / 2 + 0.5 * K), label, font=f, fill=(18, 16, 24, 255), anchor='mm')
    return im


def card(height: float) -> Image.Image:
    """The flat dark card with the pink edge."""
    im = Image.new('RGBA', (CARD_W * K, round(height * K)), (0, 0, 0, 0))
    ImageDraw.Draw(im).rounded_rectangle((0, 0, im.width - 1, im.height - 1), radius=12 * K, fill=PANEL, outline=PINK,
                                         width=round(1.5 * K))
    return im


def menu_card() -> Image.Image:
    """The menu's card: the panel and the faint line over the key line (rows and keys are drawn on it)."""
    im = card(CARD_H)
    y = (ROWS_TOP + ROW_H * len(ROWS) + 6) * K
    ImageDraw.Draw(im).line((20 * K, y, (CARD_W - 20) * K, y), fill=(255, 255, 255, 40), width=K)
    return im


def pick() -> Image.Image:
    """The picked row's soft pink highlight with its small mark."""
    w, h = CARD_W - 24, ROW_H - 6
    im = Image.new('RGBA', (w * K, h * K), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, w * K - 1, h * K - 1), radius=8 * K, fill=PICK)
    d.rounded_rectangle((0, 7 * K, 3 * K, (h - 7) * K), radius=2 * K, fill=PINK)
    return im


def spaced(d, x: float, y: float, text: str, f, fill, tracking: float) -> float:
    for ch in text:
        d.text((x, y), ch, font=f, fill=fill, anchor='ls')
        x += d.textlength(ch, font=f) + tracking * K
    return x


def banner(logo: Image.Image, art: Path) -> Image.Image:
    """The load banner, a small corner tag (about a sixth of the screen's height): the logo 260 wide, then a compact
    card of two lines: "MOD BY" + the apizpudin wordmark, then "SPONSORED  SEMAK SCAMMER DI" + the penipu.my wordmark
    (the user's wordmarks, pink versions, in art/)."""
    lw, cw = 260, 284
    lh = round(logo.height * lw / logo.width)

    def mark(name: str, height: float) -> Image.Image:
        m = Image.open(art / name).convert('RGBA')
        return m.resize((round(m.width * height * K / m.height), round(height * K)), Image.LANCZOS)

    # penipu.my reads like a bold word in the sentence: about the small text's height.
    apiz, penipu = mark('apizpudin.png', 26), mark('penipu-my.png', 15)
    ch = 78
    im = Image.new('RGBA', ((cw + 6) * K, (lh + 4 + ch) * K), (0, 0, 0, 0))
    # The logo centred over the card.
    im.alpha_composite(logo.resize((lw * K, lh * K), Image.LANCZOS), (round((6 + cw / 2 - lw / 2) * K), 0))
    c = Image.new('RGBA', (cw * K, ch * K), (0, 0, 0, 0))
    ImageDraw.Draw(c).rounded_rectangle((0, 0, c.width - 1, c.height - 1), radius=10 * K, fill=PANEL, outline=PINK,
                                        width=round(1.5 * K))
    d = ImageDraw.Draw(c)
    x, small = 14 * K, font('Bold', 12)
    # Line 1: MOD BY + apizpudin, centred on y 22.
    end = spaced(d, x, 26 * K, 'MOD BY', small, PINK, 2.0)
    c.alpha_composite(apiz, (round(end + 8 * K), round(22 * K - apiz.height / 2)))
    d.line((x, 41 * K, (cw - 14) * K, 41 * K), fill=(255, 255, 255, 40), width=K)
    # Line 2: SPONSORED SEMAK SCAMMER DI + penipu.my, centred on y 59.
    end = spaced(d, x, 63 * K, 'SPONSORED', small, GREY, 1.6)
    end = spaced(d, end + 8 * K, 63 * K, 'SEMAK SCAMMER DI', small, WHITE, 1.0)
    c.alpha_composite(penipu, (round(end + 5 * K), round(59.5 * K - penipu.height / 2)))
    im.alpha_composite(c, (6 * K, (lh + 4) * K))
    return im


def main() -> None:
    out = Out(Path(sys.argv[1]))
    out.folder.mkdir(parents=True, exist_ok=True)
    for name, text in PROMPTS.items():
        out.save(f'p-{name}', words(text, 'ExtraBold', 23.5, (245, 245, 245, 255), 1.5))
    for label in CAPS:
        out.save(f'cap-{label}', key_cap(label))
        out.save(f'mcap-{label}', key_cap(label, height=20, single=14, many=13, fill=WHITE))
    for name, text in ROWS.items():
        out.save(f'm-{name}-on', words(text, 'Bold', 21, WHITE))
        out.save(f'm-{name}-off', words(text, 'Bold', 21, GREY))
    for i, text in enumerate(MODELS):
        out.save(f'w-{i}-on', words(f'<  {text}  >', 'Bold', 19, PINK))
        out.save(f'w-{i}-off', words(text, 'Bold', 19, GREY))
    for i, text in enumerate(weapon_names()):
        # Long names a little smaller: the row's own word WEAPON is on the same line.
        size = 19 if len(text) <= 20 else 16
        out.save(f'x-{i}-on', words(f'<  {text}  >', 'Bold', size, PINK))
        out.save(f'x-{i}-off', words(text, 'Bold', size, GREY))
    for name, text in {'yes': 'ON', 'no': 'OFF'}.items():
        out.save(f'g-{name}-on', words(text, 'Bold', 19, PINK))
        out.save(f'g-{name}-off', words(text, 'Bold', 19, GREY))
    for name, text in FOOT.items():
        out.save(f'f-{name}', words(text, 'Bold', 13, GREY, height=20))
    out.save('menu-card', menu_card())
    out.save('pick', pick())
    if len(sys.argv) > 2:
        logo = Image.open(sys.argv[2]).convert('RGBA')
        out.save('logo', logo.resize((360 * K, round(logo.height * 360 * K / logo.width)), Image.LANCZOS))
        out.save('banner', banner(logo, Path(sys.argv[2]).parent))
    (out.folder / 'sizes.txt').write_text('\n'.join(out.sizes) + '\n', encoding='ascii')
    print('made', len(out.sizes), 'pictures in', out.folder)


if __name__ == '__main__':
    main()
