//! End-to-end importer tests on fixtures built in code.

use puta_office::*;
use std::io::Write;

// ---------------------------------------------------------------- DOCX

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture""#;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfake";

fn zip_bytes(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for (name, data) in parts {
        w.start_file(*name, opts).unwrap();
        w.write_all(data).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn docx_fixture() -> Vec<u8> {
    let content_types = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Default Extension="png" ContentType="image/png"/>
</Types>"#;
    let pkg_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;
    let doc_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>
<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/>
<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/>
<Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com" TargetMode="External"/>
</Relationships>"#;
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<w:styles {W}>
<w:docDefaults>
 <w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Mangal"/><w:sz w:val="22"/></w:rPr></w:rPrDefault>
 <w:pPrDefault><w:pPr><w:spacing w:after="160"/></w:pPr></w:pPrDefault>
</w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:rPr><w:sz w:val="24"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/>
 <w:pPr><w:keepNext/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:color w:val="2F5496"/><w:sz w:val="32"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Subtitle"><w:name w:val="Subtitle"/><w:basedOn w:val="Heading1"/>
 <w:pPr><w:jc w:val="center"/></w:pPr><w:rPr><w:i/></w:rPr></w:style>
<w:style w:type="character" w:styleId="Emphasis"><w:name w:val="Emphasis"/><w:rPr><w:i/></w:rPr></w:style>
<w:style w:type="character" w:styleId="FootnoteReference"><w:name w:val="footnote reference"/><w:rPr><w:vertAlign w:val="superscript"/></w:rPr></w:style>
</w:styles>"#
    );
    let numbering = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<w:numbering {W}>
<w:abstractNum w:abstractNumId="0">
 <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl>
 <w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="lowerLetter"/><w:lvlText w:val="%1.%2)"/><w:pPr><w:ind w:left="1440" w:hanging="360"/></w:pPr></w:lvl>
</w:abstractNum>
<w:abstractNum w:abstractNumId="1">
 <w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/><w:lvlText w:val="&#xF0B7;"/><w:rPr><w:rFonts w:ascii="Symbol" w:hAnsi="Symbol"/></w:rPr></w:lvl>
</w:abstractNum>
<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
<w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>
</w:numbering>"#
    );
    let footnotes = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<w:footnotes {W}>
<w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>
<w:footnote w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote>
<w:footnote w:id="1"><w:p><w:r><w:rPr><w:rStyle w:val="FootnoteReference"/></w:rPr><w:footnoteRef/></w:r><w:r><w:t xml:space="preserve"> A footnote.</w:t></w:r></w:p></w:footnote>
</w:footnotes>"#
    );
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document {W}><w:body>
<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Title</w:t></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">Plain </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>bold</w:t></w:r><w:r><w:t xml:space="preserve"> </w:t></w:r><w:r><w:rPr><w:rStyle w:val="Emphasis"/></w:rPr><w:t>it</w:t></w:r><w:r><w:rPr><w:rStyle w:val="FootnoteReference"/></w:rPr><w:footnoteReference w:id="1"/></w:r><w:r><w:t xml:space="preserve"> end</w:t></w:r><w:r><w:tab/></w:r><w:hyperlink r:id="rId5"><w:r><w:t>link</w:t></w:r></w:hyperlink><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>7</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>First</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Second</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Sub</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>Bullet</w:t></w:r></w:p>
<w:p><w:r><w:rPr><w:rFonts w:ascii="Nudi Akshar" w:hAnsi="Nudi Akshar" w:cs="Tunga"/></w:rPr><w:t>&#xC0;&#xC1;&#xA5;</w:t></w:r><w:r><w:rPr><w:rFonts w:ascii="Nudi Akshar" w:hAnsi="Nudi Akshar" w:cs="Tunga"/></w:rPr><w:sym w:font="Nudi Akshar" w:char="F0E5"/></w:r><w:r><w:rPr><w:rFonts w:cs="Tunga"/><w:lang w:val="en-IN" w:bidi="kn-IN"/><w:szCs w:val="28"/></w:rPr><w:t xml:space="preserve"> ಕನ್ನಡ</w:t></w:r></w:p>
<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid><w:gridCol w:w="2880"/><w:gridCol w:w="2880"/></w:tblGrid>
 <w:tr><w:trPr><w:tblHeader/></w:trPr><w:tc><w:tcPr><w:tcW w:w="2880" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>A1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>B1</w:t></w:r></w:p></w:tc></w:tr>
 <w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>A2</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl>
