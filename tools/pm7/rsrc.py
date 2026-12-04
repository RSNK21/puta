"""Extract menus, dialogs, strings and accelerators from a Win32 resource DLL
(PageMaker's PM70.rsl) into JSON. Reference data only; kept outside the repo."""
import json
import struct
import sys

import pefile


def wstr(b, o):
    """Null-terminated UTF-16LE string at o; returns (str, new offset)."""
    e = o
    while b[e:e + 2] != b"\0\0":
        e += 2
    return b[o:e].decode("utf-16le", "replace"), e + 2


def sz_or_ord(b, o):
    w = struct.unpack_from("<H", b, o)[0]
    if w == 0:
        return None, o + 2
    if w == 0xFFFF:
        return struct.unpack_from("<H", b, o + 2)[0], o + 4
    return wstr(b, o)


def align4(o):
    return (o + 3) & ~3


# ---- menus ------------------------------------------------------------------------------

def parse_menu(b):
    ver, hdr = struct.unpack_from("<HH", b, 0)
    if ver == 1:
        return parse_menuex(b, 4 + hdr)
    o = 4

    def items(o):
        out = []
        while o < len(b):
            flags = struct.unpack_from("<H", b, o)[0]
            o += 2
            if flags & 0x10:  # MF_POPUP
                text, o = wstr(b, o)
                sub, o = items(o)
                out.append({"text": text, "flags": flags, "items": sub})
            else:
                mid = struct.unpack_from("<H", b, o)[0]
                o += 2
                text, o = wstr(b, o)
                it = {"text": text, "id": mid, "flags": flags}
                if not text and mid == 0:
                    it = {"separator": True}
                if flags & 0x1:
                    it["grayed"] = True
                if flags & 0x8:
                    it["checked"] = True
                out.append(it)
            if flags & 0x80:  # MF_END
                break
        return out, o

    return items(o)[0]


def parse_menuex(b, o):
    def items(o):
        out = []
        while o < len(b):
            typ, state, mid, res = struct.unpack_from("<IIIH", b, o)
            o += 14
            text, o = wstr(b, o)
            o = align4(o)
            it = {"text": text, "id": mid, "type": typ, "state": state}
            if typ & 0x800:
                it = {"separator": True}
            if res & 0x1:
                o += 4  # help id
                sub, o = items(o)
                it["items"] = sub
            out.append(it)
            if res & 0x80:
                break
        return out, o

    return items(o)[0]


# ---- dialogs ----------------------------------------------------------------------------

CLASSES = {0x80: "Button", 0x81: "Edit", 0x82: "Static", 0x83: "ListBox", 0x84: "ScrollBar", 0x85: "ComboBox"}


def parse_dialog(b):
    sig = struct.unpack_from("<HH", b, 0)
    ex = sig == (1, 0xFFFF)
    if ex:
        _, _, help_id, exstyle, style, n, x, y, cx, cy = struct.unpack_from("<HHIIIHhhhh", b, 0)
        o = 26
    else:
        style, exstyle, n, x, y, cx, cy = struct.unpack_from("<IIHhhhh", b, 0)
        o = 18
    menu, o = sz_or_ord(b, o)
    cls, o = sz_or_ord(b, o)
    title, o = wstr(b, o)
    font = None
    if style & 0x40 or style & 0x48:  # DS_SETFONT
        if ex:
            pt, weight, italic, charset = struct.unpack_from("<HHBB", b, o)
            o += 6
        else:
            pt = struct.unpack_from("<H", b, o)[0]
            o += 2
        face, o = wstr(b, o)
        font = [face, pt]
    ctrls = []
    for _ in range(n):
        o = align4(o)
        if ex:
            hid, cexs, cst, x1, y1, w1, h1, cid = struct.unpack_from("<IIIhhhhI", b, o)
            o += 24
        else:
            cst, cexs, x1, y1, w1, h1, cid = struct.unpack_from("<IIhhhhH", b, o)
            o += 18
        c, o = sz_or_ord(b, o)
        if isinstance(c, int):
            c = CLASSES.get(c, hex(c))
        t, o = sz_or_ord(b, o)
        extra = struct.unpack_from("<H", b, o)[0]
        o += 2 + extra
        kind = c
        if c == "Button":
            bs = cst & 0xF
            kind = {0: "PushButton", 1: "DefPushButton", 2: "CheckBox", 3: "AutoCheckBox", 4: "RadioButton",
                    5: "3State", 6: "Auto3State", 7: "GroupBox", 9: "AutoRadioButton", 11: "OwnerDraw"}.get(bs, "Button")
        ctrls.append({"kind": kind, "text": t if isinstance(t, str) else (f"#{t}" if t is not None else ""),
                      "id": cid, "x": x1, "y": y1, "w": w1, "h": h1, "style": cst,
                      "disabled": bool(cst & 0x08000000), "hidden": not bool(cst & 0x10000000)})
    return {"title": title, "x": x, "y": y, "w": cx, "h": cy, "style": style, "font": font, "controls": ctrls}


