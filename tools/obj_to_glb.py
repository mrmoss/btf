"""Convert OBJ models (with MTL materials and textures) to .glb for Bevy.

Handles several materials per model, MTL colours (Kd, Ke) and texture maps
(map_Kd, map_Ke, bump/norm), TGA textures (re-encoded, downsized), and
recolouring. Centres the model and scales it to a target size.

Single model:
  python3 -I tools/obj_to_glb.py in.obj out.glb --length 26 \
      [--diffuse t.png] [--normal t.png] [--emission t.png] \
      [--up z] [--yaw 180] [--origin centre|base] [--tint 0.5,0.5,0.5]
Batch (JSON list of {"obj":..., "out":..., <option>: ...}):
  python3 -I tools/obj_to_glb.py --batch manifest.json
"""
import argparse
import io
import json
import os
import struct
import sys

import numpy as np
from PIL import Image


def parse_mtl(path):
    mats, cur = {}, None
    if not path or not os.path.exists(path):
        return mats
    base = os.path.dirname(path)
    for line in open(path, encoding="latin-1"):
        p = line.strip().split()
        if not p:
            continue
        k = p[0].lower()
        if k == "newmtl":
            cur = mats.setdefault(" ".join(p[1:]), {})
        elif cur is None:
            continue
        elif k == "kd":
            cur["kd"] = [float(x) for x in p[1:4]]
        elif k == "ke":
            cur["ke"] = [float(x) for x in p[1:4]]
        elif k in ("map_kd", "map_ke", "map_bump", "bump", "norm", "map_normal"):
            tex = os.path.join(base, p[-1].replace("\\", "/"))
            key = {"map_kd": "diffuse", "map_ke": "emission"}.get(k, "normal")
            if os.path.exists(tex):
                cur[key] = tex
    return mats


def image_bytes(path, max_size, linear):
    img = Image.open(path)
    has_alpha = img.mode in ("RGBA", "LA") or "transparency" in img.info
    img = img.convert("RGBA" if has_alpha else "RGB")
    if max(img.size) > max_size:
        s = max_size / max(img.size)
        img = img.resize((max(1, int(img.width * s)), max(1, int(img.height * s))), Image.LANCZOS)
    buf = io.BytesIO()
    if has_alpha or linear:
        img.save(buf, "PNG", optimize=True)
        return buf.getvalue(), "image/png"
    img.save(buf, "JPEG", quality=90)
    return buf.getvalue(), "image/jpeg"