<w:p><w:r><w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/><wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData><pic:pic><pic:blipFill><a:blip r:embed="rId4"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>
<w:p><w:pPr><w:pStyle w:val="Subtitle"/><w:tabs><w:tab w:val="right" w:leader="dot" w:pos="4320"/></w:tabs><w:ind w:left="360"/></w:pPr><w:r><w:t>Left</w:t></w:r><w:r><w:tab/><w:t>Right</w:t><w:br/><w:t>Next</w:t></w:r><w:r><w:rPr><w:vanish/></w:rPr><w:t>hidden</w:t></w:r></w:p>
<w:sectPr/>
</w:body></w:document>"#
    );
    zip_bytes(&[
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", pkg_rels.as_bytes()),
        ("word/document.xml", document.as_bytes()),
        ("word/_rels/document.xml.rels", doc_rels.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
        ("word/numbering.xml", numbering.as_bytes()),
        ("word/footnotes.xml", footnotes.as_bytes()),
        ("word/media/image1.png", PNG),
    ])
}

#[test]
fn docx_full_document() {
    let data = docx_fixture();
    assert_eq!(probe_bytes(&data).unwrap(), SourceFormat::Docx);
    let t = import_bytes(&data).unwrap();
    assert!(t.warnings.is_empty(), "{:?}", t.warnings);
    let p = &t.paragraphs;

    // Heading: style chain Normal -> heading 1, defaults font.
    assert_eq!(p[0].text, "Title");
    assert_eq!(p[0].style_name.as_deref(), Some("heading 1"));
    assert_eq!(p[0].para.outline_level, Some(0));
    assert_eq!(p[0].para.keep_with_next, Some(true));
    assert_eq!(p[0].para.space_after, Some(8.0));
    let r = &p[0].runs[0];
    assert!(r.bold);
    assert_eq!(r.size, Some(16.0));
    assert_eq!(r.font_name.as_deref(), Some("Calibri"));
    assert_eq!(r.color, Some(Color::rgb(0x2F, 0x54, 0x96)));

    // Inline formatting, char style, footnote ref, tab, hyperlink, field result.
    assert_eq!(p[1].text, "Plain bold it1 end\tlink7");
    assert_eq!(p[1].style_name.as_deref(), Some("Normal"));
    let bold = p[1]
        .runs
        .iter()
        .find(|r| p[1].run_text(r) == "bold")
        .unwrap();
    assert!(bold.bold && !bold.italic);
    assert_eq!(bold.size, Some(12.0));
    let it = p[1].runs.iter().find(|r| p[1].run_text(r) == "it").unwrap();
    assert!(it.italic);
    let fref = p[1].footnote_refs[0];
    assert_eq!(&p[1].text[fref.offset..fref.offset + 1], "1");
    let mark_run = p[1].runs.iter().find(|r| r.start == fref.offset).unwrap();
    assert!(mark_run.superscript);
    let note = &t.footnotes[fref.footnote];
    assert_eq!(note.kind, NoteKind::Footnote);
    assert_eq!(note.mark, "1");
    assert_eq!(note.paragraphs[0].text, "1 A footnote.");

    // Numbering.
    assert_eq!(p[2].text, "1.\tFirst");
    assert_eq!(p[3].text, "2.\tSecond");
    assert_eq!(p[4].text, "2.a)\tSub");
    assert_eq!(p[4].para.left_indent, Some(72.0));
    assert_eq!(p[4].para.first_line_indent, Some(-18.0));
    assert_eq!(p[4].para.list.as_ref().map(|l| l.level), Some(1));
    assert_eq!(p[5].text, "\u{2022}\tBullet");

    // Legacy font run: cp1252/Latin-1 code points and w:sym map back to bytes.
    let lp = &p[6];
    let legacy = &lp.runs[0];
    assert_eq!(legacy.font_name.as_deref(), Some("Nudi Akshar"));
    assert_eq!(legacy.complex_font.as_deref(), Some("Tunga"));
    assert_eq!(lp.run_text(legacy), "\u{C0}\u{C1}\u{A5}\u{F0E5}");
    assert_eq!(
        legacy.raw_bytes.as_deref(),
        Some(&[0xC0, 0xC1, 0xA5, 0xE5][..])
    );
    // Unicode Kannada uses the complex-script font, size and language.
    let kn = lp
        .runs
        .iter()
        .find(|r| lp.run_text(r).contains('ಕ'))
        .unwrap();
    assert_eq!(kn.font_name.as_deref(), Some("Tunga"));
    assert_eq!(kn.size, Some(14.0));
    assert_eq!(kn.language.as_deref(), Some("kn-IN"));
    assert!(kn.raw_bytes.is_none());

    // Table placeholder + structure.
    let ti = p[7].table.expect("table placeholder");
    let table = &t.tables[ti];
    assert_eq!(table.column_widths, vec![144.0, 144.0]);
    assert_eq!(table.rows.len(), 2);
    assert!(table.rows[0].is_header);
    assert_eq!(table.rows[0].cells[1].paragraphs[0].text, "B1");
    assert_eq!(table.rows[0].cells[0].width, Some(144.0));
    assert_eq!(table.rows[1].cells[0].col_span, 2);

    // Image.
    assert_eq!(p[8].text, OBJECT_REPLACEMENT.to_string());
    let img = &t.images[p[8].images[0].image];
    assert_eq!(img.mime, "image/png");
    assert_eq!(img.data, PNG);
    assert_eq!((img.width, img.height), (Some(72.0), Some(36.0)));

    // Tabs, line break, hidden text, inherited italic+bold from Subtitle <- heading 1.
    let last = &p[9];
    assert_eq!(last.text, "Left\tRight\u{2028}Next");
    assert_eq!(last.para.alignment, Some(Alignment::Center));
    assert_eq!(last.para.left_indent, Some(18.0));
    assert_eq!(
        last.para.tabs,
        vec![TabStop {
            position: 216.0,
            kind: TabKind::Right,
            leader: Some('.')
        }]
    );
    assert!(last.runs[0].bold && last.runs[0].italic);

    // Styles exported with names and parents.
    let sub = t.style("Subtitle").unwrap();
    assert_eq!(sub.based_on.as_deref(), Some("heading 1"));
    assert_eq!(sub.chars.italic, Some(true));
    assert!(t.style("Normal").unwrap().is_default);
}

