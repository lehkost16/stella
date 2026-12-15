#!/usr/bin/env python3
"""Extract real World Flipper battle skill VFX (.action.dsl + .parts.amf3.deflate)
for all 234 playable ★5 characters into assets/chars/<dev>/{vfx.png, vfx.json}.
Pure stdlib Python (no external dependencies).
"""

import csv
import hashlib
import json
import math
import os
import struct
import sys
import zlib

SALT = "K6R9T9Hz22OpeIGEWB0ui6c6PYFQnJGy"


class AMF3:
    def __init__(self, data: bytes):
        self.d, self.p = data, 0
        self.strs, self.objs, self.traits = [], [], []

    def u8(self) -> int:
        b = self.d[self.p]; self.p += 1; return b

    def u29(self) -> int:
        val = 0
        for _ in range(3):
            b = self.u8()
            if b < 0x80: return (val << 7) | b
            val = (val << 7) | (b & 0x7F)
        return (val << 8) | self.u8()

    def s29(self) -> int:
        v = self.u29()
        return v - 0x20000000 if v >= 0x10000000 else v

    def read_str(self) -> str:
        ref = self.u29()
        if (ref & 1) == 0: return self.strs[ref >> 1]
        n = ref >> 1
        if n == 0: return ""
        s = self.d[self.p : self.p + n].decode("utf-8", "replace")
        self.p += n; self.strs.append(s); return s

    def read(self):
        t = self.u8()
        if t in (0, 1): return None
        if t == 2: return False
        if t == 3: return True
        if t == 4: return self.s29()
        if t == 5:
            v = struct.unpack(">d", self.d[self.p : self.p + 8])[0]
            self.p += 8; return v
        if t == 6: return self.read_str()
        if t == 9:
            ref = self.u29()
            if (ref & 1) == 0: return self.objs[ref >> 1]
            arr = []; self.objs.append(arr)
            while self.read_str(): self.read()
            for _ in range(ref >> 1): arr.append(self.read())
            return arr
        if t == 10:
            ref = self.u29()
            if (ref & 1) == 0: return self.objs[ref >> 1]
            if (ref & 2) == 0: tr = self.traits[ref >> 2]
            else:
                tr = (self.read_str(), bool(ref & 4), bool(ref & 8),
                      [self.read_str() for _ in range(ref >> 4)])
                self.traits.append(tr)
            obj = {}; self.objs.append(obj)
            for k in tr[3]: obj[k] = self.read()
            if tr[2]:
                while True:
                    k = self.read_str()
                    if not k: break
                    obj[k] = self.read()
            return obj
        raise ValueError(f"Unsupported AMF3 tag {t:#x}")


def jpcdn_path(files_dir: str, logical: str):
    h = hashlib.sha1((logical + SALT).encode("utf-8")).hexdigest()
    p = os.path.join(files_dir, h)
    return p if os.path.exists(p) else None


def decode_om_raw(raw: bytes) -> dict:
    iz = struct.unpack("<I", raw[:4])[0]
    idx = zlib.decompress(raw[4 : 4 + iz])
    data = raw[4 + iz :]
    cnt = struct.unpack("<I", idx[:4])[0]
    kb = idx[4 + cnt * 8 :]
    out = {}; kp = vp = 0
    for i in range(cnt):
        ke, ve = struct.unpack("<II", idx[4 + i * 8 : 12 + i * 8])
        out[kb[kp:ke].decode("utf-8")] = data[vp:ve]
        kp, vp = ke, ve
    return out


def load_amf3(files_dir: str, logical: str):
    fp = jpcdn_path(files_dir, logical)
    if not fp: return None
    return AMF3(zlib.decompress(open(fp, "rb").read(), -15)).read()


def fix_png_bytes(fp: str) -> bytes:
    raw = bytearray(open(fp, "rb").read())
    if raw[:4] == b"\x89png": raw[1:4] = b"PNG"
    return bytes(raw)


