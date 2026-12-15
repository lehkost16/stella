#!/usr/bin/env python3
"""Extract all 234 playable 5-star World Flipper characters + 6 elemental
training dummy targets from jpcdn into a compact lossless asset pack.
"""

import csv
import hashlib
import io
import math
import os
import re
import struct
import sys
import zlib

import gi
gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf

SALT = "K6R9T9Hz22OpeIGEWB0ui6c6PYFQnJGy"
UNIT_STD_SEQS = [
    "neutral", "walk_front", "walk_back", "skill_ready", "kachidoki",
    "into_coffin", "ghost_raise", "ghost_neutral", "revive",
]
UNIT_SP_SEQS = ["special_land", "special_pose"]
DUMMY_SEQS = [
    "neutral", "wince_ready", "stun_ready",
    "attack_initial", "attack_charge", "attack_action", "attack_fire", "dead",
]
DUMMIES = [
    ("enemy_wooden_dummy_fire",    0),
    ("enemy_wooden_dummy_water",   1),
    ("enemy_wooden_dummy_thunder", 2),
    ("enemy_wooden_dummy_wind",    3),
    ("enemy_wooden_dummy",         4),
    ("enemy_wooden_dummy_dark",    5),
]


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


def decode_om_text(files_dir: str, logical: str) -> dict:
    fp = jpcdn_path(files_dir, logical)
    if not fp: return {}
    return {k: zlib.decompress(v).decode("utf-8") for k, v in decode_om_raw(open(fp, "rb").read()).items()}


def load_amf3(files_dir: str, logical: str):
    fp = jpcdn_path(files_dir, logical)
    if not fp: return None
    return AMF3(zlib.decompress(open(fp, "rb").read(), -15)).read()


def fix_png_bytes(fp: str) -> bytes:
    raw = bytearray(open(fp, "rb").read())
    if raw[:4] == b"\x89png": raw[1:4] = b"PNG"
    return bytes(raw)


def decode_png_rgba(png_bytes: bytes):
    loader = GdkPixbuf.PixbufLoader.new_with_type("png")
    loader.write(png_bytes)
    loader.close()
    pb = loader.get_pixbuf()
    if not pb.get_has_alpha(): pb = pb.add_alpha(False, 0, 0, 0)
    w, h, rs = pb.get_width(), pb.get_height(), pb.get_rowstride()
    px = pb.get_pixels()
    buf = bytearray(w * h * 4)
    for y in range(h):
        buf[y * w * 4 : (y + 1) * w * 4] = px[y * rs : y * rs + w * 4]
    return w, h, buf


def write_png(path: str, w: int, h: int, rgba: bytes):
    def chunk(tag: bytes, data: bytes) -> bytes:
        c = tag + data
        return struct.pack(">I", len(data)) + c + struct.pack(">I", zlib.crc32(c) & 0xFFFFFFFF)
    raw = bytearray()
    for y in range(h):
        raw.append(0)
        raw.extend(rgba[y * w * 4 : (y + 1) * w * 4])
    ihdr = struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(bytes(raw), 6)) + chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(png)


def clean_line(s: str) -> str:
    return re.sub(r"\s+", " ", s.replace("\r\n", " ").replace("\n", " ").replace("\t", " ")).strip()


def parse_speech(raw_csv: str):
    join_l, evo_l, homes = "", "", []
    if not raw_csv: return join_l, evo_l, homes
    for r in csv.reader(io.StringIO(raw_csv)):
        if len(r) < 4: continue
        txt = clean_line(r[3])
        if not txt: continue
        tag = r[4].strip() if len(r) > 4 else ""
        if "join" in tag: join_l = txt
        elif "evolution" in tag: evo_l = txt
        else: homes.append(txt)
    return join_l, evo_l, homes