#[test]
fn docx_errors_are_results() {
    let not_word = zip_bytes(&[("hello.txt", b"hi")]);
    assert!(matches!(
        import_bytes(&not_word),
        Err(OfficeError::Unsupported(_))
    ));
    let broken = zip_bytes(&[
        ("[Content_Types].xml", b"<Types/>"),
        ("word/document.xml", b"<w:document><w:body><w:p></w:body>"),
    ]);
    assert!(import_bytes(&broken).is_err());
    let no_body = zip_bytes(&[("[Content_Types].xml", b"<Types/>")]);
    assert!(matches!(
        import_bytes(&no_body),
        Err(OfficeError::Malformed { .. })
    ));
}

// ---------------------------------------------------------------- RTF

const RTF: &str = r"{\rtf1\ansi\ansicpg1252\deff0
{\fonttbl{\f0\froman\fcharset0 Times New Roman;}{\f1\fnil\fcharset0 Nudi Akshar;}{\f2\fswiss\fcharset204 Arial;}}
{\colortbl;\red255\green0\blue0;}
{\stylesheet{\s0\ql\fs24 Normal;}{\s1\sbasedon0\snext0\qc\b\fs32 Heading 1;}{\*\cs10\additive\i Emphasis;}}
{\info{\title Ignored}}
\pard\plain\s1\qc\b\fs32 Title\par
\pard\plain\s0 Plain {\b bold} {\i italic} {\cf1 red} caf\'e9 \u8212? dash{\super\chftn}{\footnote\pard\plain {\super\chftn} Note text.}\par
\pard\plain {\f1 \'c0\'c1abc}\par
{\f2 \'cf\'f0\'e8\'e2\'e5\'f2}\par
\trowd\cellx1440\cellx2880\pard\intbl A1\cell B1\cell\row
\trowd\cellx1440\cellx2880\pard\intbl A2\cell B2\cell\row
\pard After table\par
{\*\shppict{\pict\pngblip\picwgoal1440\pichgoal720 89504e470d0a1a0a}}{\nonshppict{\pict\wmetafile8 0102}}\par
\pard\li720\fi-360\sb120\sa240\sl-280\keepn\tqr\tldot\tx4320 Tabbed\tab x\line y\par
{\field{\*\fldinst PAGE}{\fldrslt 3}}\par
}";

#[test]
fn rtf_full_document() {
    let data = RTF.as_bytes();
    assert_eq!(probe_bytes(data).unwrap(), SourceFormat::Rtf);
    let t = import_bytes(data).unwrap();
    let p = &t.paragraphs;

    assert_eq!(p[0].text, "Title");
    assert_eq!(p[0].style_name.as_deref(), Some("Heading 1"));
    assert_eq!(p[0].para.alignment, Some(Alignment::Center));
    assert!(p[0].runs[0].bold);
    assert_eq!(p[0].runs[0].size, Some(16.0));
    assert_eq!(p[0].runs[0].font_name.as_deref(), Some("Times New Roman"));

    assert_eq!(p[1].text, "Plain bold italic red caf\u{e9} \u{2014} dash1");
    let run = |s: &str| p[1].runs.iter().find(|r| p[1].run_text(r) == s).unwrap();
    assert!(run("bold").bold);
    assert!(run("italic").italic);
    assert_eq!(run("red").color, Some(Color::rgb(255, 0, 0)));
    let fref = p[1].footnote_refs[0];
    assert_eq!(
        t.footnotes[fref.footnote].paragraphs[0].text,
        "1 Note text."
    );

    // Legacy font keeps original \'hh bytes.
    let lr = &p[2].runs[0];
    assert_eq!(lr.font_name.as_deref(), Some("Nudi Akshar"));
    assert_eq!(p[2].text, "\u{C0}\u{C1}abc");
    assert_eq!(lr.raw_bytes.as_deref(), Some(&b"\xC0\xC1abc"[..]));

    // \fcharset204 -> cp1251.
    assert_eq!(p[3].text, "Привет");
    assert!(p[3].runs[0].raw_bytes.is_none());

    let ti = p[4].table.expect("table");
    let table = &t.tables[ti];
    assert_eq!(table.rows.len(), 2);
    assert_eq!(table.rows[1].cells[1].paragraphs[0].text, "B2");
    assert_eq!(table.rows[0].cells[0].width, Some(72.0));
    assert_eq!(table.column_widths, vec![72.0, 72.0]);
    assert_eq!(p[5].text, "After table");

    assert_eq!(t.images.len(), 1, "nonshppict must be skipped");
    assert_eq!(t.images[0].mime, "image/png");
    assert_eq!(t.images[0].data, b"\x89PNG\r\n\x1a\n");
    assert_eq!(t.images[0].width, Some(72.0));
    assert_eq!(p[6].images.len(), 1);

    let tp = &p[7];
    assert_eq!(tp.text, "Tabbed\tx\u{2028}y");
    assert_eq!(tp.para.left_indent, Some(36.0));
    assert_eq!(tp.para.first_line_indent, Some(-18.0));
    assert_eq!(tp.para.space_before, Some(6.0));
    assert_eq!(tp.para.line_spacing, Some(LineSpacing::Exact(14.0)));
    assert_eq!(tp.para.keep_with_next, Some(true));
    assert_eq!(tp.para.tabs[0].kind, TabKind::Right);
    assert_eq!(tp.para.tabs[0].leader, Some('.'));
    assert_eq!(p[8].text, "3");
    assert_eq!(p.len(), 9);

    let h = t.style("Heading 1").unwrap();
    assert_eq!(h.based_on.as_deref(), Some("Normal"));
    assert_eq!(h.chars.bold, Some(true));
    assert_eq!(t.style("Emphasis").unwrap().kind, StyleKind::Character);
    assert_eq!(t.encoding_note.as_deref(), Some("ANSI code page 1252"));
}

#[test]
fn rtf_unicode_skip_and_surrogates() {
    let t = import_bytes(br"{\rtf1\ansi\uc2 a\u2309\'3f\'3fb\uc1\u-10179?\u-8704?c\par}").unwrap();
    assert_eq!(t.paragraphs[0].text, "a\u{0905}b\u{1F600}c");
    assert!(import_bytes(b"{\\rtf1 {{{").is_ok());
    assert!(matches!(
        import_as(b"hello", SourceFormat::Rtf),
        Err(OfficeError::Malformed { .. })
    ));
}

// ---------------------------------------------------------------- Tagged text

fn cp1252(s: &str) -> Vec<u8> {
    let (b, _, errors) = encoding_rs::WINDOWS_1252.encode(s);
    assert!(!errors);
    b.into_owned()
}

#[test]
fn tagged_text() {
    let src = concat!(
        "<PMTags1.0 win><@Body=font \"Times New Roman\"|size 11|leading 13|galignment 3>\r\n",
        "<@Head=<@-parent \"Body\"><size 18><b><galignment 2><@-next \"Body\">>\r\n",
        "<@Head:>Chapter <\\#49>\r\n",
        "Body <B>bold<B> and <I>italic<P> plain <SIZE 14>big<SIZE 11><TAB>t <\\\\> <\\<>tag<\\>> ",
        "<TRACK 2>loose<TRACK 0> <KERN -0.05>k<COLOR \"Red\">red\r\n",
        "<@Body><FONT \"Nudi Akshar\">\u{C0}\u{C1}<FONT \"Times New Roman\"> em<\\-->dash<r>line\r\n",
        "<gleft 1p6><gfirst -6><g+before 6><gtabs (72 1 \".\")(144 0 \"\")>Indented<# comment #> \\<x\\>\r\n",
        "<s9><x>gone<x><+>sup<+><ccolor k>",
    );
    let data = cp1252(src);
    assert_eq!(probe_bytes(&data).unwrap(), SourceFormat::TaggedText);
    let t = import_bytes(&data).unwrap();
    assert!(t.warnings.is_empty(), "{:?}", t.warnings);
    let p = &t.paragraphs;
    assert_eq!(
        p.len(),
        5,
        "{:#?}",
        p.iter().map(|p| &p.text).collect::<Vec<_>>()
    );

    assert_eq!(p[0].text, "Chapter 1");
    assert_eq!(p[0].style_name.as_deref(), Some("Head"));
    assert_eq!(p[0].para.alignment, Some(Alignment::Center));
    let r = &p[0].runs[0];
    assert!(r.bold);
    assert_eq!(r.size, Some(18.0));
    assert_eq!(r.font_name.as_deref(), Some("Times New Roman"));
    assert_eq!(r.leading, Some(13.0));

    let b = &p[1];
    assert_eq!(b.style_name.as_deref(), Some("Body"), "next style applied");
    assert_eq!(b.para.alignment, Some(Alignment::Justify));
    assert_eq!(
        b.text,
        "Body bold and italic plain big\tt \\ <tag> loose kred"
    );
    let run = |s: &str| b.runs.iter().find(|r| b.run_text(r) == s).unwrap();
    assert!(run("bold").bold);
    assert!(run("italic").italic);
    assert!(!run(" plain ").italic);
    assert_eq!(run("big").size, Some(14.0));
    assert_eq!(run("loose").tracking, Some(Tracking::Level(2)));
    let k = b
        .runs
        .iter()
        .find(|r| b.run_text(r).starts_with('k'))
        .unwrap();
    assert_eq!(k.kern, Some(-0.05));
    assert_eq!(
        run("red").color.as_ref().and_then(|c| c.rgb),
        Some([255, 0, 0])
    );

    let l = &p[2];
    assert_eq!(l.text, "\u{C0}\u{C1} em\u{2014}dash\u{2028}line");
    assert_eq!(l.runs[0].font_name.as_deref(), Some("Nudi Akshar"));
    assert_eq!(l.runs[0].raw_bytes.as_deref(), Some(&[0xC0, 0xC1][..]));

    let ind = &p[3];
    assert_eq!(ind.text, "Indented <x>");
    assert_eq!(ind.para.left_indent, Some(18.0));
    assert_eq!(ind.para.first_line_indent, Some(-6.0));
    assert_eq!(ind.para.space_before, Some(6.0));
    assert_eq!(ind.para.tabs.len(), 2);
    assert_eq!(ind.para.tabs[0].kind, TabKind::Right);
    assert_eq!(ind.para.tabs[0].leader, Some('.'));
    assert_eq!(ind.para.tabs[1].leader, None);
    assert_eq!(p[2].para.left_indent, None, "paragraph tags do not leak");

    let last = &p[4];
    assert_eq!(last.text, "gonesup");
    assert!(last.runs[0].strike && last.runs[0].size == Some(9.0));
    assert!(last.runs[1].superscript && !last.runs[1].strike);

    let head = t.style("Head").unwrap();
    assert_eq!(head.based_on.as_deref(), Some("Body"));
    assert_eq!(head.next.as_deref(), Some("Body"));
    assert!(t
        .encoding_note
        .as_deref()
        .unwrap_or("")
        .contains("windows-1252"));
}

#[test]
fn tagged_text_utf8_and_unknown_tags() {
    let t = import_bytes("<PMTags1.0 win>ಕನ್ನಡ <bogus 1>x".as_bytes()).unwrap();
    assert_eq!(t.paragraphs[0].text, "ಕನ್ನಡ x");
    assert_eq!(t.warnings.len(), 1);
    assert_eq!(t.encoding_note.as_deref(), Some("UTF-8"));
}

// ---------------------------------------------------------------- Plain text

#[test]
fn txt_utf16_bom() {
    let mut data = vec![0xFF, 0xFE];
    data.extend(
        "Line one\r\nಕನ್ನಡ line\r\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes),
    );
    assert_eq!(probe_bytes(&data).unwrap(), SourceFormat::PlainText);
    let t = import_bytes(&data).unwrap();
    assert_eq!(t.format, SourceFormat::PlainText);
    let texts: Vec<_> = t.paragraphs.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(texts, vec!["Line one", "ಕನ್ನಡ line"]);
    assert!(t
        .encoding_note
        .as_deref()
        .unwrap_or("")
        .contains("UTF-16LE"));
}

#[test]
fn txt_utf16be_and_cp1252() {
    let data: Vec<u8> = "abc\ndef"
        .encode_utf16()
        .flat_map(u16::to_be_bytes)
        .collect();
    let t = import_bytes(&data).unwrap();
    assert_eq!(t.plain_text(), "abc\ndef");
    let t = import_bytes(b"na\xEFve \x96 ok").unwrap();
    assert_eq!(t.plain_text(), "na\u{ef}ve \u{2013} ok");
    assert!(t
        .encoding_note
        .as_deref()
        .unwrap_or("")
        .contains("fallback"));
}

#[test]
fn import_from_paths() {
    let dir = std::env::temp_dir().join(format!("puta-office-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cases: [(&str, Vec<u8>, SourceFormat); 4] = [
        ("a.docx", docx_fixture(), SourceFormat::Docx),
        ("b.rtf", RTF.as_bytes().to_vec(), SourceFormat::Rtf),
        (
            "c.txt",
            b"<PMTags1.0 win>hi".to_vec(),
            SourceFormat::TaggedText,
        ),
        ("d.txt", b"hello".to_vec(), SourceFormat::PlainText),
    ];
    for (name, data, fmt) in cases {
        let path = dir.join(name);
        std::fs::write(&path, data).unwrap();
        assert_eq!(probe(&path).unwrap(), fmt, "{name}");
        assert_eq!(import(&path).unwrap().format, fmt, "{name}");
    }
    let ole = dir.join("e.doc");
    std::fs::write(&ole, [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0]).unwrap();
    assert!(matches!(probe(&ole), Err(OfficeError::Unsupported(_))));
    assert!(matches!(
        import(dir.join("missing")),
        Err(OfficeError::Io(_))
    ));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn truncated_and_corrupted_inputs_do_not_panic() {
    let tagged = cp1252("<PMTags1.0 win><@A=b|size 9>\r\n<@A:>x<\\#1<gtabs (1p 2 \"");
    let inputs: [Vec<u8>; 3] = [docx_fixture(), RTF.as_bytes().to_vec(), tagged];
    for data in inputs {
        for cut in (0..data.len()).step_by(7) {
            let _ = import_bytes(&data[..cut]);
            let mut flipped = data.clone();
            flipped[cut] ^= 0x5A;
            let _ = import_bytes(&flipped);
        }
    }
}