def find_effects(obj, out):
    if isinstance(obj, list):
        if len(obj) >= 2 and obj[0] == "SpecifyEffectDirectly" and isinstance(obj[1], str):
            if obj[1] not in out:
                out.append(obj[1])
        for v in obj:
            find_effects(v, out)
    elif isinstance(obj, dict):
        for v in obj.values():
            find_effects(v, out)


def resolve_fx(files_dir: str, fx: str):
    p_parts = jpcdn_path(files_dir, fx + ".parts.amf3.deflate")
    if not p_parts:
        return None
    parent = os.path.dirname(fx)
    stem = os.path.basename(parent)
    for base in [fx, f"{parent}/{stem}", f"{parent}/sprite_sheet"]:
        p_png = jpcdn_path(files_dir, base + ".png")
        p_atl = jpcdn_path(files_dir, base + ".atlas.amf3.deflate")
        if p_png and p_atl:
            return (base, p_png, base + ".atlas.amf3.deflate")
    return None


def mat_mul(m1, m2):
    a1, b1, c1, d1, x1, y1 = m1
    a2, b2, c2, d2, x2, y2 = m2
    return (
        a1 * a2 + c1 * b2,
        b1 * a2 + d1 * b2,
        a1 * c2 + c1 * d2,
        b1 * c2 + d1 * d2,
        a1 * x2 + c1 * y2 + x1,
        b1 * x2 + d1 * y2 + y1,
    )


def sample_bounds(vfx):
    """Estimate native visual bounds [x0, y0, x1, y1] across the effect timeline."""
    groups = vfx["groups"]
    txs = vfx["tx"]
    imgs = vfx["imgs"]
    total = max(1, vfx["total"])
    xs, ys = [], []

    def walk(gi, frame_f, pm, depth=0):
        if depth > 14 or gi >= len(groups):
            return
        for sp in groups[gi]["s"]:
            local_t = frame_f - sp[2]
            if local_t < 0:
                continue
            l_arr = sp[3]
            acc = 0.0
            chosen = None
            for ki, kf in enumerate(l_arr):
                dur = kf[2]
                if local_t < acc + dur:
                    chosen = (ki, local_t - acc, dur)
                    break
                acc += dur
            if chosen is None:
                continue
            ki, sub_t, dur = chosen
            kf0 = l_arr[ki]
            t0 = txs[kf0[0]]
            if kf0[3] != 0 and ki + 1 < len(l_arr) and dur > 0:
                t1 = txs[l_arr[ki + 1][0]]
                u = max(0.0, min(1.0, sub_t / float(dur)))
                m = tuple(t0[j] + (t1[j] - t0[j]) * u for j in range(6))
            else:
                m = tuple(t0)
            wm = mat_mul(pm, m)
            if sp[0]:
                cg = sp[1]
                ct = max(1, groups[cg]["t"])
                rm, rf = kf0[4], kf0[5]
                if rm == 0:
                    cf = float(rf)
                elif rm == 1:
                    cf = float((rf + sub_t) % ct)
                else:
                    cf = min(float(ct - 1), float(rf + sub_t))
                walk(cg, cf, wm, depth + 1)
            else:
                ii = sp[1]
                if 0 <= ii < len(imgs):
                    fw, fh = imgs[ii][6], imgs[ii][7]
                    a, b, c, d, tx, ty = wm
                    for px, py in ((0, 0), (fw, 0), (0, fh), (fw, fh)):
                        xs.append(a * px + c * py + tx)
                        ys.append(b * px + d * py + ty)

    steps = 16
    for k in range(steps):
        f = (total - 1) * (k / max(1, steps - 1))
        walk(0, f, (1.0, 0.0, 0.0, 1.0, 0.0, 0.0))

    if not xs:
        return [-64.0, -64.0, 64.0, 64.0]
    # Use 3rd..97th percentile to ignore single-frame stray corner flashes.
    xs.sort(); ys.sort()
    lo = int(len(xs) * 0.02)
    hi = max(lo, int(len(xs) * 0.98) - 1)
    x0, x1 = xs[lo], xs[hi]
    y0, y1 = ys[lo], ys[hi]
    # Also compute absolute max bounds for dirty-rect safety
    ax0, ax1 = xs[0], xs[-1]
    ay0, ay1 = ys[0], ys[-1]
    return (x0, y0, x1, y1, ax0, ay0, ax1, ay1)


