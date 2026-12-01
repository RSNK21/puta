//! Transliteration between Devanagari, Kannada, Telugu, IAST, ISO 15919, ITRANS,
//! Baraha and RTS.

use puta_legacy_fonts::{transliterate, Scheme};
use Scheme::*;

fn t(from: Scheme, to: Scheme, s: &str) -> String {
    transliterate(from, to, s)
}

/// `(from, text, to, expected)`.
fn check(cases: &[(Scheme, &str, Scheme, &str)]) {
    for &(f, s, to, want) in cases {
        let got = t(f, to, s);
        assert_eq!(got, want, "{f:?} -> {to:?}: {s:?}");
    }
}

#[test]
fn sanskrit_word_in_every_scheme() {
    check(&[
        (Devanagari, "संस्कृतम्", Iast, "saṃskṛtam"),
        (Devanagari, "संस्कृतम्", Iso15919, "saṁskr̥tam"),
        (Devanagari, "संस्कृतम्", Itrans, "saMskRRitam"),
        (Devanagari, "संस्कृतम्", Baraha, "saMsk~rutam"),
        (Devanagari, "संस्कृतम्", Rts, "saMskRtam"),
        (Devanagari, "संस्कृतम्", Kannada, "ಸಂಸ್ಕೃತಮ್"),
        (Devanagari, "संस्कृतम्", Telugu, "సంస్కృతమ్"),
        (Iast, "saṃskṛtam", Devanagari, "संस्कृतम्"),
        (Iast, "saṁskṛtam", Devanagari, "संस्कृतम्"),
        (Iast, "saṃskr̥tam", Devanagari, "संस्कृतम्"),
        (Iso15919, "saṁskr̥tam", Devanagari, "संस्कृतम्"),
        (Iso15919, "saṃskṛtam", Devanagari, "संस्कृतम्"),
        (Itrans, "saMskRtam", Devanagari, "संस्कृतम्"),
        (Itrans, "saMskRitam", Devanagari, "संस्कृतम्"),
        (Itrans, "saMskRRitam", Devanagari, "संस्कृतम्"),
        (Itrans, "sa.nskR^itam", Devanagari, "संस्कृतम्"),
        (Baraha, "saMsk~rutam", Devanagari, "संस्कृतम्"),
        (Baraha, "saMskRutam", Devanagari, "संस्कृतम्"),
    ]);
}

#[test]
fn kannada_words() {
    check(&[
        (Kannada, "ಕನ್ನಡ", Iast, "kannaḍa"),
        (Kannada, "ಕನ್ನಡ", Iso15919, "kannaḍa"),
        (Kannada, "ಕನ್ನಡ", Itrans, "kannaDa"),
        (Kannada, "ಕನ್ನಡ", Baraha, "kannaDa"),
        (Iast, "kannaḍa", Kannada, "ಕನ್ನಡ"),
        (Itrans, "kannaDa", Kannada, "ಕನ್ನಡ"),
        (Baraha, "kannaDa", Kannada, "ಕನ್ನಡ"),
        (Kannada, "ಪ್ರಜಾವಾಣಿ", Iast, "prajāvāṇi"),
        (Kannada, "ಪ್ರಜಾವಾಣಿ", Baraha, "prajAvANi"),
        (Baraha, "prajAvANi", Kannada, "ಪ್ರಜಾವಾಣಿ"),
        (Iast, "prajāvāṇi", Kannada, "ಪ್ರಜಾವಾಣಿ"),
        (Baraha, "namaskAra kRuShNa", Kannada, "ನಮಸ್ಕಾರ ಕೃಷ್ಣ"),
        (Kannada, "ಕೃಷ್ಣ", Iast, "kṛṣṇa"),
        (Kannada, "ಕಳ್ಳ", Iast, "kaḷḷa"),
        (Kannada, "ಅಱಿ", Iast, "aṟi"),
        (Kannada, "ಬೞಿ", Iast, "baḻi"),
        (Iast, "aṟi baḻi", Kannada, "ಅಱಿ ಬೞಿ"),
        (Baraha, "arxi baLxi", Kannada, "ಅಱಿ ಬೞಿ"),
    ]);
}

