"""Draw the layered landscape for the default Stellarium profile banner.

Optional asset build: python scripts/sky.py (NumPy and Pillow).
"""
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw


W, H = 2560, 640
rng = np.random.default_rng(819)
y, x = np.mgrid[:H, :W].astype("f")
x /= W
y /= H


def noise(w, h):
    small = Image.fromarray(rng.standard_normal((h, w), dtype="f"))
    return np.asarray(small.resize((W, H), Image.Resampling.BICUBIC))


def paint(pixels, color, alpha):
    pixels += (color - pixels) * alpha.clip(0, 1)[..., None]


def gradient(t, stops):
    pos, cols = zip(*stops)
    return np.stack([np.interp(t, pos, c) for c in zip(*cols)], axis=-1).astype("f")


def img(pixels):
    return Image.fromarray(pixels.clip(0, 255).astype("uint8"))


mist = sum(noise(22 * 2**i, 5 * 2**i) * 0.53**i for i in range(7))
grain = noise(W, H)
sunset = np.exp(-((x - 0.78) / .22)**2)
sky = gradient(y + mist * .017, [
    (0, (29, 22, 70)), (.25, (65, 45, 136)), (.53, (128, 90, 199)),
    (.72, (209, 137, 208)), (.82, (255, 181, 165)), (1, (115, 70, 148)),
])
sky *= (.23 + .77 * np.exp(-((x - .755) / .34)**2))[..., None]
sky += np.array([54, 20, 7]) * (sunset * np.exp(-((y - .68) / .18)**2))[..., None]
clouds = sum(noise(9 * 2**i, 16 * 2**i) * .56**i for i in range(7))
band = np.exp(-((y - 1.7 + 2.1 * x - .05 * mist) / .19)**2)
sky += np.array([64, 38, 88]) * (band * np.maximum(0, .44 + .34 * mist + .13 * clouds))[..., None]
paint(sky, [255, 204, 224], (clouds - 1.05) * .18 * (y > .4) * sunset)
sky += (grain * 2)[..., None]

stars = img(sky)
draw = ImageDraw.Draw(stars, "RGBA")
for _ in range(3200):
    sx, sy = int(rng.random() * W), int(rng.random() * H * .74)
    size = rng.exponential(.58)
    strength = int(rng.uniform(65, 220) * (1.05 - sy / H))
    draw.ellipse((sx-size, sy-size, sx+size, sy+size), fill=(243, 237, 255, strength))
    if size > 2.9:
        for radius in (4, 7, 12):
            draw.ellipse((sx-radius, sy-radius, sx+radius, sy+radius), fill=(189, 171, 255, 22))
        for j in range(1, 12):
            a = int(215 * (1 - j / 12))
            for dx, dy in [(j, 0), (-j, 0), (0, j), (0, -j)]:
                draw.point((sx+dx, sy+dy), (255, 246, 255, a))
for sx, sy, length in [(.524, .33, 144), (.897, .216, 103), (.444, .45, 66), (.346, .22, 93)]:
    for j in range(length):
        px, py = sx * W + j, sy * H - j * .43
        draw.line((px, py, px+1, py-.43), fill=(250, 241, 255, int(211 * (1 - j / length)**2)), width=2)
sky = np.array(stars, dtype="f")

# Oblique, translucent rings. Draw the near arc over the planet.
dx, dy = (x - .751) * W/H, y - .391
r = .293
u, v = dx * .943 - dy * .333, dy * .943 + dx * .333
rho = np.hypot(u, v * 7.2) / r
stripes = np.interp(rho, [1.12, 1.22, 1.27, 1.35, 1.5, 1.53, 1.56, 1.7, 1.79,
                         1.83, 1.845, 1.88, 1.92, 1.98, 2.01, 2.08, 2.09, 2.12],
                    [0, .06, .12, .04, .32, .53, .25, .72, .55, .76, .04, .05,
                     .67, .29, .07, .02, .37, 0]) * (1 + .13 * np.sin(rho * 380))
distance = np.hypot(dx, dy) / r
sky += np.array([57, 57, 103]) * np.exp(-np.abs(distance - 1) * 2.9)[..., None]
paint(sky, [255, 217, 242], stripes)
z = np.sqrt(np.maximum(0, 1 - distance**2))
facing = (-dx * .66 - dy * .72) / r
day = (facing - z * .24 + .12).clip(0, 1)
atmosphere = (1 - z)**3
lat = v / r - .085 * z + .013 * mist
belt = .56 * np.sin(lat * 19) + .27 * np.sin(lat * 61) + .13 * np.cos(lat * 134)
world = gradient(day**.66, [(0, (61, 39, 126)), (.3, (111, 69, 182)),
                            (.69, (191, 142, 236)), (1, (255, 219, 233))])