def compile_vfx(parts, atl_list):
    atl = {f["n"]: f for f in atl_list}
    imgs = []
    for item in parts["i"]:
        f = atl.get(item["p"])
        if not f:
            imgs.append([0, 0, 1, 1, 0, 0, 1, 1, 0])
            continue
        rot = 1 if f.get("r", False) else 0
        uw = int(f["h"]) if rot else int(f["w"])
        uh = int(f["w"]) if rot else int(f["h"])
        fw = int(f.get("fw") or uw)
        fh = int(f.get("fh") or uh)
        fx_off = -int(f.get("fx") or 0)
        fy_off = -int(f.get("fy") or 0)
        imgs.append([int(f["x"]), int(f["y"]), int(f["w"]), int(f["h"]), fx_off, fy_off, fw, fh, rot])

    txs = [
        [
            round(t["a"] / 4096.0, 4),
            round(t["b"] / 4096.0, 4),
            round(t["c"] / 4096.0, 4),
            round(t["d"] / 4096.0, 4),
            round(t["x"] / 4096.0, 2),
            round(t["y"] / 4096.0, 2),
        ]
        for t in parts["t"]
    ]
    curves = [[round(v / 1_000_000.0, 4) for v in c] for c in parts.get("c", [])]

    groups = []
    for g in parts["g"]:
        subs = []
        for sp in g["s"]:
            su = int(sp["s"]) & 0xFFFFFFFF
            is_g = (su & 0x80000000) != 0
            start = su & 0x7FFFFFFF
            kfs = []
            for kf in sp["l"]:
                mu = int(kf.get("m", 0)) & 0xFFFFFFFF
                tx_i = mu >> 12
                al = mu & 0xFF
                if "t" in kf and kf["t"] is not None:
                    tu = int(kf["t"]) & 0xFFFFFFFF
                    dur = max(1, tu & 0xFFFF)
                    th = tu >> 16
                    if th == 0:
                        tw = 0
                    elif th == 0xFE:
                        tw = -1  # linear
                    else:
                        tw = (th >> 2) + 1  # curve index + 1
                else:
                    dur = 1
                    tw = 0
                ru = int(kf.get("r", 0)) & 0xFFFFFFFF
                rm = ru >> 30
                rf = ru & 0x3FFFFFFF
                kfs.append([tx_i, al, dur, tw, rm, rf])
            subs.append([1 if is_g else 0, int(sp["i"]), start, kfs])
        groups.append({"t": max(1, int(g["t"])), "s": subs})

    # Cap overly long continuous loop effects at 140 ticks (~2.3s) so desktop bursts stay snappy.
    total = min(140, max(1, groups[0]["t"]))
    vfx = {"total": total, "imgs": imgs, "tx": txs, "curves": curves, "groups": groups}
    b = sample_bounds(vfx)
    if len(b) == 8:
        x0, y0, x1, y1, ax0, ay0, ax1, ay1 = b
        span = max(24.0, max(x1 - x0, y1 - y0))
        scale = max(0.45, min(1.65, 220.0 / span))
        cx = 0.5 * (x0 + x1)
        cy = 0.5 * (y0 + y1)
        ox = round(-cx * scale, 1)
        oy = round(-cy * scale - 32.0, 1)
        bounds = [
            round(ax0 * scale + ox - 8.0, 1),
            round(ay0 * scale + oy - 8.0, 1),
            round(ax1 * scale + ox + 8.0, 1),
            round(ay1 * scale + oy + 8.0, 1),
        ]
    else:
        scale, ox, oy, bounds = 1.0, 0.0, -32.0, [-96.0, -128.0, 96.0, 64.0]

    vfx["scale"] = round(scale, 3)
    vfx["ox"] = ox
    vfx["oy"] = oy
    vfx["bounds"] = bounds
    return vfx