#[test]
fn telugu_words() {
    check(&[
        (Telugu, "తెలుగు", Iast, "telugu"),
        (Telugu, "తెలుగు", Iso15919, "telugu"),
        (Telugu, "తెలుగు", Itrans, "telugu"),
        (Telugu, "తెలుగు", Baraha, "telugu"),
        (Telugu, "తెలుగు", Rts, "telugu"),
        (Iast, "telugu", Telugu, "తెలుగు"),
        (Rts, "telugu", Telugu, "తెలుగు"),
        (Telugu, "శ్రీ", Iast, "śrī"),
        (Telugu, "శ్రీ", Rts, "shrI"),
        (Rts, "shrI", Telugu, "శ్రీ"),
        (Iast, "śrī", Telugu, "శ్రీ"),
        (Telugu, "కృష్ణ", Iast, "kṛṣṇa"),
        (Telugu, "కృష్ణ", Iso15919, "kr̥ṣṇa"),
        (Telugu, "కృష్ణ", Rts, "kRSNa"),
        (Rts, "kRShNa", Telugu, "కృష్ణ"),
        (Rts, "kRSNa", Telugu, "కృష్ణ"),
        (Rts, "ksha", Telugu, "క్ష"),
        (Rts, "~rakaaramu", Telugu, "ఱకారము"),
        (Telugu, "ఱ ఴ ళ", Rts, "~ra zha La"),
        (Rts, "~ra zha La", Telugu, "ఱ ఴ ళ"),
        (Rts, "a~M", Telugu, "అఁ"),
        (Telugu, "ఙ ఞ", Rts, "~ma ~na"),
        (Rts, "k&ma", Telugu, "క్మ"),
        (Rts, "aMdhra pradEsh", Telugu, "అంధ్ర ప్రదేశ్"),
    ]);
}

#[test]
fn short_and_long_e_o() {
    check(&[
        // Dravidian scripts: bare e/o in IAST and ITRANS are short, ē/ō and E/O long.
        (Iast, "ene ēne", Kannada, "ಎನೆ ಏನೆ"),
        (Iast, "oḷe ōḷe", Kannada, "ಒಳೆ ಓಳೆ"),
        (Itrans, "ene Ene", Telugu, "ఎనె ఏనె"),
        (Kannada, "ಎನೆ ಏನೆ", Iast, "ene ēne"),
        (Telugu, "ఒక ఓక", Itrans, "oka Oka"),
        (Kannada, "ಎ ಏ ಒ ಓ", Iso15919, "e ē o ō"),
        // Devanagari: bare e/o are long; the short vowels are ĕ/ŏ (ITRANS è/ò).
        (Iast, "deva loka", Devanagari, "देव लोक"),
        (Iast, "dĕva lŏka", Devanagari, "दॆव लॊक"),
        (Itrans, "deva", Devanagari, "देव"),
        (Itrans, "dèva", Devanagari, "दॆव"),
        (Devanagari, "देव लोक", Iast, "deva loka"),
        (Devanagari, "देव लोक", Iso15919, "dēva lōka"),
        (Devanagari, "दॆव", Iast, "dĕva"),
        (Devanagari, "ऎ ऒ", Iso15919, "ĕ ŏ"),
        // Baraha and RTS always use e/o short, E/O long.
        (Baraha, "ele Ele", Kannada, "ಎಲೆ ಏಲೆ"),
        (Baraha, "dEva", Devanagari, "देव"),
        (Baraha, "deva", Devanagari, "दॆव"),
        (Rts, "mOdi mo", Telugu, "మోది మొ"),
    ]);
}

#[test]
fn iso_15919_is_strict_about_long_e_o() {
    check(&[
        (Iso15919, "ēkadanta", Devanagari, "एकदन्त"),
        (Iso15919, "ēkadanta", Kannada, "ಏಕದನ್ತ"),
        (Devanagari, "एक", Iso15919, "ēka"),
        (Kannada, "ಎಲೆ", Iso15919, "ele"),
    ]);
}

