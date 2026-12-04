"""Draw a dialog template from pm70.json as a PNG wireframe (reference only)."""
import json
import sys

from PIL import Image, ImageDraw, ImageFont

r = json.load(open(sys.argv[1]))
FX, FY = 1.5, 1.625  # dialog units -> pixels for MS Sans Serif 8
font = ImageFont.load_default()
for key in sys.argv[3:]:
    d = r["dialogs"][key]
    W, H = int(d["w"] * FX) + 8, int(d["h"] * FY) + 30
    im = Image.new("RGB", (W, H), (192, 192, 192))
    g = ImageDraw.Draw(im)
    g.rectangle([0, 0, W, 20], fill=(0, 0, 128))
    g.text((6, 4), f"{d['title'] or '(untitled)'}  #{key}", fill="white", font=font)
    for c in d["controls"]:
        x, y = 4 + c["x"] * FX, 24 + c["y"] * FY
        w, h = c["w"] * FX, c["h"] * FY
        t = (c["text"] or "").replace("&", "")
        k = c["kind"]
        col = (150, 150, 150) if c["hidden"] else (0, 0, 0)
        if k == "GroupBox":
            g.rectangle([x, y + 5, x + w, y + h], outline=(110, 110, 110))
            g.text((x + 6, y), t, fill=col, font=font)
        elif k in ("PushButton", "DefPushButton"):
            g.rectangle([x, y, x + w, y + h], outline=col, width=2 if k == "DefPushButton" else 1)
            g.text((x + 4, y + 3), t, fill=col, font=font)
        elif k in ("AutoCheckBox", "CheckBox", "3State", "Auto3State"):
            g.rectangle([x, y + 2, x + 9, y + 11], outline=col, fill="white")
            g.text((x + 13, y + 1), t, fill=col, font=font)
        elif k in ("RadioButton", "AutoRadioButton"):
            g.ellipse([x, y + 2, x + 9, y + 11], outline=col, fill="white")
            g.text((x + 13, y + 1), t, fill=col, font=font)
        elif k == "Edit":
            g.rectangle([x, y, x + w, y + h], outline=col, fill="white")
        elif k == "ComboBox":
            g.rectangle([x, y, x + w, y + min(h, 14)], outline=col, fill="white")
            g.text((x + w - 10, y + 1), "v", fill=col, font=font)
        elif k == "ListBox":
            g.rectangle([x, y, x + w, y + h], outline=col, fill="white")
        elif k == "Static":
            g.text((x, y + 1), t, fill=col, font=font)
        else:
            g.rectangle([x, y, x + w, y + h], outline=(200, 0, 0))
            g.text((x + 2, y + 1), f"{k} {t}"[:30], fill=(200, 0, 0), font=font)
    im.save(f"{sys.argv[2]}/dlg-{key}.png")