def main():
    jpcdn = sys.argv[1] if len(sys.argv) > 1 else os.path.expanduser("~/Data/Media/jpcdn")
    out_dir = sys.argv[2] if len(sys.argv) > 2 else os.path.join(
        os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "assets"
    )
    files_dir = os.path.join(jpcdn, "files")
    chars_dir = os.path.join(out_dir, "chars")

    chars = {
        k: zlib.decompress(v).decode("utf-8")
        for k, v in decode_om_raw(open(jpcdn_path(files_dir, "master/character/character.orderedmap"), "rb").read()).items()
    }
    skills_outer = decode_om_raw(open(jpcdn_path(files_dir, "master/skill/action_skill.orderedmap"), "rb").read())

    extracted = 0
    total_png = 0
    total_json = 0

    for cid, row in chars.items():
        if int(cid) >= 700000:
            continue
        cols = next(csv.reader([row]))
        dev, rar = cols[0], cols[2]
        if rar != "5":
            continue
        cdir = os.path.join(chars_dir, dev)
        if not os.path.isdir(cdir):
            continue

        sk_key = cols[8] if len(cols) > 8 and cols[8] else dev
        dsl_path = None
        if sk_key in skills_outer:
            inner = decode_om_raw(skills_outer[sk_key])
            if inner:
                srow = zlib.decompress(next(iter(inner.values()))).decode("utf-8")
                scols = next(csv.reader([srow]))
                if len(scols) > 7 and scols[7]:
                    dsl_path = scols[7] + ".action.dsl.amf3.deflate"
        dsl = load_amf3(files_dir, dsl_path) if dsl_path else None
        fxs = []
        if dsl:
            find_effects(dsl, fxs)

        cands = []
        for fx in fxs:
            res = resolve_fx(files_dir, fx)
            if not res:
                continue
            base, p_png, atl_logical = res
            parts = load_amf3(files_dir, fx + ".parts.amf3.deflate")
            if not parts or not parts.get("g") or not parts.get("i"):
                continue
            nl = os.path.basename(fx).lower()
            mult = 1.0
            if any(k in nl for k in ("_hit", "hit_", "_end", "ready", "charge", "back", "shadow", "disappear")):
                mult *= 0.20
            if any(k in nl for k in ("_player", "_character", "appearance")):
                mult *= 0.45
            if any(k in nl for k in ("explosion", "burst", "beam", "tornado", "all", "main", "convergence", "slash", "laser")):
                mult *= 1.6
            score = len(parts["i"]) * min(160, max(1, parts["g"][0]["t"])) * mult
            cands.append((score, fx, p_png, atl_logical, parts))

        if not cands:
            continue
        cands.sort(key=lambda x: -x[0])
        _, fx, p_png, atl_logical, parts = cands[0]
        atl_list = load_amf3(files_dir, atl_logical)
        vfx = compile_vfx(parts, atl_list)

        png_bytes = fix_png_bytes(p_png)
        with open(os.path.join(cdir, "vfx.png"), "wb") as f:
            f.write(png_bytes)
        json_bytes = json.dumps(vfx, separators=(",", ":")).encode("utf-8")
        with open(os.path.join(cdir, "vfx.json"), "wb") as f:
            f.write(json_bytes)

        extracted += 1
        total_png += len(png_bytes)
        total_json += len(json_bytes)

    print(f"Extracted {extracted} real skill VFX: PNG={total_png/1024/1024:.2f} MB, JSON={total_json/1024/1024:.2f} MB")


if __name__ == "__main__":
    main()
