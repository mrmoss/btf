"""Bake clothing onto the Quaternius base bodies.

The free Universal Base Characters come in underwear. This paints outfits
(coveralls, uniforms, boots, gloves, hi-vis bands) straight into each body's
texture atlas. Every texel is classified by which bone its triangle is skinned
to and where it sits on the T-posed body, then recoloured. The original
painted shading is kept underneath so folds and form still read.

Usage: python3 -I tools/bake_outfits.py assets/quaternius
Writes <root>/outfits/<sex>_<outfit>_color.jpg and <sex>_<outfit>_normal.jpg.
"""
import json
import os
import sys

import numpy as np
from PIL import Image

ROOT = sys.argv[1]
SIZE = 2048

# Outfit palette: suit (torso/arms), legs, band (None = no bands), gloves
# (None = bare hands), boots, belt, plus whether sleeves are rolled up.
OUTFITS = {
    # Your kit: slate work coverall, hi-vis orange bands, leather gloves.
    "player": dict(suit=(0.20, 0.24, 0.27), legs=(0.20, 0.24, 0.27), band=(0.95, 0.42, 0.06), gloves=(0.30, 0.21, 0.13), boots=(0.11, 0.09, 0.08), belt=(0.10, 0.09, 0.08), rolled=False),
    # Station security: navy fatigues, black gloves and boots, grey arm stripe.
    "guard": dict(suit=(0.08, 0.11, 0.18), legs=(0.07, 0.09, 0.14), band=(0.45, 0.47, 0.5), gloves=(0.05, 0.05, 0.05), boots=(0.04, 0.04, 0.04), belt=(0.05, 0.05, 0.05), rolled=False, carrier=(0.17, 0.19, 0.22)),
    # Dock worker: burnt-orange coverall, sleeves rolled, bare hands.
    "worker": dict(suit=(0.55, 0.32, 0.13), legs=(0.5, 0.29, 0.12), band=(0.85, 0.85, 0.8), gloves=None, boots=(0.15, 0.12, 0.09), belt=(0.12, 0.1, 0.08), rolled=True),
    # Spacer: blue-grey shirt over dark trousers.
    "spacer": dict(suit=(0.3, 0.36, 0.42), legs=(0.14, 0.12, 0.11), band=None, gloves=None, boots=(0.2, 0.13, 0.08), belt=(0.25, 0.16, 0.08), rolled=False),
}

BODIES = {
    "male": ("Superhero_Male_FullBody.gltf", "T_Superhero_Male_Dark.png", "T_Superhero_Male_Normal.png"),
    "female": ("Superhero_Female_FullBody.gltf", "T_Superhero_Female_Dark_BaseColor.png", "T_Superhero_Female_Normal.png"),
}

HEAD, HAND, FOREARM, UPPERARM, TORSO, LEG, FOOT = range(7)


def group(name):
    n = name.lower()
    if n in ("head", "neck_01"):
        return HEAD
    if n.startswith(("hand_", "index", "middle", "pinky", "ring", "thumb")):
        return HAND
    if n.startswith("lowerarm"):
        return FOREARM
    if n.startswith(("upperarm", "clavicle")):
        return UPPERARM
    if n.startswith(("thigh", "calf")):
        return LEG
    if n.startswith(("foot", "ball")):
        return FOOT
    return TORSO


def load(path):
    g = json.load(open(path))
    buf = open(os.path.join(os.path.dirname(path), g["buffers"][0]["uri"]), "rb").read()

    def acc(i):
        a = g["accessors"][i]
        bv = g["bufferViews"][a["bufferView"]]
        dt = {5126: np.float32, 5121: np.uint8, 5123: np.uint16, 5125: np.uint32}[a["componentType"]]
        n = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[a["type"]]
        off = bv.get("byteOffset", 0) + a.get("byteOffset", 0)
        size = np.dtype(dt).itemsize * n
        stride = bv.get("byteStride") or size
        raw = np.frombuffer(buf, dtype=np.uint8, count=stride * (a["count"] - 1) + size, offset=off)
        rows = np.lib.stride_tricks.as_strided(raw, shape=(a["count"], size), strides=(stride, 1))
        return np.frombuffer(rows.copy().tobytes(), dtype=dt).reshape(a["count"], n)

    # The body is the mesh with the most vertices.
    prim = max((m["primitives"][0] for m in g["meshes"]), key=lambda p: g["accessors"][p["attributes"]["POSITION"]]["count"])
    at = prim["attributes"]
    joints = [g["nodes"][j]["name"] for j in g["skins"][0]["joints"]]
    pos, uv = acc(at["POSITION"]), acc(at["TEXCOORD_0"])
    jo, we = acc(at["JOINTS_0"]), acc(at["WEIGHTS_0"])
    idx = acc(prim["indices"]).reshape(-1, 3)
    dom = jo[np.arange(len(jo)), np.argmax(we, axis=1)]
    groups = np.array([group(joints[j]) for j in dom])
    return pos, uv, groups, idx