#[test]
fn devanagari_extras() {
    check(&[
        (Devanagari, "दुःख", Iast, "duḥkha"),
        (Devanagari, "हँस", Iso15919, "ham̐sa"),
        (Devanagari, "हँस", Iast, "ham̐sa"),
        (Iast, "ham̐sa", Devanagari, "हँस"),
        (Devanagari, "ऽ", Iast, "'"),
        (Devanagari, "ऽहम्", Itrans, ".aham"),
        (Itrans, ".aham", Devanagari, "ऽहम्"),
        (Devanagari, "ज्ञान क्षत्रिय", Iast, "jñāna kṣatriya"),
        (Devanagari, "ज्ञान क्षत्रिय", Itrans, "j~nAna kShatriya"),
        (Itrans, "GYAna xatriya", Devanagari, "ज्ञान क्षत्रिय"),
        (Itrans, "dnyAna kShatriya", Devanagari, "ज्ञान क्षत्रिय"),
    ]);
}

#[test]
fn nukta_letters() {
    check(&[
        (
            Devanagari,
            "क़ ख़ ग़ ज़ ड़ ढ़ फ़ य़",
            Itrans,
            "qa Ka Ga za .Da .Dha fa Ya",
        ),
        (
            Itrans,
            "qa Ka Ga za .Da .Dha fa Ya",
            Devanagari,
            "क़ ख़ ग़ ज़ ड़ ढ़ फ़ य़",
        ),
        // The precomposed letters (U+0958…) read the same as letter + nukta.
        (Devanagari, "\u{0958}\u{095B}\u{095C}", Itrans, "qaza.Da"),
        (Devanagari, "ज़", Baraha, "za"),
        (Devanagari, "क़", Baraha, "kxa"),
        (Baraha, "kxa jxa Pxa", Devanagari, "क़ ज़ फ़"),
        (Devanagari, "ज़", Iast, "j\u{323}a"),
        (Iast, "j\u{323}a", Devanagari, "ज़"),
        (Devanagari, "ज़", Kannada, "ಜ಼"),
    ]);
}

#[test]
fn candra_vowels() {
    check(&[
        (Devanagari, "ऑफिस", Iso15919, "ôphisa"),
        (Devanagari, "ऍ", Iso15919, "ê"),
        (Iso15919, "ôphisa", Devanagari, "ऑफिस"),
        (Devanagari, "कॉलेज", Iast, "kôleja"),
        // Scripts without candra vowels use the short vowel.
        (Devanagari, "ऑ ऍ कॉ", Kannada, "ಒ ಎ ಕೊ"),
    ]);
}

#[test]
fn om_digits_and_danda() {
    check(&[
        (Devanagari, "ॐ", Itrans, "OM"),
        (Itrans, "OM AUM", Devanagari, "ॐ ॐ"),
        (Devanagari, "ॐ", Iast, "oṃ"),
        (Devanagari, "ॐ", Kannada, "ಓಂ"),
        (Devanagari, "ॐ", Telugu, "ఓం"),
        (Devanagari, "१२३ ०", Iast, "123 0"),
        (Iast, "123 0", Kannada, "೧೨೩ ೦"),
        (Iast, "123", Telugu, "౧౨౩"),
        (Kannada, "೧೨೩", Telugu, "౧౨౩"),
        (Devanagari, "१२३", Kannada, "೧೨೩"),
        (Devanagari, "अ। ब॥", Itrans, "a| ba||"),
        (Itrans, "a|| ba|", Devanagari, "अ॥ ब।"),
        (Devanagari, "अ॥ ब।", Iast, "a|| ba|"),
        (Kannada, "ಅ॥", Devanagari, "अ॥"),
    ]);
}

