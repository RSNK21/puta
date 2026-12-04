# PageMaker 7 UI reference tools

These scripts read the resource files of a PageMaker 7 installation you own
(`RSRC/USENGLSH/PM70.rsl` and the plug-ins in `RSRC/USENGLSH/Plugins/*.add`)
so Puta's menus and dialogs can follow PageMaker's arrangement. Nothing they
read or write is committed: keep the JSON and images outside the repository.

```sh
pip install pefile pillow
python3 -I rsrc.py PM70.rsl /tmp/pm70.json        # menus, dialogs, accelerators
python3 -I draw.py /tmp/pm70.json /tmp/dlg 30 8   # wireframe PNGs of dialogs
python3 -I gen.py /tmp ../../crates/puta-app/src/pm/layouts.rs
```

`gen.py` writes only the labels and geometry of visible controls for the
dialogs Puta implements; `layouts.rs` can then be edited by hand.
