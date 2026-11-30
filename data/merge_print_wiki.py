#!/usr/bin/env python3
"""Merge https://print.wiki/data/paper-sizes/ into data/page-sizes.json.

Usage (from the repository root):

    python3 data/merge_print_wiki.py           # merge from the committed snapshot
    python3 data/merge_print_wiki.py --fetch   # re-download the page, refresh the snapshot, merge

The snapshot data/sources/print-wiki-paper-sizes.tsv keeps the parsed table
(format name, series, mm, inches) so the merge is reproducible offline.
The merge is idempotent: running it again on its own output changes nothing.

Rules
* Each print.wiki series maps onto a catalogue family (FAMILY).
* A print.wiki row matches an existing entry by explicit alias (ALIASES) or by
  its generated id. Matching entries whose size agrees (within 1 mm, either
  orientation) are kept unchanged. On disagreement print.wiki wins: the size is
  replaced, `source` points at print.wiki and `notes` records the old value.
* Unmatched rows are added with `source` = the print.wiki URL.
* print.wiki gives whole millimetres even for inch-based sizes. For inch-based
  series (IMPERIAL) both sides are snapped to the nearest 1/8 in when each is
  within 0.51 mm of it, so e.g. 216 x 279 becomes exactly 8.5 x 11 in.
* Rows that repeat an earlier row (same name and size) are skipped, as are
  rows in REJECT, which are evident data errors on print.wiki.
* Untrimmed 1/2, 1/4, 1/8 and 1/16 folds are derived from each Indian sheet.
"""

import html
import json
import re
import sys
import unicodedata
import urllib.request
from pathlib import Path

URL = "https://print.wiki/data/paper-sizes/"
DATA = Path(__file__).resolve().parent
CATALOGUE = DATA / "page-sizes.json"
SNAPSHOT = DATA / "sources" / "print-wiki-paper-sizes.tsv"

FAMILY = {
    "A": "iso", "B": "iso", "C": "iso", "German": "iso", "RAW": "iso",
    "Architectural": "us", "US": "us",
    "Engineering": "engineering",
    "Billboard": "billboard",
    "Books": "book-uk-india",  # trade paperback formats are moved to "trade" below
    "Business Cards": "business-card",
    "Canadian": "canadian",
    "Chinese": "chinese",
    "Columbian": "colombian",
    "French": "french",
    "Indian": "book-uk-india",
    "International Envelope": "envelope",
    "US Envelope": "envelope",
    "Japanese": "japanese",
    "Newspaper": "newspaper",
    "Photographic": "photo",
    "Postcard": "postcard",
    "Poster": "poster",
    "Russian": "russian",
    "Specialist": "misc",
    "Traditional British": "book-uk-india",
}
TRADE_BOOKS = {"A Format", "B Format", "C Format", "Mass Market Paperback",
               "Trade Paperback", "Hardcover"}

# id prefix for newly added rows, per series
PREFIX = {
    "A": "", "B": "", "C": "", "German": "din", "RAW": "", "Architectural": "",
    "US": "us", "Engineering": "", "Billboard": "billboard", "Books": "book",
    "Business Cards": "bc", "Canadian": "ca", "Chinese": "cn", "Columbian": "co",
    "French": "fr", "Indian": "", "International Envelope": "env",
    "US Envelope": "env-us", "Japanese": "jp", "Newspaper": "np",
    "Photographic": "photo", "Postcard": "postcard", "Poster": "poster",
    "Russian": "ru", "Specialist": "chart", "Traditional British": "uk",
}

IMPERIAL = {"US", "US Envelope", "Traditional British", "Indian", "Architectural",
            "Engineering", "Billboard", "Photographic", "Postcard", "Poster",
            "Books", "Business Cards", "Newspaper"}