#[test]
fn separators_keep_letters_apart() {
    check(&[
        // k + virama + ha must not read back as kha.
        (Devanagari, "क्ह", Itrans, "k_ha"),
        (Itrans, "k_ha", Devanagari, "क्ह"),
        (Devanagari, "क्ह", Iast, "k:ha"),
        (Iast, "k:ha", Devanagari, "क्ह"),
        // a + i must not read back as ai.
        (Devanagari, "अइ", Itrans, "a_i"),
        (Itrans, "a_i", Devanagari, "अइ"),
        (Devanagari, "कइ", Iast, "ka:i"),
        (Iast, "ka:i", Devanagari, "कइ"),
        (Devanagari, "सह", Itrans, "saha"),
        (Devanagari, "स्ह", Itrans, "s_ha"),
        // A colon that does not separate letters is text.
        (Iast, "ka: ", Devanagari, "क: "),
    ]);
}

#[test]
fn case_and_normalisation() {
    check(&[
        (Iast, "Śrī Kṛṣṇa", Devanagari, "श्री कृष्ण"),
        (Iast, "ŚRĪ", Telugu, "శ్రీ"),
        // Decomposed input.
        (Iast, "s\u{301}ri\u{304}", Devanagari, "श्री"),
        (Iast, "r\u{323}", Devanagari, "ऋ"),
        (Iast, "r\u{323}\u{304}", Devanagari, "ॠ"),
        (Iast, "r\u{304}\u{323}", Devanagari, "ॠ"),
        // ITRANS, Baraha and RTS are case sensitive.
        (Itrans, "ta Ta", Devanagari, "त ट"),
        (Baraha, "ta Ta", Devanagari, "त ट"),
        (Rts, "ta Ta", Devanagari, "त ट"),
    ]);
}

#[test]
fn text_outside_the_scheme_passes_through() {
    check(&[
        (Itrans, "rAma, kRShNa. (1)", Devanagari, "राम, कृष्ण. (१)"),
        (Devanagari, "राम Hello 42", Iast, "rāma Hello 42"),
        (Itrans, "##keep this## ka", Devanagari, "keep this क"),
        (Kannada, "ಕ-ಖ \n ಗ\t", Iast, "ka-kha \n ga\t"),
        (Devanagari, "", Iast, ""),
        (Iast, "", Devanagari, ""),
        (Kannada, "ಕನ್ನಡ", Kannada, "ಕನ್ನಡ"),
        (Iast, "kannaḍa", Iast, "kannaḍa"),
        // Characters a source script has no mapping for are kept.
        (Devanagari, "क\u{0951}", Iast, "ka\u{0951}"),
    ]);
}

#[test]
fn script_to_script_keeps_every_letter() {
    let dev = "अआइईउऊऋॠऌॡऎएऐऒओऔकखगघङचछजझञटठडढणतथदधनपफबभमयरऱलळऴवशषसह";
    let kn = "ಅಆಇಈಉಊಋೠಌೡಎಏಐಒಓಔಕಖಗಘಙಚಛಜಝಞಟಠಡಢಣತಥದಧನಪಫಬಭಮಯರಱಲಳೞವಶಷಸಹ";
    let te = "అఆఇఈఉఊఋౠఌౡఎఏఐఒఓఔకఖగఘఙచఛజఝఞటఠడఢణతథదధనపఫబభమయరఱలళఴవశషసహ";
    check(&[
        (Devanagari, dev, Kannada, kn),
        (Devanagari, dev, Telugu, te),
        (Kannada, kn, Devanagari, dev),
        (Kannada, kn, Telugu, te),
        (Telugu, te, Devanagari, dev),
        (Telugu, te, Kannada, kn),
    ]);
    let signs_dev = "का कि की कु कू कृ कॄ कॢ कॣ कॆ के कै कॊ को कौ क्";
    let signs_kn = "ಕಾ ಕಿ ಕೀ ಕು ಕೂ ಕೃ ಕೄ ಕೢ ಕೣ ಕೆ ಕೇ ಕೈ ಕೊ ಕೋ ಕೌ ಕ್";
    let signs_te = "కా కి కీ కు కూ కృ కౄ కౢ కౣ కె కే కై కొ కో కౌ క్";
    check(&[
        (Devanagari, signs_dev, Kannada, signs_kn),
        (Devanagari, signs_dev, Telugu, signs_te),
        (Kannada, signs_kn, Devanagari, signs_dev),
        (Telugu, signs_te, Kannada, signs_kn),
        (Kannada, "ಂ ಃ ಁ ಽ ೧೨", Telugu, "ం ః ఁ ఽ ౧౨"),
        (Telugu, "ం ః ఁ ఽ ౧౨", Devanagari, "ं ः ँ ऽ १२"),
        (Kannada, "ಕ್ಷ ಜ್ಞ ಶ್ರೀ", Telugu, "క్ష జ్ఞ శ్రీ"),
        (Kannada, "ಕ್ಷ ಜ್ಞ ಶ್ರೀ", Devanagari, "क्ष ज्ञ श्री"),
        // Kannada-only marks survive.
        (Kannada, "\u{0CF1}ಕ", Telugu, "\u{0CF1}క"),
    ]);
}

