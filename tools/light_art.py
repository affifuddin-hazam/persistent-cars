"""The light of a line on the ground (the parking bays, src/bays.rs): python -I light_art.py <ui folder>
light-<n>.png: a soft round spot, bright in the middle, gone at its edge (2.4 times as far as its bell is wide, as SPOT in
src/bays.rs). n: the colour, 0 to 23 from the back to the front of a kept car's bay, 24 a free one's."""
import math, sys
from pathlib import Path
from PIL import Image
SPOT, TONES, SIZE = 2.4, 24, 64
ORANGE, PINK, PURPLE, ICE = (255, 150, 90), (246, 112, 210), (140, 90, 255), (190, 225, 255)


def colour(n):
    if n == TONES:
        return ICE
    t = (n + .5) / TONES
    a, b, k = (PURPLE, PINK, t * 2) if t < .5 else (PINK, ORANGE, t * 2 - 1)
    return tuple(round(x + (y - x) * k) for x, y in zip(a, b))


def save(folder):
    at = [((2 * i + 1) / SIZE - 1) * SPOT for i in range(SIZE)]
    end = math.exp(-SPOT ** 2 / 2)
    alpha = [round(255 * max(0., (math.exp(-(x * x + y * y) / 2) - end) / (1 - end))) for y in at for x in at]
    for n in range(TONES + 1):
        im = Image.new('RGBA', (SIZE, SIZE))
        im.putdata([colour(n) + (a,) for a in alpha])
        im.save(Path(folder) / f'light-{n}.png', optimize=True)


if __name__ == '__main__':
    save(sys.argv[1])
    print('made', TONES + 1, 'pictures')
