# PageMaker 7.0 (Pm70.exe) analysis notes

Interoperability notes derived from the user-supplied `Pm70.exe` (Adobe PageMaker 7.0, build string
`7.0-Build No-110`). Only facts, names and data tables are recorded here — no decompiled code is or may be
used in Puta.

## Packing and unpacking

- PE32 i386 GUI. Three sections: `PREVIEW` (VA 0x401000, virtual size 0x512000, raw size 0), `WeijunLi`
  (VA 0x913000, packer stub + data, entry point 0x5131b8), `.rsrc` (icons, bitmaps, version info,
  `POPUP_INFO`, `COMPATIBLE_FILTERS`, `COMPONENT_SIGNATURE` only).
- Imports: exactly one function per DLL (24 DLLs); the stub resolves the real import table at run time.
  The stub is obfuscated with junk jumps (`jmp $+2; int 20h` and overlapping `jmp $+1`).
- Overlay: 2,187,864 bytes at file offset 0x79000 beginning `b1 39 1e 00 01 00 00 00 00 10 00 00`.
- Unpacked by emulating the stub with unicorn-engine (fake kernel32 for `GetProcAddress`,
  `VirtualAlloc`, `GetModuleHandleA`, …) until control reached `PREVIEW`, then dumping 0x401000–0x913000
  (5.3 MB of real MSVC C++ code with mangled names). Artefacts stay outside the repository.

## What the executable does and does not contain

- **Not in the exe:** menus, dialog templates, the Document Setup page-size list, tool icons' labels.
  They live in the resource file `pm70.rsl` (string: `Cannot find PageMaker's resource file pm70.rsl.`)
  and in `PM70.sif`, `PM70HelpDir`, `PM70LangDir`. Those files were not supplied, so the PM7 page-size
  list in `data/page-sizes.json` (`pm7-*` ids) remains sourced from documentation.
- **In the exe:** the engine, the control palette (`CtrlPane`, `PopCtrl`, `CusCombo`, `ArrowBtnGroup`),
  custom-paper dialog handlers (`F_CustPaperDlgPreEH/PostEH`), printing (`F_PrintColorPostEH`), the
  scripting-language command table, importer/exporter dispatch to external `.FLT` filters and `.add`
  plug-ins, and the PostScript paper vocabulary.

## Printer-side paper names present

`Letter`, `Legal`, `Tabloid`, `ISOB5`, `Custom`, plus PPD keywords `PageSize`, `CustomPageSize`,
`*CustomPageSize`, `ParamCustomPageSize`, `VariablePaperSize`, `Width`, `Height`, `WidthOffset`,
`Resolution`, `Duplex`, `DuplexTumble`, `OutputBin`, `Reverse`, `ProcessBlack/Cyan/Magenta/Yellow`,
`CustomColor`, `Type42`, `Plus90`, `Accept68K`.

## Import/export filters shipped as `.FLT` (names found)

`FADIIMP FARTIMP FASCIIEXP FDBSIMP FDCAEXP FDCAIMP FDECWPIMP FDRAWIMP FHPGLIMP FIMCDR9 FIMCGM9 FIMDXF9
FIMGEM9 FIMHGL9 FIMNAP9 FIMPCT9 FIMPIC9 FIMWPG9 FLOTUSIMP FMSWDEXP FMULTIIMP FRTFEXP FTEKIMP FTIMEIMP
FVIDSHIMP FVPIMP FWINWDIMP FWNWD2IMP FWP4IMP FWP5EXP FWSTRIMP FXY3EXP FXY3IMP`
(Word/RTF/ASCII/WordPerfect/Lotus/XyWrite text; CDR/CGM/DXF/GEM/HPGL/PCT/PIC/WPG graphics.)
Plug-ins referenced: `AldColor.add`, `ColorPkr.add`.

## Scripting-language command vocabulary (feature checklist)

PageMaker's script/recorder language, found verbatim with its printf-style argument templates. `%7.3fi`
means an inch value. This doubles as the list of operations the application exposes.

```
addition "%s"            addprinterstyle "%s"      addword "%s"           alignment
allcaps                  autoflow on|off           basedon "%s"           baseline
book %s,%d               bringforward              bringtofront           cascade
change                   changeall "%s","%s",%d,%d,%d                      changewindow on|off
clear                    close                     columnbreak
columnguides %d,%7.3fi,bothpages|leftpage|rightpage[,%d]
createindex "%s",%d,%d,%d                          createtoc "%s",%d,%d,%d,"%s"
definemasterpage "%s",%d,%d,%7.3fi,%7.3fi,%7.3fi,%7.3fi,%d,%6.3fi,%d,%6.3fi
delete                   deletemasterpage "%s",1   deleterulerguides      deselect
displaynonprinting on|off  displayspecial on|off   displaystylenames on|off
dragselectextend x4      editlayout                editoriginal           editstory
export "%s%s","%s",%d    fillandline %d,"%s",%d,%d,%d,%5.1f,%d,"%s",%d,%6.2f,%6.2f
fillstyle %d             findwindow on|off         font "%s"              group / ungroup
guidehoriz %7.2fi        guidevert %7.2fi          guides on|off
import "%s%s",%d,%d,%d,%d,%d                       indexformat %s,%s,%s,"%s"x6
insertpages %d,%s,"%s","%s"                        kerntext %6.3f         leading
line x4                  linestyle %d,%d,%4.1f,%d  linkoptions %d,%d,%d,%d,%d
lock on|off              lockguides on|off         masterguides           masteritems on|off
masterpage "%s","%s","%s",%d                       movecolumn %d,%s,%7.3fi,%s
multiplepaste %d,%7.2fi,%7.2fi                     newstorysized x4       nextstyle "%s"
nonprinting on|off       nudge %7.3fi,%7.3fi       open "%s%s",%d         oval x4
page %d[,"%s"]           pagesize %7.3fi,%7.3fi,%d paste / pastelink / pastespecial %d
place %7.2fi,%7.2fi      placesized x4             polygon x4             polygonattribs %d,%5.2f
prefs                    print / printdoc / printink / printcolor / printoptions / printto / printerresol
reflect %s,%s            relink "%s"               removecolor "%s"       removepages %d,%d
removeprinterstyle "%s"  removestyle "%s"          removeword "%s"        renamemasterpage "%s","%s",1
revert                   rotate %s,%7.3f           roundedcorners %d      saveas "%s%s",%d,%d,%d
saveasmasterpage "%s",1  scrollbars on|off         select %7.3fi,%7.3fi   selectall
sendbackward / sendtoback                           setwidth               skew %s,%7.3f
smallcaps                snaptoguides on|off       snaptorulers on|off    spellwindow on|off
style "%s"               stylebegin "%s" / styleend                        subscript / superscript
textenter "%s"           textwrap %s,%s,%6.3fi x4  textwrappoly %d        track
unselect / unselectid    view %d|%s                window "%s"            zerolock on|off
```

Enumerations found alongside: tracks `notrack normaltrack veryloose loose normal tight verytight`;
leading modes `proportional topofcaps baseline`; line styles `solid thinthin thickthin thinthick
thinthickthin thindash`; units `inches inchesdecimal millimeters picas ciceros`; reference points
`lefttop leftbottom righttop rightbottom center`; page sides `leftpage rightpage bothpages`.

## Implications for Puta

- Document Setup / page size data must come from our own catalogue (`data/page-sizes.json`).
- The command vocabulary above maps one-to-one onto operations the editor must expose (menus, control
  palette, plug-in API). A future "Run script" feature can accept this syntax for compatibility.
- Text import/export filters correspond to `puta-office` (Word, RTF, ASCII/tagged text).