#[test]
fn known_phrases_between_scripts() {
    check(&[
        (Devanagari, "श्री कृष्ण", Telugu, "శ్రీ కృష్ణ"),
        (Telugu, "తెలుగు", Kannada, "ತೆಲುಗು"),
        (Kannada, "ಕನ್ನಡ", Telugu, "కన్నడ"),
        (Kannada, "ಕನ್ನಡ", Devanagari, "कन्नड"),
        (Devanagari, "संस्कृतम्", Kannada, "ಸಂಸ್ಕೃತಮ್"),
        (Kannada, "ಪ್ರಜಾವಾಣಿ", Telugu, "ప్రజావాణి"),
    ]);
}

/// Words in Devanagari, Kannada and Telugu for the round-trip tests.
const WORDS: &[(Scheme, &str)] = &[
    (Devanagari, "संस्कृतम्"),
    (Devanagari, "श्री कृष्ण"),
    (Devanagari, "ज्ञान क्षत्रिय"),
    (Devanagari, "ऋग्वेद पितॄणाम् कॢप्त"),
    (Devanagari, "दुःख हँस ऽहम्"),
    (Devanagari, "भगवद्गीता धर्मक्षेत्रे कुरुक्षेत्रे"),
    (Devanagari, "ङ ञ ट्ठ ड्ढ ण्ण"),
    (Devanagari, "ऐश्वर्य औषध वाक् विद्या"),
    (Devanagari, "सर्व पार्श्व कार्य निर्माण"),
    (Devanagari, "क्ह ग्घ स्ह अइ अउ"),
    (Devanagari, "देवनागरी १२३ ॥"),
    (Devanagari, "ळ ऱ ऴ दॆव लॊक"),
    (Kannada, "ಕನ್ನಡ ಪ್ರಜಾವಾಣಿ"),
    (Kannada, "ಎಲೆ ಏಳು ಒಂದು ಓದು ಐದು ಔಷಧ"),
    (Kannada, "ಕಳ್ಳ ಅಱಿ ಬೞಿ ಹೊಂಗೆ ಕೆಲಸ"),
    (Kannada, "ಸಂಸ್ಕೃತ ಕೃಷ್ಣ ಶ್ರೀ ಜ್ಞಾನ ಕ್ಷೇತ್ರ"),
    (Kannada, "ದುಃಖ ಅಂಗ ಹಸಿರು ೧೨೩"),
    (Telugu, "తెలుగు శ్రీ కృష్ణ"),
    (Telugu, "ఎలుక ఒకటి ఓనమాలు ఏనుగు"),
    (Telugu, "అఱ వఱ్ఱి గడ్డి ఱ"),
    (Telugu, "క్షేత్రము జ్ఞానము సంస్కృతము"),
    (Telugu, "దుఃఖము అంగ హంస ౧౨౩"),
];

