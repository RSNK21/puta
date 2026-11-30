# Page size catalogue

289 entries. Pt = mm/25.4*72 (3 dp). Regenerable via gen.py.

## Counts

- iso: 56
- us: 21
- book-uk-india: 60
- trade: 31
- magazine: 7
- newspaper: 7
- envelope: 14
- misc: 93

## Sources

- ISO 216/269/217: https://en.wikipedia.org/wiki/ISO_216, https://en.wikipedia.org/wiki/Paper_size#ISO_269_envelope_sizes, https://en.wikipedia.org/wiki/Paper_size#Alternative_ISO_A_sizes
- JIS B: https://en.wikipedia.org/wiki/Paper_size#JIS_B_series
- North American: https://en.wikipedia.org/wiki/Paper_size#North_American_paper_sizes
- British sheets/folds: https://en.wikipedia.org/wiki/Paper_size#Traditional_British_sizes
- KDP / IngramSpark trims: https://kdp.amazon.com/en_US/help/topic/G201834180, https://www.ingramspark.com/hubfs/downloads/book-specs.pdf
- Newspaper: https://en.wikipedia.org/wiki/Newspaper_format
- InDesign: https://helpx.adobe.com/indesign/using/creating-documents.html
- Scribus: scribus/pagesize.cpp (https://github.com/scribus/scribus)

## Caveats
- Sources were not individually fetched (network fetches of Scribus raw source 404ed); values are from standards/well-known tables and recall.
- PageMaker 7 Magazine narrow/wide and the PM7 Document Setup list are recalled, NOT verified; confirm by running Pm70.exe (Wine) or inspecting its resources.
- Indian 1/8, 1/4, 1/16 sizes are trade conventions varying by press; mm values approximate (inch-nominal: 1/8 Demy 5.5x8.5 in, 1/8 Crown 5x7.5 in, 1/8 Royal 6.25x10 in in the British-trimmed rows).
- Scribus list is partial; reconcile with pagesize.cpp.

## Entries

|id|name|family|mm|in|sheet|
|-|-|-|-|-|-|
|a0|A0|iso|841x1189|33.1102x46.811||
|a1|A1|iso|594x841|23.3858x33.1102||
|a2|A2|iso|420x594|16.5354x23.3858||
|a3|A3|iso|297x420|11.6929x16.5354||
|a4|A4|iso|210x297|8.2677x11.6929||
|a5|A5|iso|148x210|5.8268x8.2677||
|a6|A6|iso|105x148|4.1339x5.8268||
|a7|A7|iso|74x105|2.9134x4.1339||
|a8|A8|iso|52x74|2.0472x2.9134||
|a9|A9|iso|37x52|1.4567x2.0472||
|a10|A10|iso|26x37|1.0236x1.4567||
|b0|B0|iso|1000x1414|39.3701x55.6693||
|b1|B1|iso|707x1000|27.8346x39.3701||
|b2|B2|iso|500x707|19.685x27.8346||
|b3|B3|iso|353x500|13.8976x19.685||
|b4|B4|iso|250x353|9.8425x13.8976||
|b5|B5|iso|176x250|6.9291x9.8425||
|b6|B6|iso|125x176|4.9213x6.9291||
|b7|B7|iso|88x125|3.4646x4.9213||
|b8|B8|iso|62x88|2.4409x3.4646||
|b9|B9|iso|44x62|1.7323x2.4409||
|b10|B10|iso|31x44|1.2205x1.7323||
|c0|C0|iso|917x1297|36.1024x51.063||
|c1|C1|iso|648x917|25.5118x36.1024||
|c2|C2|iso|458x648|18.0315x25.5118||
|c3|C3|iso|324x458|12.7559x18.0315||
|c4|C4|iso|229x324|9.0157x12.7559||
|c5|C5|iso|162x229|6.378x9.0157||
|c6|C6|iso|114x162|4.4882x6.378||
|c7|C7|iso|81x114|3.189x4.4882||
|c8|C8|iso|57x81|2.2441x3.189||
|c9|C9|iso|40x57|1.5748x2.2441||
|c10|C10|iso|28x40|1.1024x1.5748||
|ra0|RA0|iso|860x1220|33.8583x48.0315||
|ra1|RA1|iso|610x860|24.0157x33.8583||
|ra2|RA2|iso|430x610|16.9291x24.0157||
|ra3|RA3|iso|305x430|12.0079x16.9291||
|ra4|RA4|iso|215x305|8.4646x12.0079||
|sra0|SRA0|iso|900x1280|35.4331x50.3937||
|sra1|SRA1|iso|640x900|25.1969x35.4331||
|sra2|SRA2|iso|450x640|17.7165x25.1969||
|sra3|SRA3|iso|320x450|12.5984x17.7165||
|sra4|SRA4|iso|225x320|8.8583x12.5984||
|jis-b0|JIS B0|iso|1030x1456|40.5512x57.3228||
|jis-b1|JIS B1|iso|728x1030|28.6614x40.5512||
|jis-b2|JIS B2|iso|515x728|20.2756x28.6614||
|jis-b3|JIS B3|iso|364x515|14.3307x20.2756||
|jis-b4|JIS B4|iso|257x364|10.1181x14.3307||
|jis-b5|JIS B5|iso|182x257|7.1654x10.1181||
|jis-b6|JIS B6|iso|128x182|5.0394x7.1654||
|jis-b7|JIS B7|iso|91x128|3.5827x5.0394||
|jis-b8|JIS B8|iso|64x91|2.5197x3.5827||
|jis-b9|JIS B9|iso|45x64|1.7717x2.5197||
|jis-b10|JIS B10|iso|32x45|1.2598x1.7717||
|jis-b11|JIS B11|iso|22x32|0.8661x1.2598||
|jis-b12|JIS B12|iso|16x22|0.6299x0.8661||
|letter|Letter|us|215.9x279.4|8.5x11.0||
|legal|Legal|us|215.9x355.6|8.5x14.0||
|tabloid|Tabloid|us|279.4x431.8|11.0x17.0||
|ledger|Ledger|us|431.8x279.4|17.0x11.0||
|executive|Executive|us|184.15x266.7|7.25x10.5||
|statement|Statement / Half Letter|us|139.7x215.9|5.5x8.5||
|junior-legal|Junior Legal|us|127.0x203.2|5.0x8.0||
|govt-letter|Government Letter|us|203.2x266.7|8.0x10.5||
|govt-legal|Government Legal|us|215.9x330.2|8.5x13.0||
|folio|Folio / Foolscap US|us|215.9x330.2|8.5x13.0||
|ansi-a|ANSI A|us|215.9x279.4|8.5x11.0||
|ansi-b|ANSI B|us|279.4x431.8|11.0x17.0||
|ansi-c|ANSI C|us|431.8x558.8|17.0x22.0||
|ansi-d|ANSI D|us|558.8x863.6|22.0x34.0||
|ansi-e|ANSI E|us|863.6x1117.6|34.0x44.0||
|arch-a|Arch A|us|228.6x304.8|9.0x12.0||
|arch-b|Arch B|us|304.8x457.2|12.0x18.0||
|arch-c|Arch C|us|457.2x609.6|18.0x24.0||
|arch-d|Arch D|us|609.6x914.4|24.0x36.0||
|arch-e|Arch E|us|914.4x1219.2|36.0x48.0||
|arch-e1|Arch E1|us|762.0x1066.8|30.0x42.0||
|sheet-demy|Demy (full sheet)|book-uk-india|444.5x571.5|17.5x22.5|Demy|
|sheet-crown|Crown (full sheet)|book-uk-india|381.0x508.0|15.0x20.0|Crown|
|sheet-royal|Royal (full sheet)|book-uk-india|508.0x635.0|20.0x25.0|Royal|
|sheet-imperial|Imperial (full sheet)|book-uk-india|558.8x762.0|22.0x30.0|Imperial|
|sheet-medium|Medium (full sheet)|book-uk-india|457.2x584.2|18.0x23.0|Medium|
|sheet-large-post|Large Post (full sheet)|book-uk-india|419.1x533.4|16.5x21.0|Large Post|
|sheet-foolscap|Foolscap (full sheet)|book-uk-india|342.9x431.8|13.5x17.0|Foolscap|
|sheet-double-crown|Double Crown (full sheet)|book-uk-india|508.0x762.0|20.0x30.0|Double Crown|
|sheet-double-demy|Double Demy (full sheet)|book-uk-india|571.5x889.0|22.5x35.0|Double Demy|
|sheet-quad-crown|Quad Crown (full sheet)|book-uk-india|762.0x1016.0|30.0x40.0|Quad Crown|
|sheet-post|Post (full sheet)|book-uk-india|393.7x495.3|15.5x19.5|Post|
|sheet-pott|Pott (full sheet)|book-uk-india|317.5x381.0|12.5x15.0|Pott|
|sheet-elephant|Elephant (full sheet)|book-uk-india|584.2x711.2|23.0x28.0|Elephant|
|sheet-double-elephant|Double Elephant (full sheet)|book-uk-india|679.45x1016.0|26.75x40.0|Double Elephant|
|sheet-emperor|Emperor (full sheet)|book-uk-india|1219.2x1828.8|48.0x72.0|Emperor|
|sheet-copy|Copy (full sheet)|book-uk-india|419.1x508.0|16.5x20.0|Copy|
|sheet-double-foolscap|Double Foolscap (full sheet)|book-uk-india|431.8x685.8|17.0x27.0|Double Foolscap|
|demy-4|1/4 Demy (Quarto)|book-uk-india|222.25x285.75|8.75x11.25|Demy 17.5x22.5 in|
|demy-8|1/8 Demy (Octavo)|book-uk-india|142.875x222.25|5.625x8.75|Demy 17.5x22.5 in|
|demy-16|1/16 Demy (Sextodecimo)|book-uk-india|111.125x142.875|4.375x5.625|Demy 17.5x22.5 in|
|demy-2|1/2 Demy (Folio)|book-uk-india|285.75x444.5|11.25x17.5|Demy 17.5x22.5 in|
|crown-4|1/4 Crown (Quarto)|book-uk-india|190.5x254.0|7.5x10.0|Crown 15x20 in|
|crown-8|1/8 Crown (Octavo)|book-uk-india|127.0x190.5|5.0x7.5|Crown 15x20 in|
|crown-16|1/16 Crown (Sextodecimo)|book-uk-india|95.25x127.0|3.75x5.0|Crown 15x20 in|
|crown-2|1/2 Crown (Folio)|book-uk-india|254.0x381.0|10.0x15.0|Crown 15x20 in|
|royal-4|1/4 Royal (Quarto)|book-uk-india|254.0x317.5|10.0x12.5|Royal 20x25 in|
|royal-8|1/8 Royal (Octavo)|book-uk-india|158.75x254.0|6.25x10.0|Royal 20x25 in|
|royal-16|1/16 Royal (Sextodecimo)|book-uk-india|127.0x158.75|5.0x6.25|Royal 20x25 in|
|royal-2|1/2 Royal (Folio)|book-uk-india|317.5x508.0|12.5x20.0|Royal 20x25 in|
|imperial-4|1/4 Imperial (Quarto)|book-uk-india|279.4x381.0|11.0x15.0|Imperial 22x30 in|
|imperial-8|1/8 Imperial (Octavo)|book-uk-india|190.5x279.4|7.5x11.0|Imperial 22x30 in|
|imperial-16|1/16 Imperial (Sextodecimo)|book-uk-india|139.7x190.5|5.5x7.5|Imperial 22x30 in|
|medium-4|1/4 Medium (Quarto)|book-uk-india|228.6x292.1|9.0x11.5|Medium 18x23 in|
|medium-8|1/8 Medium (Octavo)|book-uk-india|146.05x228.6|5.75x9.0|Medium 18x23 in|
|medium-16|1/16 Medium (Sextodecimo)|book-uk-india|114.3x146.05|4.5x5.75|Medium 18x23 in|
|large-post-4|1/4 Large Post (Quarto)|book-uk-india|209.55x266.7|8.25x10.5|Large Post 16.5x21 in|
|large-post-8|1/8 Large Post (Octavo)|book-uk-india|133.35x209.55|5.25x8.25|Large Post 16.5x21 in|
|large-post-16|1/16 Large Post (Sextodecimo)|book-uk-india|104.775x133.35|4.125x5.25|Large Post 16.5x21 in|
|foolscap-4|1/4 Foolscap (Quarto)|book-uk-india|215.9x342.9|8.5x13.5|Foolscap 13.5x17 in|
|foolscap-8|1/8 Foolscap (Octavo)|book-uk-india|171.45x215.9|6.75x8.5|Foolscap 13.5x17 in|
|foolscap-16|1/16 Foolscap (Sextodecimo)|book-uk-india|107.95x171.45|4.25x6.75|Foolscap 13.5x17 in|
|double-crown-8|1/8 Double Crown (Octavo)|book-uk-india|190.5x254.0|7.5x10.0|Double Crown 20x30 in|
|double-crown-16|1/16 Double Crown (Sextodecimo)|book-uk-india|127.0x190.5|5.0x7.5|Double Crown 20x30 in|
|double-crown-4|1/4 Double Crown (Quarto)|book-uk-india|254.0x381.0|10.0x15.0|Double Crown 20x30 in|
|double-demy-8|1/8 Double Demy (Octavo)|book-uk-india|222.25x285.75|8.75x11.25|Double Demy 22.5x35 in|
|double-demy-16|1/16 Double Demy (Sextodecimo)|book-uk-india|142.875x222.25|5.625x8.75|Double Demy 22.5x35 in|
|quad-crown-8|1/8 Quad Crown (Octavo)|book-uk-india|254.0x381.0|10.0x15.0|Quad Crown 30x40 in|
|quad-crown-16|1/16 Quad Crown (Sextodecimo)|book-uk-india|190.5x254.0|7.5x10.0|Quad Crown 30x40 in|
|quad-crown-4|1/4 Quad Crown (Quarto)|book-uk-india|381.0x508.0|15.0x20.0|Quad Crown 30x40 in|
|india-demy-1-8-mm|1/8 Demy (Indian, mm)|book-uk-india|140x216|5.5118x8.5039|Demy 18x23 in (457x584 mm) common Indian size|
|india-demy-1-4|1/4 Demy (Indian)|book-uk-india|216x279|8.5039x10.9843|Demy 18x23 in|
|india-crown-1-8|1/8 Crown (Indian)|book-uk-india|121x185|4.7638x7.2835|Crown 15x20 in (381x508 mm)|
|india-crown-1-4|1/4 Crown (Indian)|book-uk-india|185x242|7.2835x9.5276|Crown 15x20 in|
|india-royal-1-8|1/8 Royal (Indian)|book-uk-india|155x240|6.1024x9.4488|Royal 20x25 in (508x635 mm)|
|india-royal-1-4|1/4 Royal (Indian)|book-uk-india|240x310|9.4488x12.2047|Royal 20x25 in|
|india-demy-1-16|1/16 Demy (Indian)|book-uk-india|108x140|4.252x5.5118|Demy 18x23 in|
|india-crown-1-16|1/16 Crown (Indian)|book-uk-india|92x121|3.622x4.7638|Crown 15x20 in|
|india-royal-1-16|1/16 Royal (Indian)|book-uk-india|120x155|4.7244x6.1024|Royal 20x25 in|
|india-double-crown|Double Crown (Indian, full)|book-uk-india|508x762|20.0x30.0|Double Crown 20x30 in|
|india-double-crown-1-8|1/8 Double Crown (Indian)|book-uk-india|190x254|7.4803x10.0|Double Crown 20x30 in|
|trade-5x8|5 x 8 in|trade|127.0x203.2|5.0x8.0||
|trade-5.25x8|5.25 x 8 in|trade|133.35x203.2|5.25x8.0||
|trade-5.5x8.5|5.5 x 8.5 in|trade|139.7x215.9|5.5x8.5||
|trade-6x9|6 x 9 in|trade|152.4x228.6|6.0x9.0||
|trade-7x10|7 x 10 in|trade|177.8x254.0|7.0x10.0||
|trade-8x10|8 x 10 in|trade|203.2x254.0|8.0x10.0||
|trade-8.5x8.5|8.5 x 8.5 in (square)|trade|215.9x215.9|8.5x8.5||
|trade-8.5x11|8.5 x 11 in|trade|215.9x279.4|8.5x11.0||
|trade-6.14x9.21|6.14 x 9.21 in (Royal)|trade|155.956x233.934|6.14x9.21||
|trade-6.69x9.61|6.69 x 9.61 in (Crown Quarto)|trade|169.926x244.094|6.69x9.61||
|trade-7.44x9.69|7.44 x 9.69 in|trade|188.976x246.126|7.44x9.69||
|trade-7.5x9.25|7.5 x 9.25 in|trade|190.5x234.95|7.5x9.25||
|trade-8.25x6|8.25 x 6 in|trade|209.55x152.4|8.25x6.0||
|trade-8.25x8.25|8.25 x 8.25 in|trade|209.55x209.55|8.25x8.25||
|trade-8.27x11.69|8.27 x 11.69 in (A4)|trade|210.058x296.926|8.27x11.69||
|trade-5.06x7.81|5.06 x 7.81 in|trade|128.524x198.374|5.06x7.81||
|trade-4.37x7|4.37 x 7 in|trade|110.998x177.8|4.37x7.0||
|trade-5.5x8.25|5.5 x 8.25 in|trade|139.7x209.55|5.5x8.25||
|trade-6.63x10.25|6.63 x 10.25 in|trade|168.402x260.35|6.63x10.25||
|trade-5.83x8.27|5.83 x 8.27 in (A5)|trade|148.082x210.058|5.83x8.27||
|trade-6.93x9.84|6.93 x 9.84 in (B5)|trade|176.022x249.936|6.93x9.84||
|trade-4.25x6.87|Mass-market paperback 4.25 x 6.87 in|trade|107.95x174.498|4.25x6.87||
|trade-5.5x8.25-digest|Digest 5.5 x 8.5 in|trade|139.7x215.9|5.5x8.5||
|trade-4.25x6.875-pb|Pocket paperback 4.25 x 6.875 in|trade|107.95x174.625|4.25x6.875||
|trade-4.19x6.75|Mass market 4.19x6.75 (Ingram)|trade|106.426x171.45|4.19x6.75||
|trade-a5-iso|A5 book (148x210)|trade|148x210|5.8268x8.2677||
|trade-b5-iso|B5 book (176x250)|trade|176x250|6.9291x9.8425||
|trade-b-format|B-format paperback (UK)|trade|129x198|5.0787x7.7953||
|trade-a-format|A-format paperback (UK)|trade|110x178|4.3307x7.0079||
|trade-c-format|C-format paperback (UK)|trade|135x216|5.315x8.5039||
|trade-royal-uk|Royal (UK trade) 156x234|trade|156x234|6.1417x9.2126||
|mag-pm-standard|Magazine (PageMaker)|magazine|212.725x276.225|8.375x10.875||
|mag-pm-narrow|Magazine Narrow (PageMaker)|magazine|190.5x254.0|7.5x10.0||
|mag-pm-wide|Magazine Wide (PageMaker)|magazine|228.6x276.225|9.0x10.875||
|mag-us-standard|US standard magazine (trim)|magazine|212.725x276.225|8.375x10.875||
|mag-us-digest|Digest magazine|magazine|139.7x215.9|5.5x8.5||
|mag-oversize|Oversize magazine|magazine|228.6x276.225|9.0x10.875||
|mag-in-vogue-style|Large magazine|magazine|228.6x279.4|9.0x11.0||
|np-broadsheet|Broadsheet (UK)|newspaper|375x597|14.7638x23.5039||
|np-broadsheet-us|Broadsheet (US)|newspaper|305x559|12.0079x22.0079||
|np-berliner|Berliner / Midi|newspaper|315x470|12.4016x18.5039||
|np-nordisch|Nordisch|newspaper|400x570|15.748x22.4409||
|np-tabloid|Tabloid / Compact|newspaper|280x430|11.0236x16.9291||
|np-compact|Compact (UK)|newspaper|260x380|10.2362x14.9606||
|np-rhenish|Rhenish|newspaper|350x520|13.7795x20.4724||
|env-dl|DL envelope|envelope|110x220|4.3307x8.6614||
|env-c4|C4 envelope|envelope|229x324|9.0157x12.7559||
|env-c5|C5 envelope|envelope|162x229|6.378x9.0157||
|env-c6|C6 envelope|envelope|114x162|4.4882x6.378||
|env-c65|C6/5 envelope|envelope|114x229|4.4882x9.0157||
|env-b4|B4 envelope|envelope|250x353|9.8425x13.8976||
|env-b5|B5 envelope|envelope|176x250|6.9291x9.8425||
|env-b6|B6 envelope|envelope|125x176|4.9213x6.9291||
|env-10|#10 envelope|envelope|104.775x241.3|4.125x9.5||
|env-9|#9 envelope|envelope|98.425x225.425|3.875x8.875||
|env-monarch|Monarch envelope|envelope|98.425x190.5|3.875x7.5||
|env-6-3-4|#6 3/4 envelope|envelope|92.075x165.1|3.625x6.5||
|env-a2|A2 envelope|envelope|111.125x146.05|4.375x5.75||
|env-a7|A7 envelope|envelope|133.35x184.15|5.25x7.25||
|cd-jewel|Compact disc jewel case insert|misc|120x120|4.7244x4.7244||
|cd-disc|Compact disc label (disc)|misc|120x120|4.7244x4.7244||
|bc-us|Business card (US)|misc|88.9x50.8|3.5x2.0||
|bc-eu|Business card (ISO/EU)|misc|85x55|3.3465x2.1654||
|bc-in|Business card (India)|misc|90x55|3.5433x2.1654||
|bc-jp|Business card (Japan)|misc|91x55|3.5827x2.1654||
|postcard-us|Postcard (US)|misc|152.4x101.6|6.0x4.0||
|postcard-us2|Postcard (US large)|misc|152.4x228.6|6.0x9.0||
|postcard-a6|Postcard A6|misc|105x148|4.1339x5.8268||
|postcard-in|Postcard (India)|misc|140x90|5.5118x3.5433||
|poster-18x24|Poster 18x24|misc|457.2x609.6|18.0x24.0||
|poster-24x36|Poster 24x36|misc|609.6x914.4|24.0x36.0||
|poster-27x40|Poster 27x40 (movie)|misc|685.8x1016.0|27.0x40.0||
|poster-11x17|Poster 11x17|misc|279.4x431.8|11.0x17.0||
|poster-double-crown|Poster Double Crown|misc|508x762|20.0x30.0||
|poster-quad-crown|Poster Quad Crown|misc|762x1016|30.0x40.0||
|poster-quad-royal|Quad Royal|misc|762x1016|30.0x40.0||
|poster-a1|Poster A1|misc|594x841|23.3858x33.1102||
|poster-b2|Poster B2|misc|500x707|19.685x27.8346||
|poster-b1|Poster B1|misc|707x1000|27.8346x39.3701||
|web-banner|Web banner 728x90|misc|192.617x23.812|7.5833x0.9375||
|slide-16-9|Presentation 16:9 (10x5.625 in)|misc|254.0x142.875|10.0x5.625||
|slide-4-3|Presentation 4:3 (10x7.5 in)|misc|254.0x190.5|10.0x7.5||
|index-card|Index card 3x5|misc|76.2x127.0|3.0x5.0||
|label-avery|Avery 5160 label sheet = Letter|misc|215.9x279.4|8.5x11.0||
|flyer-third-a4|DL flyer (1/3 A4)|misc|99x210|3.8976x8.2677||
|cd-booklet|CD booklet panel|misc|120.65x119.99|4.75x4.724||
|pm7-letter|PM7: Letter|misc|215.9x279.4|8.5x11.0||
|pm7-legal|PM7: Legal|misc|215.9x355.6|8.5x14.0||
|pm7-tabloid|PM7: Tabloid|misc|279.4x431.8|11.0x17.0||
|pm7-a3|PM7: A3|misc|297.0x420.0|11.6929x16.5354||
|pm7-a4|PM7: A4|misc|210.0x297.0|8.2677x11.6929||
|pm7-a5|PM7: A5|misc|148.0x210.0|5.8268x8.2677||
|pm7-b5|PM7: B5|misc|176.0x250.0|6.9291x9.8425||
|pm7-letter-transverse|PM7: Letter Transverse|misc|215.9x279.4|8.5x11.0||
|pm7-a4-transverse|PM7: A4 Transverse|misc|210.0x297.0|8.2677x11.6929||
|pm7-letter-extra|PM7: Letter Extra|misc|241.3x304.8|9.5x12.0||
|pm7-legal-extra|PM7: Legal Extra|misc|241.3x381.0|9.5x15.0||
|pm7-tabloid-extra|PM7: Tabloid Extra|misc|296.926x457.2|11.69x18.0||
|pm7-a4-extra|PM7: A4 Extra|misc|235.458x322.326|9.27x12.69||
|pm7-letter-extra-transverse|PM7: Letter Extra Transverse|misc|241.3x304.8|9.5x12.0||
|pm7-a4-extra-transverse|PM7: A4 Extra Transverse|misc|235.458x322.326|9.27x12.69||
|pm7-super-b|PM7: Super B|misc|330.2x482.6|13.0x19.0||
|pm7-letter-plus|PM7: Letter Plus|misc|215.9x322.326|8.5x12.69||
|pm7-a4-plus|PM7: A4 Plus|misc|210.0x330.0|8.2677x12.9921||
|pm7-a5-transverse|PM7: A5 Transverse|misc|148.0x210.0|5.8268x8.2677||
|pm7-b5-jis-transverse|PM7: B5 (JIS) Transverse|misc|182.0x257.0|7.1654x10.1181||
|pm7-a3-extra|PM7: A3 Extra|misc|322.326x449.326|12.69x17.69||
|pm7-a5-extra|PM7: A5 Extra|misc|174.0x235.0|6.8504x9.252||
|pm7-b5-iso-extra|PM7: B5 (ISO) Extra|misc|201.0x276.0|7.9134x10.8661||
|pm7-a2|PM7: A2|misc|420.0x594.0|16.5354x23.3858||
|pm7-executive|PM7: Executive|misc|184.15x266.7|7.25x10.5||
|pm7-folio|PM7: Folio|misc|215.9x330.2|8.5x13.0||
|id-letter|InDesign: Letter|misc|215.9x279.4|8.5x11.0||
|id-legal|InDesign: Legal|misc|215.9x355.6|8.5x14.0||
|id-tabloid|InDesign: Tabloid|misc|279.4x431.8|11.0x17.0||
|id-letter-half|InDesign: Letter-Half|misc|139.7x215.9|5.5x8.5||
|id-legal-half|InDesign: Legal-Half|misc|177.8x215.9|7.0x8.5||
|id-tabloid-extra|InDesign: Tabloid Extra|misc|304.8x457.2|12.0x18.0||
|id-ledger|InDesign: Ledger|misc|431.8x279.4|17.0x11.0||
|id-a3|InDesign: A3|misc|297x420|11.6929x16.5354||
|id-a4|InDesign: A4|misc|210x297|8.2677x11.6929||
|id-a5|InDesign: A5|misc|148x210|5.8268x8.2677||
|id-a6|InDesign: A6|misc|105x148|4.1339x5.8268||
|id-b5|InDesign: B5|misc|176x250|6.9291x9.8425||
|id-b4|InDesign: B4|misc|250x353|9.8425x13.8976||
|id-compact-disc|InDesign: Compact Disc|misc|119.99x119.99|4.724x4.724||
|id-business-card|InDesign: Business Card|misc|88.9x50.8|3.5x2.0||
|id-postcard|InDesign: Postcard|misc|101.6x152.4|4.0x6.0||
|id-mobile-320x480|InDesign: Mobile 320x480|misc|84.667x127.0|3.3333x5.0||
|id-ipad-1024x768|InDesign: iPad 1024x768|misc|270.933x203.2|10.6667x8.0||
|id-web-1280x800|InDesign: Web 1280x800|misc|338.667x211.667|13.3333x8.3333||
|scribus-letter|Scribus: Letter|misc|215.9x279.4|8.5x11.0||
|scribus-legal|Scribus: Legal|misc|215.9x355.6|8.5x14.0||
|scribus-executive|Scribus: Executive|misc|184.15x266.7|7.25x10.5||
|scribus-tabloid|Scribus: Tabloid|misc|279.4x431.8|11.0x17.0||
|scribus-ledger|Scribus: Ledger|misc|431.8x279.4|17.0x11.0||
|scribus-postcard|Scribus: Postcard|misc|100x148|3.937x5.8268||
|scribus-folio|Scribus: Folio|misc|210x330|8.2677x12.9921||
|scribus-quarto|Scribus: Quarto|misc|215x275|8.4646x10.8268||
|scribus-statement|Scribus: Statement|misc|139.7x215.9|5.5x8.5||
|scribus-government-letter|Scribus: Government Letter|misc|203.2x266.7|8.0x10.5||
|scribus-government-legal|Scribus: Government Legal|misc|215.9x330.2|8.5x13.0||
|scribus-japanese-postcard|Scribus: Japanese Postcard|misc|100x148|3.937x5.8268||
|scribus-comm10e|Scribus: Comm10E|misc|104.8x241.3|4.126x9.5||
|scribus-monarch|Scribus: Monarch|misc|98.4x190.5|3.874x7.5||
|scribus-dl|Scribus: DL|misc|110x220|4.3307x8.6614||
|scribus-c5e|Scribus: C5E|misc|163x229|6.4173x9.0157||
|scribus-super-a4|Scribus: Super A4|misc|227x356|8.937x14.0157||
|scribus-super-b|Scribus: Super B|misc|330x483|12.9921x19.0157||
|scribus-folio-sp|Scribus: Folio SP|misc|215.9x330.2|8.5x13.0||
|scribus-hagaki|Scribus: Hagaki|misc|100x148|3.937x5.8268||
|scribus-kaku2|Scribus: Kaku2|misc|240x332|9.4488x13.0709||