def convert(o):
    obj = o["obj"]
    mtl_path = None
    pos, uv, nrm = [], [], []
    groups = {}  # material -> (corner map, P, T, N, idx)
    order = []
    cur = "default"
    with open(obj, encoding="latin-1") as f:
        for line in f:
            if line.startswith("v "):
                pos.append([float(x) for x in line.split()[1:4]])
            elif line.startswith("vt "):
                uv.append([float(x) for x in line.split()[1:3]])
            elif line.startswith("vn "):
                nrm.append([float(x) for x in line.split()[1:4]])
            elif line.startswith("mtllib "):
                mtl_path = os.path.join(os.path.dirname(obj), line.split(None, 1)[1].strip())
            elif line.startswith("usemtl "):
                cur = line.split(None, 1)[1].strip()
            elif line.startswith("f "):
                if cur not in groups:
                    groups[cur] = ({}, [], [], [], [])
                    order.append(cur)
                corners, P, T, N, I = groups[cur]
                face = []
                for c in line.split()[1:]:
                    if c not in corners:
                        parts = (c.split("/") + ["", ""])[:3]
                        vi = int(parts[0])
                        vi = vi - 1 if vi > 0 else len(pos) + vi
                        ti = int(parts[1]) if parts[1] else 0
                        ti = ti - 1 if ti > 0 else (len(uv) + ti if ti < 0 else -1)
                        ni = int(parts[2]) if parts[2] else 0
                        ni = ni - 1 if ni > 0 else (len(nrm) + ni if ni < 0 else -1)
                        corners[c] = len(P)
                        P.append(pos[vi])
                        T.append(uv[ti] if ti >= 0 else [0.0, 0.0])
                        N.append(nrm[ni] if ni >= 0 else [0.0, 0.0, 0.0])
                    face.append(corners[c])
                for k in range(1, len(face) - 1):
                    I.extend([face[0], face[k], face[k + 1]])
    mtls = parse_mtl(o.get("mtl") or mtl_path)

    # Orientation: Z-up sources become Y-up; optional yaw.
    def orient(a):
        a = np.array(a, np.float32).reshape(-1, 3)
        if o.get("up") == "z":
            a = np.stack([a[:, 0], a[:, 2], -a[:, 1]], 1)
        yaw = np.radians(o.get("yaw", 0.0))
        if yaw:
            c, s = np.cos(yaw), np.sin(yaw)
            a = np.stack([a[:, 0] * c + a[:, 2] * s, a[:, 1], -a[:, 0] * s + a[:, 2] * c], 1)
        return a

    allP = orient(np.concatenate([np.array(groups[m][1], np.float32) for m in order]))
    lo, hi = allP.min(0), allP.max(0)
    centre = (lo + hi) / 2
    if o.get("origin", "centre") == "base":
        centre[1] = lo[1]
    if "scale" in o:
        scale = o["scale"]
    elif "height" in o:
        scale = o["height"] / max(hi[1] - lo[1], 1e-6)
    else:
        scale = o["length"] / max(hi[0] - lo[0], hi[2] - lo[2], 1e-6)
    tint = np.array(o.get("tint", [1, 1, 1]), np.float32)
    max_tex = o.get("max_tex", 1024)

    blob = bytearray()
    views, accessors, images, textures, materials, prims = [], [], [], [], [], []
    tex_cache = {}

    def view(data, target=None):
        while len(blob) % 4:
            blob.append(0)
        v = {"buffer": 0, "byteOffset": len(blob), "byteLength": len(data)}
        if target:
            v["target"] = target
        views.append(v)
        blob.extend(data)
        return len(views) - 1

    def accessor(arr, kind, comp, target, minmax=False):
        a = {"bufferView": view(arr.tobytes(), target), "componentType": comp, "count": len(arr), "type": kind}
        if minmax:
            a["min"] = arr.min(0).tolist()
            a["max"] = arr.max(0).tolist()
        accessors.append(a)
        return len(accessors) - 1

    def texture(path, linear=False):
        if path not in tex_cache:
            data, mime = image_bytes(path, max_tex, linear)
            images.append({"bufferView": view(data), "mimeType": mime})
            textures.append({"source": len(images) - 1})
            tex_cache[path] = len(textures) - 1
        return tex_cache[path]

    for name in order:
        _, P, T, N, I = groups[name]
        if not I:
            continue
        P = (orient(P) - centre) * scale
        N = orient(N)
        ln = np.linalg.norm(N, axis=1, keepdims=True)
        T = np.array(T, np.float32)
        T[:, 1] = 1.0 - T[:, 1]
        I = np.array(I, np.uint32)
        if (ln < 1e-6).any():
            # Missing normals: flat-shade from the faces.
            F = I.reshape(-1, 3)
            fn = np.cross(P[F[:, 1]] - P[F[:, 0]], P[F[:, 2]] - P[F[:, 0]])
            acc = np.zeros_like(P)
            for k in range(3):
                np.add.at(acc, F[:, k], fn)
            N = acc
            ln = np.linalg.norm(N, axis=1, keepdims=True)
        N = N / np.maximum(ln, 1e-6)
        m = mtls.get(name, {})
        diffuse = o.get("diffuse") or m.get("diffuse")
        normal = o.get("normal") or m.get("normal")
        emission = o.get("emission") or m.get("emission")
        base = np.array(m.get("kd", [0.8, 0.8, 0.8]), np.float32)
        if diffuse:
            base = np.ones(3, np.float32)
        base = (base * tint).clip(0, 1)
        mat = {"name": name, "pbrMetallicRoughness": {"baseColorFactor": base.tolist() + [1.0], "metallicFactor": o.get("metallic", 0.3), "roughnessFactor": o.get("roughness", 0.6)}}
        if diffuse:
            mat["pbrMetallicRoughness"]["baseColorTexture"] = {"index": texture(diffuse)}
        if normal:
            mat["normalTexture"] = {"index": texture(normal, linear=True)}
        ke = np.array(m.get("ke", [0, 0, 0]), np.float32)
        if emission:
            mat["emissiveTexture"] = {"index": texture(emission)}
            mat["emissiveFactor"] = [1.0, 1.0, 1.0]
        elif ke.max() > 0.01:
            mat["emissiveFactor"] = ke.tolist()
        if o.get("double_sided"):
            mat["doubleSided"] = True
        materials.append(mat)
        prims.append({
            "attributes": {
                "POSITION": accessor(P.astype(np.float32), "VEC3", 5126, 34962, True),
                "NORMAL": accessor(N.astype(np.float32), "VEC3", 5126, 34962),
                "TEXCOORD_0": accessor(T, "VEC2", 5126, 34962),
            },
            "indices": accessor(I, "SCALAR", 5125, 34963),
            "material": len(materials) - 1,
        })

    gltf = {
        "asset": {"version": "2.0", "generator": "btf obj_to_glb"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0, "name": "model"}],
        "meshes": [{"primitives": prims}],
        "materials": materials,
        "buffers": [{"byteLength": 0}],
        "bufferViews": views,
        "accessors": accessors,
    }
    if images:
        gltf["images"] = images
        gltf["textures"] = textures
    while len(blob) % 4:
        blob.append(0)
    gltf["buffers"][0]["byteLength"] = len(blob)
    js = json.dumps(gltf).encode()
    while len(js) % 4:
        js += b" "
    os.makedirs(os.path.dirname(o["out"]) or ".", exist_ok=True)
    with open(o["out"], "wb") as f:
        f.write(struct.pack("<III", 0x46546C67, 2, 12 + 8 + len(js) + 8 + len(blob)))
        f.write(struct.pack("<II", len(js), 0x4E4F534A) + js)
        f.write(struct.pack("<II", len(blob), 0x004E4942) + bytes(blob))
    size = (hi - lo) * scale
    print(f"{o['out']}: {sum(len(groups[m][4]) for m in order) // 3} tris, {len(materials)} mats, size {size.round(2).tolist()}, {len(blob) // 1024} KB")


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("obj", nargs="?")
    ap.add_argument("out", nargs="?")
    ap.add_argument("--batch")
    ap.add_argument("--length", type=float)
    ap.add_argument("--height", type=float)
    ap.add_argument("--diffuse")
    ap.add_argument("--normal")
    ap.add_argument("--emission")
    ap.add_argument("--up")
    ap.add_argument("--yaw", type=float, default=0.0)
    ap.add_argument("--origin", default="centre")
    ap.add_argument("--tint")
    ap.add_argument("--roughness", type=float, default=0.6)
    ap.add_argument("--metallic", type=float, default=0.3)
    a = ap.parse_args()
    if a.batch:
        jobs = json.load(open(a.batch))
        root = os.path.dirname(os.path.abspath(a.batch))
        for job in jobs:
            try:
                convert(job)
            except Exception as e:  # keep going; report what failed
                print(f"FAILED {job.get('obj')}: {e}", file=sys.stderr)
    else:
        o = {k: v for k, v in vars(a).items() if v is not None and k != "batch"}
        if "tint" in o:
            o["tint"] = [float(x) for x in o["tint"].split(",")]
        if "length" not in o and "height" not in o:
            sys.exit("need --length or --height")
        convert(o)