fn round_trip(via: Scheme) {
    for &(script, word) in WORDS {
        let roman = t(script, via, word);
        let back = t(via, script, &roman);
        assert_eq!(back, word, "{script:?} -> {via:?} {roman:?} -> back");
    }
}

#[test]
fn round_trip_iast() {
    round_trip(Iast);
}

#[test]
fn round_trip_iso15919() {
    round_trip(Iso15919);
}

#[test]
fn round_trip_itrans() {
    round_trip(Itrans);
}

#[test]
fn round_trip_baraha() {
    round_trip(Baraha);
}

#[test]
fn round_trip_rts() {
    round_trip(Rts);
}

#[test]
fn round_trip_between_scripts() {
    let scripts = [Devanagari, Kannada, Telugu];
    // The Dravidian short vowels and ಱ ಳ ೞ exist in all three scripts, so every
    // word below survives a trip through the other two.
    for &(script, word) in WORDS {
        let others: Vec<Scheme> = scripts.iter().copied().filter(|&s| s != script).collect();
        let a = t(script, others[0], word);
        let b = t(others[0], others[1], &a);
        let back = t(others[1], script, &b);
        assert_eq!(
            back, word,
            "{script:?} via {:?} and {:?}",
            others[0], others[1]
        );
    }
}

#[test]
fn roman_to_roman() {
    check(&[
        (Iast, "saṃskṛtam", Iso15919, "saṁskr̥tam"),
        (Iso15919, "saṁskr̥tam", Iast, "saṃskṛtam"),
        (Iast, "saṃskṛtam", Itrans, "saMskRRitam"),
        (Itrans, "saMskRRitam", Iast, "saṃskṛtam"),
        (Itrans, "j~nAna", Iast, "jñāna"),
        (Iast, "śrī kṛṣṇa", Itrans, "shrI kRRiShNa"),
        (Iast, "śrī kṛṣṇa", Rts, "shrI kRSNa"),
        (Rts, "shrI kRSNa", Iast, "śrī kṛṣṇa"),
        (Baraha, "namaskAra", Iast, "namaskāra"),
        (Iast, "namaskāra", Baraha, "namaskAra"),
        (Itrans, "kShetra", Rts, "kSEtra"),
        (Iast, "kannaḍa", Baraha, "kannaDa"),
        (Iast, "ṭīkā ḍamaru", Itrans, "TIkA Damaru"),
    ]);
}

#[test]
fn all_schemes_agree_on_a_sentence() {
    let dev = "ज्ञानं परमं ध्येयं ज्ञानं ज्ञेयं परं पदम्।";
    for s in [Iast, Iso15919, Itrans, Baraha, Rts] {
        let r = t(Devanagari, s, dev);
        assert_eq!(t(s, Devanagari, &r), dev, "{s:?}: {r}");
    }
    assert_eq!(
        t(Devanagari, Iast, dev),
        "jñānaṃ paramaṃ dhyeyaṃ jñānaṃ jñeyaṃ paraṃ padam|"
    );
}

#[test]
fn scheme_names() {
    assert_eq!(Scheme::from_name("IAST"), Some(Iast));
    assert_eq!(Scheme::from_name("ISO 15919"), Some(Iso15919));
    assert_eq!(Scheme::from_name("iso"), Some(Iso15919));
    assert_eq!(Scheme::from_name("Devanagari"), Some(Devanagari));
    assert_eq!(Scheme::from_name("klingon"), None);
    for s in Scheme::ALL {
        assert_eq!(Scheme::from_name(s.name()), Some(s));
    }
    assert!(Kannada.is_script() && !Rts.is_script());
}

#[test]
fn never_panics_on_odd_input() {
    let mut text: String = (0x20u32..0x7F).filter_map(char::from_u32).collect();
    text.extend((0x0900u32..0x0E00).filter_map(char::from_u32));
    text.push_str("\u{200D}\u{200C}##x#### ## \u{0301}\u{0323}ṃ̐");
    for f in Scheme::ALL {
        for to in Scheme::ALL {
            let out = t(f, to, &text);
            assert!(!out.is_empty());
        }
    }
}