# ---- strings, accelerators --------------------------------------------------------------

def parse_strings(block_id, b):
    out = {}
    o = 0
    for i in range(16):
        n = struct.unpack_from("<H", b, o)[0]
        o += 2
        if n:
            out[(block_id - 1) * 16 + i] = b[o:o + n * 2].decode("utf-16le", "replace")
        o += n * 2
    return out


VK = {0x08: "Backspace", 0x09: "Tab", 0x0D: "Enter", 0x1B: "Esc", 0x20: "Space", 0x21: "PageUp", 0x22: "PageDown",
      0x23: "End", 0x24: "Home", 0x25: "Left", 0x26: "Up", 0x27: "Right", 0x28: "Down", 0x2D: "Insert",
      0x2E: "Delete", 0x6B: "Num+", 0x6D: "Num-", 0x6A: "Num*", 0x6F: "Num/", 0xBB: "=", 0xBD: "-", 0xBC: ",",
      0xBE: ".", 0xBF: "/", 0xBA: ";", 0xDB: "[", 0xDD: "]", 0xDC: "\\", 0xDE: "'", 0xC0: "`"}


def parse_accel(b):
    out = []
    for o in range(0, len(b), 8):
        flags, key, cmd, _ = struct.unpack_from("<HHHH", b, o)
        if flags & 1:  # FVIRTKEY
            if 0x70 <= key <= 0x87:
                k = f"F{key - 0x6F}"
            elif 0x30 <= key <= 0x5A:
                k = chr(key)
            elif 0x60 <= key <= 0x69:
                k = f"Num{key - 0x60}"
            else:
                k = VK.get(key, hex(key))
        else:
            k = chr(key)
        mods = [m for bit, m in ((8, "Ctrl"), (4, "Shift"), (16, "Alt")) if flags & bit]
        out.append({"keys": "+".join(mods + [k]), "cmd": cmd})
        if flags & 0x80:
            break
    return out


def main(path, out):
    pe = pefile.PE(path)
    res = {"menus": {}, "dialogs": {}, "strings": {}, "accelerators": {}, "cursors": []}
    for t in pe.DIRECTORY_ENTRY_RESOURCE.entries:
        for e in t.directory.entries:
            rid = str(e.name) if e.name else e.id
            for lang in e.directory.entries:
                d = lang.data.struct
                b = pe.get_data(d.OffsetToData, d.Size)
                try:
                    if t.id == 4:
                        res["menus"][rid] = parse_menu(b)
                    elif t.id == 5:
                        res["dialogs"][rid] = parse_dialog(b)
                    elif t.id == 6:
                        res["strings"].update(parse_strings(rid, b))
                    elif t.id == 9:
                        res["accelerators"][rid] = parse_accel(b)
                    elif t.id == 12:
                        res["cursors"].append(rid)
                except Exception as ex:  # keep going; note the failure
                    res.setdefault("errors", []).append(f"{t.id}/{rid}: {ex}")
    json.dump(res, open(out, "w"), ensure_ascii=False, indent=1, default=str)
    print({k: len(v) for k, v in res.items()})


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