world += np.array([36, 29, 19]) * ((belt + clouds * .27 + grain * .13) * (.12 + day))[..., None]
paint(world, [208, 158, 231], (dy / r + .37) * .49)
paint(world, [255, 242, 255], atmosphere * (.66 + facing * .72))
paint(sky, world, (1 - distance) * 220)
paint(sky, [255, 228, 247], stripes * (v > 0) * (.94 - .6 * (u > .18)))
sky += np.array([80, 67, 39]) * np.exp(-np.abs(distance - 1) * 55)[..., None] * day[..., None]

for sx, sy, radius in [(.593, .284, .043), (.88, .402, .018)]:
    mx, my = (x - sx) * W/H, y - sy
    d = np.hypot(mx, my) / radius
    sky += np.array([30, 22, 57]) * np.exp(-d**2 * .5)[..., None]
    paint(sky, [103, 73, 157], (1 - d) * 60)
    paint(sky, [255, 228, 246], (d**4 + (-mx-my)/radius*.64) * (d < 1))


def ridge(knots, amplitude):
    base = np.interp(x[0], np.linspace(0, 1, len(knots)), knots)
    for i in range(8):
        n = 24 * 2**i
        base += np.interp(x[0], np.linspace(0, 1, n), rng.normal(0, amplitude * .64**i, n))
    return base


# Snow highlights, distant mountain silhouettes and a narrow strip of lake.
for heights, color, amp in [
    ([.69, .5, .72, .55, .5, .64, .46, .71, .53, .69, .56, .66, .76, .64, .58, .54, .67], [150, 89, 172], .025),
    ([.53, .7, .6, .72, .47, .66, .6, .41, .64, .71, .55, .68, .79, .68, .47, .62, .69], [85, 53, 138], .029),
    ([.72, .81, .7, .82, .56, .71, .48, .67, .53, .63, .72, .8, .84, .74, .71, .47, .59], [50, 35, 99], .021),
]:
    line = ridge(heights, amp)
    depth = y - line
    # The horizontal offset carves slopes that catch the sunset.
    side = np.interp(x + np.sign(.76 - x) * np.maximum(0, depth) * .16, x[0], line)
    sun = ((side - line) * 11 + mist * .072 + .02 * grain).clip(0, 1)
    sun *= np.exp(-np.abs(depth) * 9)
    hills = np.array(color) + np.array([177, 115, 93]) * sun[..., None]
    paint(hills, [252, 160, 199], sunset * ((y - .55) * 1.95).clip(0, .58))
    paint(sky, hills, (depth > 0).astype("f"))
water = np.exp(-((x - .748) / .086)**2)
reflection = (water + noise(85, 540) * .112) * np.exp(-np.abs(y-.823)*8)
sea = np.array([64, 48, 117]) + np.array([191, 125, 82]) * reflection[..., None]
paint(sky, sea, (y >= .823).astype("f"))
sky *= (1 - .7 * (1 - sunset) * y)[..., None]

image = img(sky)
draw = ImageDraw.Draw(image, "RGBA")
for heights, color, scale in [
    ([.65,.68,.54,.71,.66,.53,.63,.54,.7,.68,.81,.84,.85,.8,.65,.52,.43], (40,27,83), 22),
    ([.74,.67,.6,.69,.7,.63,.69,.75,.68,.78,.83,.89,.92,.85,.71,.63,.62], (24,19,57), 62),
    ([.6,.73,.71,.68,.6,.74,.68,.64,.75,.81,.91,.94,1.01,.93,.85,.76,.65], (12,12,34), 133),
]:
    base = ridge(heights, .013)
    for j in range(W):
        top = base[j]*H
        draw.line((j, top, j, H), fill=color)
        if rng.random() > .32:
            continue
        height = (1 - .97 * np.exp(-((j/W - .745)/.125)**2)) * rng.uniform(.14, 1) * scale
        draw.line((j, top-height, j, top+1), fill=color, width=max(1, int(height*.021)))
        for frac in np.linspace(.05, .96, max(2, int(height*.46))):
            yy = top - height * (1 - frac)
            size = height * (.13 * frac + .014)
            draw.polygon([(j, yy - size * .76), (j-size * rng.uniform(.45, 1), yy+size*.48),
                          (j+size * rng.uniform(.45, 1), yy+size*.54)], fill=color)

output = Path(__file__).resolve().parents[1] / "ui" / "sky.webp"
output.parent.mkdir(exist_ok=True)
image.save(output, quality=91, method=6)
