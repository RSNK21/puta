# PageMaker 7 user interface notes

Facts recorded from a PageMaker 7.0 installation (`PM70.rsl`, plug-ins) with
`tools/pm7`. No Adobe artwork, strings tables or help text are copied.

## Inventory of PM70.rsl

78 menus, 174 dialog templates (Helv 8 pt, dialog units), 2 accelerator
tables, 117 cursors, 158 icon groups, 230 string tables. Plug-ins carry their
own dialogs: PDF Options (`ExpPDF.add`: General, Doc. Info, Hyperlinks,
Articles/Bookmarks, Security), Align Objects, Sort Pages, Drop Cap, Balance
Columns, Build Booklet, Change Case, Keyline, Bullets and Numbering, Global
Link Options, Expert Kerning, HTML export. `PMToolBr.add` is the toolbar
(New, Open, Save, Print, Find, Character Specs, Increase/Decrease Font Size,
Spelling, Fill and Stroke, Paragraph Specs, Indents/Tabs, Bullets and
Numbering, Outdent, Indent, Insert/Remove Pages, Frame Options, Text Wrap,
Update Links, Picture Palette, Place, Photoshop, HTML Export, Export Adobe PDF,
Zoom In/Out, Actual Size, Fit in Window, Help).

## Menu bar

File, Edit, Layout, Type, Element, Utilities, View, Window, Help (Story
replaces Layout in the story editor). Toggle items read "Show …" / "Hide …"
rather than carrying a check mark. Key shortcuts follow the menu text,
e.g. Close Ctrl+W, Fit in Window Ctrl+0, Entire Pasteboard Ctrl+Shift+0,
Show Guides Ctrl+;, Snap to Guides Ctrl+Shift+;, Show Colors Ctrl+J,
Show Styles Ctrl+B, Fill and Stroke Ctrl+U, Align Objects Ctrl+Shift+E,
Text Wrap Ctrl+Alt+E, Bring to Front Ctrl+Shift+], Document Setup
Ctrl+Shift+P, General Preferences Ctrl+K, Go Back/Forward Ctrl+PgUp/PgDn.

## Dialogs in Puta that follow the templates

Document Setup (#30) with Page Numbering (#53); Character Specifications (#8);
Paragraph Specifications (#9) with Spacing Attributes (#27); Hyphenation
(#42); Column Guides (#5); Insert Pages (#6); Remove Pages (#7); Go to Page
(#14); Fill and Stroke (#54); Rounded Corners (#29); Polygon Settings (#80);
Other Point Size / Leading / Character Width / View Size (#64–66, #98);
Place (options panel #1703 under a file row); PDF Options (ExpPDF #154 with
General #156 and Doc. Info #162).

## Place options panel (#1703)

As new item / Replacing entire story / Inserting text; Show filter
preferences, Retain format, Convert quotes, Read tags, Retain cropping data;
CMS source…, Place URL…. For graphics PageMaker relabels the choices as
independent graphic / replacing entire graphic / within frame.

## Templates as test data

The installation ships 315 `.pmt` templates. A sample of 50 across all
categories opens and exports to PDF without errors in `puta convert`;
visible faults: template instruction notes drawn on the page, and some
headline text overflowing its block.