# (series, print.wiki name) -> existing catalogue id
ALIASES = {
    ("German", "DIN Lang"): "flyer-third-a4",
    ("US", "Government-Letter"): "govt-letter",
    ("US", "Government-Legal"): "govt-legal",
    ("International Envelope", "C6/C5"): "env-c65",
    ("US Envelope", "A-2 (Lady Grey)"): "env-a2",
    ("US Envelope", "A-7"): "env-a7",
    ("Newspaper", "US Broadsheet"): "np-broadsheet-us",
    ("Business Cards", "US / Canada"): "bc-us",
    ("Business Cards", "European"): "bc-eu",
    ("Business Cards", "India"): "bc-in",
    ("Business Cards", "Japan"): "bc-jp",
    ("Postcard", "4x6"): "postcard-us",
    ("Postcard", "6x9"): "postcard-us2",
    ("Books", "A Format"): "trade-a-format",
    ("Books", "B Format"): "trade-b-format",
    ("Books", "C Format"): "trade-c-format",
}
# Traditional sheet names shared by "US" and "Traditional British" that map onto
# our sheet-* entries. "Foolscap" is deliberately absent: print.wiki's Foolscap
# (8 x 13 in folio paper) is not the 13.5 x 17 in Foolscap sheet.
SHEETS = {"Crown", "Demy", "Royal", "Medium", "Imperial", "Elephant",
          "Double Elephant", "Double Demy", "Large Post", "Post", "Emperor"}

# Evident print.wiki errors, skipped with a reason (reported by the script).
REJECT = {
    ("Japanese", "JIS B11"): "print.wiki gives 263x370 mm; JIS B11 is 22x32 mm",
    ("Japanese", "JIS B12"): "print.wiki gives 182x257 mm (= B5); JIS B12 is 16x22 mm",
}

# print.wiki's numbered US envelopes are larger catalog/booklet sizes, not the
# commercial envelopes of the same number already in the catalogue, so they are
# added as separate entries rather than overriding env-10, env-9, env-monarch...
_US_ENV = ("Differs from the commercial envelope of the same number "
           "(see the env-* entries); kept as print.wiki lists it.")
EXTRA_NOTES = {("US Envelope", n): _US_ENV
               for n in ("9", "10", "6 3/4", "7 3/4 (Monarch)")}
EXTRA_NOTES[("Russian", "Accounting-Light")] = "print.wiki lists several Russian classes at 210x297 mm."


def slug(s):
    s = unicodedata.normalize("NFKD", s).encode("ascii", "ignore").decode()
    s = s.replace("+", " plus").replace("/", " ")
    s = re.sub(r"[^a-z0-9.]+", "-", s.lower())
    return s.strip("-")


def fetch_rows():
    req = urllib.request.Request(URL, headers={"User-Agent": "puta-page-size-merge"})
    page = urllib.request.urlopen(req, timeout=60).read().decode("utf-8")
    rows = []
    for tr in re.findall(r'<tr class="row-\d+">(.*?)</tr>', page, re.S):
        cells = [html.unescape(re.sub(r"<[^>]+>", "", c)).strip()
                 for c in re.findall(r"<t[dh][^>]*>(.*?)</t[dh]>", tr, re.S)]
        if len(cells) >= 5 and cells[0] != "Paper Format":
            rows.append((cells[0], cells[1], cells[2], cells[4]))
    if len(rows) < 400:
        sys.exit(f"only {len(rows)} rows parsed; page layout changed?")
    SNAPSHOT.parent.mkdir(exist_ok=True)
    with SNAPSHOT.open("w", encoding="utf-8") as f:
        f.write("# Parsed from " + URL + " (columns: name, series, mm, in)\n")
        for r in rows:
            f.write("\t".join(r) + "\n")
    return rows


def load_rows():
    rows = []
    for line in SNAPSHOT.read_text(encoding="utf-8").splitlines():
        if line and not line.startswith("#"):
            rows.append(tuple(line.split("\t")))
    return rows


def dims(text):
    a, b = (float(x) for x in text.lower().split("x"))
    return a, b


