#!/usr/bin/env python3
"""Parse Kerosene's wardrobe_catalog.inc (MIT License, ACDevkit/Kerosene)
into a compact binary table for bodySOR (crates/bodysor-core/data/catalog.bin)."""
import re, struct, pathlib

SRC = pathlib.Path("/tmp/kerosene/src/wardrobe_catalog.inc")
OUT = pathlib.Path("/workspace/bodysor/crates/bodysor-core/data/catalog.bin")

text = SRC.read_text(encoding="utf-8")

def extract_block(name):
    pat = r"static const [^{]*\b" + re.escape(name) + r"\[\]\s*=\s*\{(.*?)\n\};"
    m = re.search(pat, text, re.S)
    if not m:
        raise RuntimeError(f"Block {name} not found")
    return m.group(1)

cats_raw = extract_block("kCats")
cats = []
for m in re.finditer(r'\{\s*"([^"]*)"\s*,\s*(\d+)\s*,\s*"([^"]*)"\s*,\s*"([^"]*)"\s*\}', cats_raw):
    cats.append((m.group(1), int(m.group(2)), m.group(3), m.group(4)))

str_raw = extract_block("kStr")
strings = []
for m in re.finditer(r'"((?:\\.|[^"\\])*)"', str_raw):
    s = bytes(m.group(1), "utf-8").decode("unicode_escape")
    strings.append(s)

items_raw = extract_block("kItems")
CAT_PRICE_BASE = {
    "T-Shirts & Tops": (45, 220),
    "Shirts": (65, 340),
    "Sweatshirts": (80, 320),
    "Hoodies": (95, 380),
    "Jackets & Coats": (180, 1250),
    "Vests & Gilets": (110, 480),
    "Bras & Bikini Tops": (55, 240),
    "Bodysuits & Swimsuits": (120, 560),
    "Dresses & Jumpsuits": (160, 1450),
    "Coveralls & Unitards": (150, 680),
    "Pants": (85, 420),
    "Shorts": (55, 240),
    "Skirts": (75, 360),
    "Bikini Bottoms & Leggings": (50, 210),
    "Leggings": (65, 260),
    "Shoes": (95, 780),
    "Socks": (20, 65),
    "Hats & Caps": (40, 260),
    "Helmets": (160, 890),
    "Masks": (75, 540),
    "Glasses": (65, 650),
    "Headphones & Earbuds": (120, 480),
    "Necklaces & Chains": (180, 2800),
    "Watches": (240, 4200),
    "Bracelets": (90, 950),
    "Rings": (120, 1650),
    "Gloves": (45, 240),
    "Bags": (140, 1100),
    "Body Armor": (450, 1850),
    "Outfits & Uniforms": (550, 3200),
    "Hairstyles": (75, 420),
    "Hair Color": (40, 180),
    "Facial Hair": (45, 195),
    "Facial Hair & Brow Color": (35, 140),
    "Eyebrows": (35, 120),
    "Makeup": (40, 260),
    "Nails": (35, 165),
    "Tattoos": (150, 1600),
    "Piercings & Earrings": (85, 920),
    "Grills": (650, 3800),
    "Chest Hair": (35, 125),
    "Other": (90, 450),
}

items = []
for m in re.finditer(r'\{\s*0x([0-9A-Fa-f]+)u\s*,\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*\}', items_raw):
    item_id = int(m.group(1), 16)
    cat = int(m.group(2))
    name_idx = int(m.group(3))
    var_idx = int(m.group(4))
    gender = int(m.group(5))
    flags = int(m.group(6))
    parts = int(m.group(7))
    cat_key = cats[cat][0] if cat < len(cats) else "Other"
    lo, hi = CAT_PRICE_BASE.get(cat_key, (80, 400))
    span = max(1, (hi - lo) // 5)
    price = lo + ((item_id ^ (item_id >> 13)) % (span + 1)) * 5
    items.append((item_id, cat, name_idx, var_idx, gender, flags, parts, min(price, 65000)))

buf = bytearray()
buf.extend(b"BSORCAT1")
buf.extend(struct.pack("<I", len(cats)))
for key, grp, male, female in cats:
    kb, mb, fb = key.encode("utf-8"), male.encode("utf-8"), female.encode("utf-8")
    buf.extend(struct.pack("<BH", grp, len(kb)))
    buf.extend(kb)
    buf.extend(struct.pack("<H", len(mb)))
    buf.extend(mb)
    buf.extend(struct.pack("<H", len(fb)))
    buf.extend(fb)

buf.extend(struct.pack("<I", len(strings)))
for s in strings:
    sb = s.encode("utf-8")
    buf.extend(struct.pack("<H", len(sb)))
    buf.extend(sb)

buf.extend(struct.pack("<I", len(items)))
for row in items:
    buf.extend(struct.pack("<IHHHBBHH", *row))

OUT.parent.mkdir(parents=True, exist_ok=True)
OUT.write_bytes(buf)
print(f"Wrote {OUT}: {len(cats)} categories, {len(strings)} strings, {len(items)} items ({len(buf):,} bytes)")