def rasterize(pos, uv, groups, idx):
    """Per-texel body-part group and T-pose position."""
    cls = np.full((SIZE, SIZE), -1, np.int8)
    where = np.zeros((SIZE, SIZE, 3), np.float32)
    px = uv * SIZE
    for tri in idx:
        a, b, c = px[tri]
        lo = np.floor(np.minimum(np.minimum(a, b), c)).astype(int).clip(0, SIZE - 1)
        hi = np.ceil(np.maximum(np.maximum(a, b), c)).astype(int).clip(0, SIZE - 1)
        xs, ys = np.meshgrid(np.arange(lo[0], hi[0] + 1), np.arange(lo[1], hi[1] + 1))
        p = np.stack([xs + 0.5, ys + 0.5], -1)
        v0, v1, v2 = b - a, c - a, p - a
        den = v0[0] * v1[1] - v1[0] * v0[1]
        if abs(den) < 1e-9:
            continue
        w1 = (v2[..., 0] * v1[1] - v1[0] * v2[..., 1]) / den
        w2 = (v0[0] * v2[..., 1] - v2[..., 0] * v0[1]) / den
        w0 = 1 - w1 - w2
        inside = (w0 >= -0.01) & (w1 >= -0.01) & (w2 >= -0.01)
        if not inside.any():
            continue
        g3 = groups[tri]
        # Majority group for the triangle (ties go to the first vertex).
        vals, counts = np.unique(g3, return_counts=True)
        g = vals[np.argmax(counts)]
        q = w0[..., None] * pos[tri[0]] + w1[..., None] * pos[tri[1]] + w2[..., None] * pos[tri[2]]
        yy, xx = ys[inside], xs[inside]
        cls[yy, xx] = g
        where[yy, xx] = q[inside]
    # Dilate into the gutters between UV islands so seams don't show.
    for _ in range(6):
        empty = cls < 0
        if not empty.any():
            break
        for dy, dx in ((0, 1), (0, -1), (1, 0), (-1, 0)):
            src_c = np.roll(cls, (dy, dx), (0, 1))
            src_w = np.roll(where, (dy, dx), (0, 1))
            fill = empty & (src_c >= 0)
            cls[fill] = src_c[fill]
            where[fill] = src_w[fill]
            empty = cls < 0
    return cls, where