def size_from_row(series, mm_text):
    """Returns (width_mm, height_mm, width_in, height_in, inch_exact)."""
    w, h = dims(mm_text)
    if series in IMPERIAL:
        snapped = [round(v / 25.4 * 8) / 8 for v in (w, h)]
        if all(abs(s * 25.4 - v) <= 0.51 for s, v in zip(snapped, (w, h))):
            return snapped[0] * 25.4, snapped[1] * 25.4, snapped[0], snapped[1], True
    return w, h, w / 25.4, h / 25.4, False


def entry(id_, name, family, w_mm, h_mm, sheet=None, notes=""):
    num = lambda v: int(v) if float(v).is_integer() else v
    return {
        "id": id_, "name": name, "family": family,
        "widthMm": num(round(w_mm, 3)), "heightMm": num(round(h_mm, 3)),
        "widthPt": round(w_mm / 25.4 * 72, 3), "heightPt": round(h_mm / 25.4 * 72, 3),
        "widthIn": round(w_mm / 25.4, 4), "heightIn": round(h_mm / 25.4, 4),
        "sheet": sheet, "notes": notes, "source": URL,
    }


def fmt(a, b):
    return f"{a:g}x{b:g} mm"


def agrees(e, w, h):
    return (abs(min(e["widthMm"], e["heightMm"]) - min(w, h)) <= 1.0
            and abs(max(e["widthMm"], e["heightMm"]) - max(w, h)) <= 1.0)


def target_id(series, name, by_id):
    if (series, name) in ALIASES:
        return ALIASES[(series, name)]
    plain = name
    if series == "German":
        plain = name.removeprefix("DIN ")
    if series == "Engineering":
        plain = name.replace(" (Engineering)", "")
    if series == "Japanese" and name.startswith("JIS "):
        return slug(name)
    if series in ("US", "Traditional British") and name in SHEETS:
        return "sheet-" + slug(name)
    if series in ("A", "B", "C", "German", "RAW", "Engineering", "Architectural"):
        return slug(plain)
    if series == "US" and slug(name) in by_id and by_id[slug(name)]["family"] == "us":
        return slug(name)
    if series == "International Envelope":
        return "env-" + slug(name)
    if series == "Newspaper" and "np-" + slug(name) in by_id:
        return "np-" + slug(name)
    if series == "Poster" and "poster-" + slug(name) in by_id:
        return "poster-" + slug(name)
    pre = PREFIX[series]
    return slug(f"{pre} {name}") if pre else slug(name)


def display_name(series, name):
    if series in ("Postcard", "Poster"):
        return f"{series} {name} in"
    if series in ("Photographic",):
        return f"Photo {name}"
    if series in ("Business Cards",):
        return f"Business card ({name})"
    if series in ("US Envelope",):
        return f"US envelope {name}"
    if series in ("International Envelope",):
        return f"Envelope {name}"
    if series in ("Billboard",):
        return f"Billboard {name}"
    if series in ("Canadian", "Chinese", "Russian"):
        return f"{series} {name}"
    if series == "Columbian":
        return f"Colombian {name}"
    if series == "French":
        return f"French {name}"
    if series == "Japanese" and not name.startswith("JIS"):
        return f"Japanese {name}"
    if series == "Traditional British" and name not in SHEETS:
        return f"{name} (traditional British)"
    return name