def build_seq(atlas, tl, seq_name: str, sheet_id: int):
    if not atlas or not tl: return "once", []
    seq = next((s for s in tl.get("sequences", []) if s.get("name") == seq_name), None)
    if not seq: return "once", []
    kind = str(seq.get("kind", "once"))
    b, e = int(seq["begin"]), int(seq["end"])
    numbered = []
    for f in atlas:
        m = re.search(r"(\d+)$", f.get("n", ""))
        if not m: continue
        num = int(m.group(1))
        if b <= num <= e: numbered.append((num, f))
    numbered.sort(key=lambda t: t[0])
    if not numbered: return kind, []

    out = []
    n_cnt = len(numbered)
    avg_step = max(1, (e - b + 1) // n_cnt)
    for idx, (num, f) in enumerate(numbered):
        if idx + 1 < n_cnt:
            hold = max(1, numbered[idx + 1][0] - num)
        else:
            rem = e - num + 1
            hold = max(rem, min(avg_step, 6)) if rem <= 1 and n_cnt > 1 else max(1, rem)
        fw, fh = int(f.get("fw", f["w"])), int(f.get("fh", f["h"]))
        fx, fy = int(f.get("fx", 0)), int(f.get("fy", 0))
        rot = 1 if f.get("r", False) else 0
        out.append((sheet_id, int(f["x"]), int(f["y"]), int(f["w"]), int(f["h"]),
                    -fx - (fw // 2), -fy - (fh // 2), rot, hold))
    return kind, out


def extract_body_meta(tl):
    body_r, hp_y = 8.3, -10.0
    if not tl: return body_r, hp_y
    for c in tl.get("circles", []):
        if c.get("path") == "unit_body":
            for fr in c.get("frames", []):
                if fr.get("data"):
                    body_r = float(fr["data"][0].get("r", 8.3)); break
    for pt in tl.get("points", []):
        if pt.get("path") == "hp_gauge":
            for fr in pt.get("frames", []):
                if fr.get("data"):
                    hp_y = float(fr["data"][0].get("y", -10.0)); break
    return body_r, hp_y


def blit_thumb(thumbs_rgba, grid_w, cx, cy, sw, sh, srgba, frame):
    _, x, y, w, h, _, _, rot, _ = frame
    wu, hu = (h, w) if rot else (w, h)
    dst_ox = (32 - wu) // 2
    dst_oy = 30 - hu if 30 - hu >= 1 else (32 - hu) // 2
    for ay in range(h):
        for ax in range(w):
            dx = dst_ox + (ay if rot else ax)
            dy = dst_oy + ((w - 1 - ax) if rot else ay)
            if 0 <= dx < 32 and 0 <= dy < 32 and (x + ax) < sw and (y + ay) < sh:
                si = ((y + ay) * sw + (x + ax)) * 4
                if srgba[si + 3] == 0: continue
                di = ((cy * 32 + dy) * grid_w + (cx * 32 + dx)) * 4
                thumbs_rgba[di : di + 4] = srgba[si : si + 4]


def main():
    jpcdn = sys.argv[1] if len(sys.argv) > 1 else os.path.expanduser("~/Data/Media/jpcdn")
    out_dir = sys.argv[2] if len(sys.argv) > 2 else os.path.join(
        os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "assets"
    )
    files_dir = os.path.join(jpcdn, "files")
    chars_dir = os.path.join(out_dir, "chars")
    dummies_dir = os.path.join(out_dir, "dummies")
    os.makedirs(chars_dir, exist_ok=True)
    os.makedirs(dummies_dir, exist_ok=True)

    chars = decode_om_text(files_dir, "master/character/character.orderedmap")
    texts = decode_om_text(files_dir, "master/character/character_text.orderedmap")
    speech = decode_om_text(files_dir, "master/character/character_speech.orderedmap")
    sk_fp = jpcdn_path(files_dir, "master/skill/action_skill.orderedmap")
    skills_outer = decode_om_raw(open(sk_fp, "rb").read()) if sk_fp else {}

    entries = []
    for cid, row in chars.items():
        if int(cid) >= 700000: continue
        cols = next(csv.reader([row]))
        dev, rar, elem = cols[0], cols[2], int(cols[3])
        if rar != "5": continue
        pf_type = int(cols[6]) if len(cols) > 6 and cols[6].isdigit() else 0
        sk_key = cols[8] if len(cols) > 8 and cols[8] else dev
        role = cols[26] if len(cols) > 26 else "Attacker"

        std_png_fp = jpcdn_path(files_dir, f"character/{dev}/pixelart/sprite_sheet.png")
        std_atl_p = f"character/{dev}/pixelart/sprite_sheet.atlas.amf3.deflate"
        std_tl_p = f"character/{dev}/pixelart/pixelart.timeline.amf3.deflate"
        if not std_png_fp or not jpcdn_path(files_dir, std_atl_p) or not jpcdn_path(files_dir, std_tl_p):
            continue

        tcols = next(csv.reader([texts.get(cid, "")])) if cid in texts else [dev]
        name_jp = clean_line(tcols[0]) if len(tcols) > 0 and tcols[0] else dev
        title_jp = clean_line(tcols[3]) if len(tcols) > 3 else ""
        skill_jp = clean_line(tcols[4]) if len(tcols) > 4 else ""

        skill_wait, skill_cat = 500, "atk_front"
        if sk_key in skills_outer:
            inner = decode_om_raw(skills_outer[sk_key])
            if inner:
                srow = zlib.decompress(next(iter(inner.values()))).decode("utf-8")
                scols = next(csv.reader([srow]))
                if len(scols) > 2 and scols[2]: skill_cat = scols[2].split("/")[-1]
                if len(scols) > 4 and scols[4].isdigit(): skill_wait = int(scols[4])

        entries.append((elem, int(cid), cid, dev, name_jp, title_jp, skill_jp,
                        pf_type, role, skill_wait, skill_cat, std_png_fp, std_atl_p, std_tl_p))

    entries.sort(key=lambda e: (e[0], e[1]))
    grid_cols = 16
    grid_rows = max(1, math.ceil(len(entries) / grid_cols))
    thumbs_w, thumbs_h = grid_cols * 32, grid_rows * 32
    thumbs_rgba = bytearray(thumbs_w * thumbs_h * 4)

    catalog_rows = []
    for idx, item in enumerate(entries):
        (elem, _, cid, dev, name_jp, title_jp, skill_jp,
         pf_type, role, skill_wait, skill_cat, std_png_fp, std_atl_p, std_tl_p) = item
        cdir = os.path.join(chars_dir, dev)
        os.makedirs(cdir, exist_ok=True)

        std_bytes = fix_png_bytes(std_png_fp)
        open(os.path.join(cdir, "std.png"), "wb").write(std_bytes)
        std_atl = load_amf3(files_dir, std_atl_p)
        std_tl = load_amf3(files_dir, std_tl_p)
        body_r, hp_y = extract_body_meta(std_tl)

        sp_png_fp = jpcdn_path(files_dir, f"character/{dev}/pixelart/special_sprite_sheet.png")
        sp_atl = load_amf3(files_dir, f"character/{dev}/pixelart/special_sprite_sheet.atlas.amf3.deflate")
        sp_tl = load_amf3(files_dir, f"character/{dev}/pixelart/special.timeline.amf3.deflate")
        has_sp = 0
        if sp_png_fp and sp_atl and sp_tl:
            open(os.path.join(cdir, "sp.png"), "wb").write(fix_png_bytes(sp_png_fp))
            has_sp = 1

        all_seqs = {sn: build_seq(std_atl, std_tl, sn, 0) for sn in UNIT_STD_SEQS}
        for sn in UNIT_SP_SEQS:
            all_seqs[sn] = build_seq(sp_atl, sp_tl, sn, 1) if has_sp else ("once", [])

        with open(os.path.join(cdir, "anim.txt"), "w", encoding="utf-8") as af:
            af.write(f"META {body_r:.2f} {hp_y:.2f}\n")
            for sn in UNIT_STD_SEQS + UNIT_SP_SEQS:
                kind, frs = all_seqs[sn]
                af.write(f"SEQ {sn} {kind} {len(frs)}\n")
                for fr in frs:
                    af.write(" ".join(str(x) for x in fr) + "\n")

        neu = all_seqs["neutral"][1] or all_seqs["walk_front"][1]
        foot_y = (neu[0][6] + (neu[0][3] if neu[0][7] else neu[0][4])) if neu else 1
        sw, sh, srgba = decode_png_rgba(std_bytes)
        if neu:
            blit_thumb(thumbs_rgba, thumbs_w, idx % grid_cols, idx // grid_cols, sw, sh, srgba, neu[0])

        join_l, evo_l, homes = parse_speech(speech.get(cid, ""))
        if not join_l and homes: join_l = homes[0]
        if not evo_l and len(homes) > 1: evo_l = homes[-1]
        catalog_rows.append("\t".join([
            cid, dev, name_jp, title_jp, str(elem), skill_jp, str(has_sp), str(foot_y),
            str(pf_type), role, str(skill_wait), skill_cat,
            join_l, evo_l, "||".join(l.replace("|", " ") for l in homes[:6]),
        ]))

    write_png(os.path.join(out_dir, "thumbs.png"), thumbs_w, thumbs_h, bytes(thumbs_rgba))
    open(os.path.join(out_dir, "catalog.tsv"), "w", encoding="utf-8").write("\n".join(catalog_rows) + "\n")

    # Extract all 6 real elemental training dummy targets from jpcdn!
    dummy_ok = 0
    for dev, elem in DUMMIES:
        png_fp = jpcdn_path(files_dir, f"character/{dev}/pixelart/sprite_sheet.png")
        atl = load_amf3(files_dir, f"character/{dev}/pixelart/sprite_sheet.atlas.amf3.deflate")
        tl = load_amf3(files_dir, f"character/{dev}/pixelart/pixelart.timeline.amf3.deflate")
        if not png_fp or not atl or not tl: continue
        ddir = os.path.join(dummies_dir, f"elem_{elem}")
        os.makedirs(ddir, exist_ok=True)
        open(os.path.join(ddir, "std.png"), "wb").write(fix_png_bytes(png_fp))
        body_r, hp_y = extract_body_meta(tl)
        with open(os.path.join(ddir, "anim.txt"), "w", encoding="utf-8") as af:
            af.write(f"META {body_r:.2f} {hp_y:.2f}\n")
            for sn in DUMMY_SEQS:
                kind, frs = build_seq(atl, tl, sn, 0)
                af.write(f"SEQ {sn} {kind} {len(frs)}\n")
                for fr in frs:
                    af.write(" ".join(str(x) for x in fr) + "\n")
        dummy_ok += 1

    print(f"Extracted {len(entries)} ★5 units + {dummy_ok} elemental training dummies -> {out_dir}")


if __name__ == "__main__":
    main()