def bake(sex, cls, where, albedo, normal, name, o):
    x, y, z = where[..., 0], where[..., 1], where[..., 2]
    ax = np.abs(x)
    lum = albedo @ np.array([0.3, 0.55, 0.15], np.float32)
    # Broad shading only: blur away small painted details (navel, nipples, veins).
    small = Image.fromarray((lum * 255).astype(np.uint8)).resize((96, 96), Image.BILINEAR).resize((SIZE, SIZE), Image.BILINEAR)
    lum = np.asarray(small, np.float32) / 255
    shade = np.clip((lum / 0.55) ** 0.6, 0.65, 1.2)[..., None]
    rng = np.random.default_rng(7)
    weave = 1.0 + (rng.random((SIZE, SIZE)) - 0.5)[..., None] * 0.06

    def paint(mask, rgb, k=1.0):
        out[mask] = (np.array(rgb, np.float32) * shade[mask] * weave[mask] * k).clip(0, 1)
        clothed[mask] = True

    out = albedo.copy()
    clothed = np.zeros((SIZE, SIZE), bool)
    head_skin = (cls == HEAD) & (y > 1.47)
    hands = cls == HAND
    # Everything that isn't bare head (or bare hands) gets the suit.
    body = ~head_skin & ~hands & (cls >= 0)
    if o["rolled"]:
        body &= ~((cls == FOREARM) & (ax > 0.52))
    paint(body, o["suit"])
    legs = body & ((cls == LEG) | ((cls == TORSO) & (y < 0.97)))
    paint(legs, o["legs"])
    paint(body & (y > 0.95) & (y < 1.01) & ((cls == TORSO) | (cls == LEG)), o["belt"])
    # Collar band and front zip.
    paint(body & (cls == HEAD), o["suit"], 0.8)
    paint(body & (ax < 0.007) & (z > 0) & (y > 1.0) & (y < 1.46) & (cls == TORSO), o["belt"])
    # Chest pockets.
    pocket = body & (cls == TORSO) & (z > 0.04) & (y > 1.27) & (y < 1.37) & (ax > 0.045) & (ax < 0.13)
    paint(pocket, o["suit"], 0.82)
    if o["band"] is not None:
        paint(body & (cls == UPPERARM) & (ax > 0.33) & (ax < 0.38), o["band"])
        paint(body & (cls == LEG) & (y > 0.34) & (y < 0.39), o["band"])
    if o["gloves"] is not None:
        paint(hands | ((cls == FOREARM) & (ax > 0.6)), o["gloves"])
    paint((cls == FOOT) | (body & (y < 0.28)), o["boots"])
    if o.get("carrier"):
        # A fitted plate carrier, painted on: front and back panels, darker
        # edges, rows of webbing, raised in the normal map.
        plate = body & (cls == TORSO) & (y > 1.06) & (y < 1.44) & (ax < 0.16)
        edge = plate & ((y < 1.08) | (y > 1.42) | (ax > 0.145))
        webbing = plate & (y < 1.2) & (((y * 100).astype(int) % 4) == 0)
        paint(plate, o["carrier"])
        paint(edge | webbing, o["belt"])
        out_plate = plate
    else:
        out_plate = None
    # Flatten the sculpted body detail under cloth (keep a little), add weave.
    n = normal.copy()
    flat = np.array([0.5, 0.5, 1.0], np.float32)
    n[clothed] = n[clothed] * 0.35 + flat * 0.65
    if out_plate is not None:
        # Plates are flat and hard: no body detail through them.
        n[out_plate] = flat
    n[clothed, :2] += (rng.random((int(clothed.sum()), 2)) - 0.5) * 0.03
    os.makedirs(os.path.join(ROOT, "outfits"), exist_ok=True)
    # Mask for recolouring at runtime (aliens): R = bare skin, G = cloth.
    skin = ~clothed & (cls >= 0) & ((y > 1.3) | (cls == HAND) | (cls == FOREARM))
    cloth = clothed & body & ~((cls == FOOT) | (y < 0.28))
    if o["gloves"] is not None:
        cloth &= ~(hands | ((cls == FOREARM) & (ax > 0.6)))
    mask = np.zeros((SIZE, SIZE, 3), np.uint8)
    mask[skin, 0] = 255
    mask[cloth, 1] = 255
    Image.fromarray(mask).resize((SIZE // 2, SIZE // 2), Image.BILINEAR).save(os.path.join(ROOT, "outfits", f"{sex}_{name}_mask.png"))
    Image.fromarray((out * 255).astype(np.uint8)).save(os.path.join(ROOT, "outfits", f"{sex}_{name}_color.jpg"), quality=90)
    Image.fromarray((n.clip(0, 1) * 255).astype(np.uint8)).save(os.path.join(ROOT, "outfits", f"{sex}_{name}_normal.jpg"), quality=92)


for sex, (gltf, color, nrm) in BODIES.items():
    pos, uv, groups, idx = load(os.path.join(ROOT, "body", gltf))
    cls, where = rasterize(pos, uv, groups, idx)
    albedo = np.asarray(Image.open(os.path.join(ROOT, "body", color)).convert("RGB").resize((SIZE, SIZE)), np.float32) / 255
    normal = np.asarray(Image.open(os.path.join(ROOT, "body", nrm)).convert("RGB").resize((SIZE, SIZE)), np.float32) / 255
    for name, o in OUTFITS.items():
        bake(sex, cls, where, albedo, normal, name, o)
        print("baked", sex, name)