def main():
    rows = fetch_rows() if "--fetch" in sys.argv else load_rows()
    cat = json.loads(CATALOGUE.read_text(encoding="utf-8"))
    by_id = {e["id"]: e for e in cat}
    stats = {"rows": len(rows), "kept": 0, "updated": 0, "added": 0,
             "duplicate": 0, "rejected": 0, "derived": 0}
    seen = set()
    handled = {}

    for name, series, mm_text, _in_text in rows:
        if (series, name) in REJECT:
            stats["rejected"] += 1
            print(f"reject {series}/{name}: {REJECT[(series, name)]}", file=sys.stderr)
            continue
        w, h, _wi, _hi, _exact = size_from_row(series, mm_text)
        key = (re.sub(r"^(DIN |Indian )|( \(Engineering\))$", "", name).lower(),
               round(min(w, h)), round(max(w, h)))
        tid = target_id(series, name, by_id)
        # Rows matching a not-yet-compared catalogue entry are always compared;
        # only additions are deduplicated.
        fresh_match = tid in by_id and tid not in handled
        if not fresh_match and (key in seen or handled.get(tid) == (round(w), round(h))):
            stats["duplicate"] += 1
            print(f"duplicate {series}/{name} {mm_text}", file=sys.stderr)
            continue
        seen.add(key)
        family = FAMILY[series]
        if series == "Books" and name in TRADE_BOOKS:
            family = "trade"

        existing = by_id.get(tid)
        if existing is not None:
            handled[tid] = (round(w), round(h))
            if agrees(existing, w, h):
                stats["kept"] += 1
                continue
            old = fmt(existing["widthMm"], existing["heightMm"])
            new = entry(tid, existing["name"], existing["family"], w, h,
                        sheet=existing.get("sheet"))
            note = f"Previously {old} (recalled); replaced by print.wiki {series} '{name}' ({mm_text} mm)."
            prev_notes = existing.get("notes", "")
            if prev_notes and not prev_notes.endswith("."):
                prev_notes += "."
            new["notes"] = f"{prev_notes} {note}".strip()
            existing.update(new)
            stats["updated"] += 1
            continue

        notes = f"print.wiki series: {series}."
        if (series, name) in EXTRA_NOTES:
            notes += " " + EXTRA_NOTES[(series, name)]
        e = entry(tid, display_name(series, name), family, w, h, notes=notes)
        cat.append(e)
        by_id[tid] = e
        handled[tid] = (round(w), round(h))
        stats["added"] += 1

    # Untrimmed folds of each Indian sheet (print.wiki lists only the sheets).
    for name, series, mm_text, _ in rows:
        if series != "Indian" or name in ("Indian Foolscap", "Indian Letter",
                                          "Indian Legal", "Indian Ledger"):
            continue
        w, h, wi, hi, exact = size_from_row(series, mm_text)
        base = slug(name)
        sheet_desc = f"{name} {wi:g}x{hi:g} in" if exact else f"{name} {fmt(w, h)}"
        by_id[base]["sheet"] = sheet_desc
        a, b = sorted((w, h))
        for n, label in ((2, "Folio"), (4, "Quarto"), (8, "Octavo"), (16, "Sextodecimo")):
            a, b = sorted((b / 2, a))
            fid = f"{base}-1-{n}"
            e = entry(fid, f"1/{n} {name.removeprefix('Indian ')} (Indian {label}, untrimmed)",
                      "book-uk-india", a, b, sheet=sheet_desc,
                      notes=f"Derived by folding the print.wiki {name} sheet; untrimmed, "
                            "final trim depends on the press.")
            if fid in by_id:
                by_id[fid].update(e)
            else:
                cat.append(e)
                by_id[fid] = e
            stats["derived"] += 1

    # Recalled Indian Demy rows assumed an 18x23 in sheet, which print.wiki calls Medium.
    remark = ("print.wiki defines Indian Demy as 17.5x22.5 in (445x572 mm); 18x23 in "
              "is Indian Medium. Size kept as the recalled trimmed trade convention.")
    for i in ("india-demy-1-8-mm", "india-demy-1-4", "india-demy-1-16"):
        e = by_id.get(i)
        if e and remark not in e.get("notes", ""):
            e["notes"] = (e.get("notes", "") + " " + remark).strip()

    remark = ("Folded from the recalled 22.5x35 in sheet; print.wiki gives Double Demy as "
              "22.5x35.5 in (see indian-double-demy-1-* for folds of that sheet).")
    for i in ("double-demy-8", "double-demy-16"):
        e = by_id.get(i)
        if e and remark not in e.get("notes", ""):
            e["notes"] = (e.get("notes", "") + " " + remark).strip()

    CATALOGUE.write_text(json.dumps(cat, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    fams = {}
    for e in cat:
        fams[e["family"]] = fams.get(e["family"], 0) + 1
    print(json.dumps({"stats": stats, "total": len(cat), "families": fams}, indent=1))


if __name__ == "__main__":
    main()
