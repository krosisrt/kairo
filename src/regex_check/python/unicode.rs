//! The Unicode data the Python port needs, as CPython 3.13 uses it: `\w`
//! and `\s`, case mapping, identifiers (group names), repr and `\N{name}`.
//!
//! From `rustpython-unicode` 0.6.0 (classify.rs, identifier.rs, case.rs and
//! data.rs, MIT, Copyright (c) 2025 RustPython Team; the licence text is in
//! `sre/mod.rs`), kept to what the port calls and built on the same crates
//! (ICU4X `icu_properties`/`icu_casemap`, `unicode_names2`). The crate itself
//! needs rustc 1.95; these do not.

use icu_casemap::CaseMapper;
use icu_properties::props::{BidiClass, BinaryProperty, EnumeratedProperty, GeneralCategory, GeneralCategoryGroup, XidContinue, XidStart};

/// `str.isalpha` for one character: any Letter category.
pub(crate) fn is_alpha(c: char) -> bool {
    GeneralCategoryGroup::Letter.contains(GeneralCategory::for_char(c))
}

/// `str.isalnum` for one character: any Letter or Number category.
pub(crate) fn is_alnum(c: char) -> bool {
    GeneralCategoryGroup::Letter.union(GeneralCategoryGroup::Number).contains(GeneralCategory::for_char(c))
}

/// `str.isdecimal` for one character: Decimal_Number.
pub(crate) fn is_decimal(c: char) -> bool {
    matches!(GeneralCategory::for_char(c), GeneralCategory::DecimalNumber)
}

/// `str.isspace` for one character: Space_Separator, or bidi whitespace,
/// paragraph or segment separator.
pub(crate) fn is_space(c: char) -> bool {
    matches!(GeneralCategory::for_char(c), GeneralCategory::SpaceSeparator)
        || matches!(
            BidiClass::for_char(c),
            BidiClass::WhiteSpace | BidiClass::ParagraphSeparator | BidiClass::SegmentSeparator
        )
}

/// What repr() prints as itself (not Cc, Cf, Cs, Co, Cn, Zl, Zp, Zs).
pub(crate) fn is_repr_printable(c: char) -> bool {
    !matches!(
        GeneralCategory::for_char(c),
        GeneralCategory::SpaceSeparator
            | GeneralCategory::LineSeparator
            | GeneralCategory::ParagraphSeparator
            | GeneralCategory::Control
            | GeneralCategory::Format
            | GeneralCategory::Surrogate
            | GeneralCategory::PrivateUse
            | GeneralCategory::Unassigned
    )
}

/// May start a Python identifier: `_` or XID_Start.
pub(crate) fn is_xid_start(c: char) -> bool {
    c == '_' || XidStart::for_char(c)
}

/// May continue a Python identifier: XID_Continue.
pub(crate) fn is_xid_continue(c: char) -> bool {
    XidContinue::for_char(c)
}

/// `Py_UNICODE_TOLOWER`: the simple (one-to-one) lowercase mapping.
pub(crate) fn simple_lowercase(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    CaseMapper::new().simple_lowercase(c)
}

/// `Py_UNICODE_TOUPPER`: the simple (one-to-one) uppercase mapping.
pub(crate) fn simple_uppercase(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_uppercase();
    }
    CaseMapper::new().simple_uppercase(c)
}

/// `\N{name}`: a character by its name, a derived name or an alias. Named
/// sequences are several characters, so they don't resolve here.
pub(crate) fn lookup_character(name: &str) -> Option<char> {
    if let Some(c) = unicode_names2::character(name).or_else(|| tangut(name)) {
        return Some(c);
    }
    let key = name.to_ascii_uppercase();
    NAME_ALIASES.binary_search_by_key(&key.as_str(), |(n, _)| *n).ok().map(|i| NAME_ALIASES[i].1)
}

/// "TANGUT IDEOGRAPH-<hex>", which unicode_names2 doesn't derive. CPython
/// compares the prefix case-insensitively and takes 4 to 6 hex digits with
/// no leading zero and no spaces.
fn tangut(name: &str) -> Option<char> {
    const RANGES: [(u32, u32); 2] = [(0x17000, 0x187FF), (0x18D00, 0x18D1E)];
    let folded = name.to_ascii_uppercase();
    let hex = folded.strip_prefix("TANGUT IDEOGRAPH-")?;
    if hex.len() < 4 || hex.len() > 6 || hex.starts_with('0') {
        return None;
    }
    let cp = u32::from_str_radix(hex, 16).ok()?;
    RANGES.iter().any(|&(a, b)| (a..=b).contains(&cp)).then(|| char::from_u32(cp)).flatten()
}

/// Unicode's name aliases (NameAliases.txt), sorted, from rustpython-unicode's generated tables.
static NAME_ALIASES: &[(&str, char)] = &[("ACK", '\u{6}'),
("ACKNOWLEDGE", '\u{6}'),
("ALERT", '\u{7}'),
("ALM", '\u{61C}'),
("APC", '\u{9F}'),
("APPLICATION PROGRAM COMMAND", '\u{9F}'),
("ARABIC SMALL HIGH LIGATURE ALEF WITH YEH BARREE", '\u{616}'),
("BACKSPACE", '\u{8}'),
("BAMUM LETTER PHASE-A MAEMGBIEE", '\u{1680B}'),
("BAMUM LETTER PHASE-B NGGOM", '\u{1688E}'),
("BAMUM LETTER PHASE-B PUNGGAAM", '\u{16881}'),
("BAMUM LETTER PHASE-C SHETFON", '\u{168DC}'),
("BAMUM LETTER PHASE-E NGGOP", '\u{1697D}'),
("BEL", '\u{7}'),
("BOM", '\u{FEFF}'),
("BPH", '\u{82}'),
("BREAK PERMITTED HERE", '\u{82}'),
("BS", '\u{8}'),
("BYTE ORDER MARK", '\u{FEFF}'),
("BYZANTINE MUSICAL SYMBOL FTHORA SKLIRON CHROMA VASIS", '\u{1D0C5}'),
("CAN", '\u{18}'),
("CANCEL", '\u{18}'),
("CANCEL CHARACTER", '\u{94}'),
("CARRIAGE RETURN", '\u{D}'),
("CCH", '\u{94}'),
("CGJ", '\u{34F}'),
("CHARACTER TABULATION", '\u{9}'),
("CHARACTER TABULATION SET", '\u{88}'),
("CHARACTER TABULATION WITH JUSTIFICATION", '\u{89}'),
("CONTROL SEQUENCE INTRODUCER", '\u{9B}'),
("CR", '\u{D}'),
("CSI", '\u{9B}'),
("CUNEIFORM SIGN KALAM", '\u{12327}'),
("CUNEIFORM SIGN NU11 OVER NU11 BUR OVER BUR", '\u{122D5}'),
("CUNEIFORM SIGN NU11 TENU", '\u{122D4}'),
("DATA LINK ESCAPE", '\u{10}'),
("DC1", '\u{11}'),
("DC2", '\u{12}'),
("DC3", '\u{13}'),
("DC4", '\u{14}'),
("DCS", '\u{90}'),
("DEL", '\u{7F}'),
("DELETE", '\u{7F}'),
("DEVICE CONTROL FOUR", '\u{14}'),
("DEVICE CONTROL ONE", '\u{11}'),
("DEVICE CONTROL STRING", '\u{90}'),
("DEVICE CONTROL THREE", '\u{13}'),
("DEVICE CONTROL TWO", '\u{12}'),
("DLE", '\u{10}'),
("EM", '\u{19}'),
("END OF GUARDED AREA", '\u{97}'),
("END OF LINE", '\u{A}'),
("END OF MEDIUM", '\u{19}'),
("END OF PROTECTED AREA", '\u{97}'),
("END OF SELECTED AREA", '\u{87}'),
("END OF TEXT", '\u{3}'),
("END OF TRANSMISSION", '\u{4}'),
("END OF TRANSMISSION BLOCK", '\u{17}'),
("ENQ", '\u{5}'),
("ENQUIRY", '\u{5}'),
("EOL", '\u{A}'),
("EOM", '\u{19}'),
("EOT", '\u{4}'),
("EPA", '\u{97}'),
("ESA", '\u{87}'),
("ESC", '\u{1B}'),
("ESCAPE", '\u{1B}'),
("ETB", '\u{17}'),
("ETX", '\u{3}'),
("FF", '\u{C}'),
("FILE SEPARATOR", '\u{1C}'),
("FORM FEED", '\u{C}'),
("FS", '\u{1C}'),
("FSI", '\u{2068}'),
("FVS1", '\u{180B}'),
("FVS2", '\u{180C}'),
("FVS3", '\u{180D}'),
("FVS4", '\u{180F}'),
("GROUP SEPARATOR", '\u{1D}'),
("GS", '\u{1D}'),
("HANGUL JONGSEONG SSANGYESIEUNG", '\u{11EE}'),
("HANGUL JONGSEONG YESIEUNG-KHIEUKH", '\u{11EF}'),
("HANGUL JONGSEONG YESIEUNG-KIYEOK", '\u{11EC}'),
("HANGUL JONGSEONG YESIEUNG-SSANGKIYEOK", '\u{11ED}'),
("HENTAIGANA LETTER E-1", '\u{1B001}'),
("HIGH OCTET PRESET", '\u{81}'),
("HOP", '\u{81}'),
("HORIZONTAL TABULATION", '\u{9}'),
("HORIZONTAL TABULATION SET", '\u{88}'),
("HORIZONTAL TABULATION WITH JUSTIFICATION", '\u{89}'),
("HT", '\u{9}'),
("HTJ", '\u{89}'),
("HTS", '\u{88}'),
("IND", '\u{84}'),
("INDEX", '\u{84}'),
("INFORMATION SEPARATOR FOUR", '\u{1C}'),
("INFORMATION SEPARATOR ONE", '\u{1F}'),
("INFORMATION SEPARATOR THREE", '\u{1D}'),
("INFORMATION SEPARATOR TWO", '\u{1E}'),
("KANNADA LETTER LLLA", '\u{CDE}'),
("LAO LETTER FO FAY", '\u{E9F}'),
("LAO LETTER FO FON", '\u{E9D}'),
("LAO LETTER LO", '\u{EA5}'),
("LAO LETTER RO", '\u{EA3}'),
("LATIN CAPITAL LETTER GHA", '\u{1A2}'),
("LATIN SMALL LETTER GHA", '\u{1A3}'),
("LEFTWARDS TRIANGLE-HEADED ARROW WITH DOUBLE VERTICAL STROKE", '\u{2B7A}'),
("LF", '\u{A}'),
("LINE FEED", '\u{A}'),
("LINE TABULATION", '\u{B}'),
("LINE TABULATION SET", '\u{8A}'),
("LOCKING-SHIFT ONE", '\u{E}'),
("LOCKING-SHIFT ZERO", '\u{F}'),
("LRE", '\u{202A}'),
("LRI", '\u{2066}'),
("LRM", '\u{200E}'),
("LRO", '\u{202D}'),
("MEDEFAIDRIN CAPITAL LETTER H", '\u{16E56}'),
("MEDEFAIDRIN CAPITAL LETTER NG", '\u{16E57}'),
("MEDEFAIDRIN SMALL LETTER H", '\u{16E76}'),
("MEDEFAIDRIN SMALL LETTER NG", '\u{16E77}'),
("MENDE KIKAKUI SYLLABLE M172 MBO", '\u{1E899}'),
("MENDE KIKAKUI SYLLABLE M174 MBOO", '\u{1E89A}'),
("MESSAGE WAITING", '\u{95}'),
("MICR DASH SYMBOL", '\u{2449}'),
("MICR ON US SYMBOL", '\u{2448}'),
("MMSP", '\u{205F}'),
("MVS", '\u{180E}'),
("MW", '\u{95}'),
("MYANMAR LETTER KHAMTI LLA", '\u{AA6E}'),
("NAK", '\u{15}'),
("NBH", '\u{83}'),
("NBSP", '\u{A0}'),
("NEGATIVE ACKNOWLEDGE", '\u{15}'),
("NEL", '\u{85}'),
("NEW LINE", '\u{A}'),
("NEXT LINE", '\u{85}'),
("NL", '\u{A}'),
("NNBSP", '\u{202F}'),
("NO BREAK HERE", '\u{83}'),
("NUL", '\u{0}'),
("NULL", '\u{0}'),
("OPERATING SYSTEM COMMAND", '\u{9D}'),
("OSC", '\u{9D}'),
("PAD", '\u{80}'),
("PADDING CHARACTER", '\u{80}'),
("PARTIAL LINE BACKWARD", '\u{8C}'),
("PARTIAL LINE DOWN", '\u{8B}'),
("PARTIAL LINE FORWARD", '\u{8B}'),
("PARTIAL LINE UP", '\u{8C}'),
("PDF", '\u{202C}'),
("PDI", '\u{2069}'),
("PLD", '\u{8B}'),
("PLU", '\u{8C}'),
("PM", '\u{9E}'),
("PRESENTATION FORM FOR VERTICAL RIGHT WHITE LENTICULAR BRACKET", '\u{FE18}'),
("PRIVACY MESSAGE", '\u{9E}'),
("PRIVATE USE ONE", '\u{91}'),
("PRIVATE USE TWO", '\u{92}'),
("PRIVATE USE-1", '\u{91}'),
("PRIVATE USE-2", '\u{92}'),
("PU1", '\u{91}'),
("PU2", '\u{92}'),
("RECORD SEPARATOR", '\u{1E}'),
("REVERSE INDEX", '\u{8D}'),
("REVERSE LINE FEED", '\u{8D}'),
("RI", '\u{8D}'),
("RIGHTWARDS TRIANGLE-HEADED ARROW WITH DOUBLE VERTICAL STROKE", '\u{2B7C}'),
("RLE", '\u{202B}'),
("RLI", '\u{2067}'),
("RLM", '\u{200F}'),
("RLO", '\u{202E}'),
("RS", '\u{1E}'),
("SCI", '\u{9A}'),
("SET TRANSMIT STATE", '\u{93}'),
("SGC", '\u{99}'),
("SHIFT IN", '\u{F}'),
("SHIFT OUT", '\u{E}'),
("SHY", '\u{AD}'),
("SI", '\u{F}'),
("SINGLE CHARACTER INTRODUCER", '\u{9A}'),
("SINGLE GRAPHIC CHARACTER INTRODUCER", '\u{99}'),
("SINGLE SHIFT THREE", '\u{8F}'),
("SINGLE SHIFT TWO", '\u{8E}'),
("SINGLE-SHIFT-2", '\u{8E}'),
("SINGLE-SHIFT-3", '\u{8F}'),
("SO", '\u{E}'),
("SOH", '\u{1}'),
("SOS", '\u{98}'),
("SP", '\u{20}'),
("SPA", '\u{96}'),
("SS2", '\u{8E}'),
("SS3", '\u{8F}'),
("SSA", '\u{86}'),
("ST", '\u{9C}'),
("START OF GUARDED AREA", '\u{96}'),
("START OF HEADING", '\u{1}'),
("START OF PROTECTED AREA", '\u{96}'),
("START OF SELECTED AREA", '\u{86}'),
("START OF STRING", '\u{98}'),
("START OF TEXT", '\u{2}'),
("STRING TERMINATOR", '\u{9C}'),
("STS", '\u{93}'),
("STX", '\u{2}'),
("SUB", '\u{1A}'),
("SUBSTITUTE", '\u{1A}'),
("SUNDANESE LETTER ARCHAIC I", '\u{1BBD}'),
("SYN", '\u{16}'),
("SYNCHRONOUS IDLE", '\u{16}'),
("SYRIAC SUBLINEAR COLON SKEWED LEFT", '\u{709}'),
("TAB", '\u{9}'),
("TIBETAN MARK BKA- SHOG GI MGO RGYAN", '\u{FD0}'),
("UNIT SEPARATOR", '\u{1F}'),
("US", '\u{1F}'),
("VERTICAL TABULATION", '\u{B}'),
("VERTICAL TABULATION SET", '\u{8A}'),
("VS1", '\u{FE00}'),
("VS10", '\u{FE09}'),
("VS100", '\u{E0153}'),
("VS101", '\u{E0154}'),
("VS102", '\u{E0155}'),
("VS103", '\u{E0156}'),
("VS104", '\u{E0157}'),
("VS105", '\u{E0158}'),
("VS106", '\u{E0159}'),
("VS107", '\u{E015A}'),
("VS108", '\u{E015B}'),
("VS109", '\u{E015C}'),
("VS11", '\u{FE0A}'),
("VS110", '\u{E015D}'),
("VS111", '\u{E015E}'),
("VS112", '\u{E015F}'),
("VS113", '\u{E0160}'),
("VS114", '\u{E0161}'),
("VS115", '\u{E0162}'),
("VS116", '\u{E0163}'),
("VS117", '\u{E0164}'),
("VS118", '\u{E0165}'),
("VS119", '\u{E0166}'),
("VS12", '\u{FE0B}'),
("VS120", '\u{E0167}'),
("VS121", '\u{E0168}'),
("VS122", '\u{E0169}'),
("VS123", '\u{E016A}'),
("VS124", '\u{E016B}'),
("VS125", '\u{E016C}'),
("VS126", '\u{E016D}'),
("VS127", '\u{E016E}'),
("VS128", '\u{E016F}'),
("VS129", '\u{E0170}'),
("VS13", '\u{FE0C}'),
("VS130", '\u{E0171}'),
("VS131", '\u{E0172}'),
("VS132", '\u{E0173}'),
("VS133", '\u{E0174}'),
("VS134", '\u{E0175}'),
("VS135", '\u{E0176}'),
("VS136", '\u{E0177}'),
("VS137", '\u{E0178}'),
("VS138", '\u{E0179}'),
("VS139", '\u{E017A}'),
("VS14", '\u{FE0D}'),
("VS140", '\u{E017B}'),
("VS141", '\u{E017C}'),
("VS142", '\u{E017D}'),
("VS143", '\u{E017E}'),
("VS144", '\u{E017F}'),
("VS145", '\u{E0180}'),
("VS146", '\u{E0181}'),
("VS147", '\u{E0182}'),
("VS148", '\u{E0183}'),
("VS149", '\u{E0184}'),
("VS15", '\u{FE0E}'),
("VS150", '\u{E0185}'),
("VS151", '\u{E0186}'),
("VS152", '\u{E0187}'),
("VS153", '\u{E0188}'),
("VS154", '\u{E0189}'),
("VS155", '\u{E018A}'),
("VS156", '\u{E018B}'),
("VS157", '\u{E018C}'),
("VS158", '\u{E018D}'),
("VS159", '\u{E018E}'),
("VS16", '\u{FE0F}'),
("VS160", '\u{E018F}'),
("VS161", '\u{E0190}'),
("VS162", '\u{E0191}'),
("VS163", '\u{E0192}'),
("VS164", '\u{E0193}'),
("VS165", '\u{E0194}'),
("VS166", '\u{E0195}'),
("VS167", '\u{E0196}'),
("VS168", '\u{E0197}'),
("VS169", '\u{E0198}'),
("VS17", '\u{E0100}'),
("VS170", '\u{E0199}'),
("VS171", '\u{E019A}'),
("VS172", '\u{E019B}'),
("VS173", '\u{E019C}'),
("VS174", '\u{E019D}'),
("VS175", '\u{E019E}'),
("VS176", '\u{E019F}'),
("VS177", '\u{E01A0}'),
("VS178", '\u{E01A1}'),
("VS179", '\u{E01A2}'),
("VS18", '\u{E0101}'),
("VS180", '\u{E01A3}'),
("VS181", '\u{E01A4}'),
("VS182", '\u{E01A5}'),
("VS183", '\u{E01A6}'),
("VS184", '\u{E01A7}'),
("VS185", '\u{E01A8}'),
("VS186", '\u{E01A9}'),
("VS187", '\u{E01AA}'),
("VS188", '\u{E01AB}'),
("VS189", '\u{E01AC}'),
("VS19", '\u{E0102}'),
("VS190", '\u{E01AD}'),
("VS191", '\u{E01AE}'),
("VS192", '\u{E01AF}'),
("VS193", '\u{E01B0}'),
("VS194", '\u{E01B1}'),
("VS195", '\u{E01B2}'),
("VS196", '\u{E01B3}'),
("VS197", '\u{E01B4}'),
("VS198", '\u{E01B5}'),
("VS199", '\u{E01B6}'),
("VS2", '\u{FE01}'),
("VS20", '\u{E0103}'),
("VS200", '\u{E01B7}'),
("VS201", '\u{E01B8}'),
("VS202", '\u{E01B9}'),
("VS203", '\u{E01BA}'),
("VS204", '\u{E01BB}'),
("VS205", '\u{E01BC}'),
("VS206", '\u{E01BD}'),
("VS207", '\u{E01BE}'),
("VS208", '\u{E01BF}'),
("VS209", '\u{E01C0}'),
("VS21", '\u{E0104}'),
("VS210", '\u{E01C1}'),
("VS211", '\u{E01C2}'),
("VS212", '\u{E01C3}'),
("VS213", '\u{E01C4}'),
("VS214", '\u{E01C5}'),
("VS215", '\u{E01C6}'),
("VS216", '\u{E01C7}'),
("VS217", '\u{E01C8}'),
("VS218", '\u{E01C9}'),
("VS219", '\u{E01CA}'),
("VS22", '\u{E0105}'),
("VS220", '\u{E01CB}'),
("VS221", '\u{E01CC}'),
("VS222", '\u{E01CD}'),
("VS223", '\u{E01CE}'),
("VS224", '\u{E01CF}'),
("VS225", '\u{E01D0}'),
("VS226", '\u{E01D1}'),
("VS227", '\u{E01D2}'),
("VS228", '\u{E01D3}'),
("VS229", '\u{E01D4}'),
("VS23", '\u{E0106}'),
("VS230", '\u{E01D5}'),
("VS231", '\u{E01D6}'),
("VS232", '\u{E01D7}'),
("VS233", '\u{E01D8}'),
("VS234", '\u{E01D9}'),
("VS235", '\u{E01DA}'),
("VS236", '\u{E01DB}'),
("VS237", '\u{E01DC}'),
("VS238", '\u{E01DD}'),
("VS239", '\u{E01DE}'),
("VS24", '\u{E0107}'),
("VS240", '\u{E01DF}'),
("VS241", '\u{E01E0}'),
("VS242", '\u{E01E1}'),
("VS243", '\u{E01E2}'),
("VS244", '\u{E01E3}'),
("VS245", '\u{E01E4}'),
("VS246", '\u{E01E5}'),
("VS247", '\u{E01E6}'),
("VS248", '\u{E01E7}'),
("VS249", '\u{E01E8}'),
("VS25", '\u{E0108}'),
("VS250", '\u{E01E9}'),
("VS251", '\u{E01EA}'),
("VS252", '\u{E01EB}'),
("VS253", '\u{E01EC}'),
("VS254", '\u{E01ED}'),
("VS255", '\u{E01EE}'),
("VS256", '\u{E01EF}'),
("VS26", '\u{E0109}'),
("VS27", '\u{E010A}'),
("VS28", '\u{E010B}'),
("VS29", '\u{E010C}'),
("VS3", '\u{FE02}'),
("VS30", '\u{E010D}'),
("VS31", '\u{E010E}'),
("VS32", '\u{E010F}'),
("VS33", '\u{E0110}'),
("VS34", '\u{E0111}'),
("VS35", '\u{E0112}'),
("VS36", '\u{E0113}'),
("VS37", '\u{E0114}'),
("VS38", '\u{E0115}'),
("VS39", '\u{E0116}'),
("VS4", '\u{FE03}'),
("VS40", '\u{E0117}'),
("VS41", '\u{E0118}'),
("VS42", '\u{E0119}'),
("VS43", '\u{E011A}'),
("VS44", '\u{E011B}'),
("VS45", '\u{E011C}'),
("VS46", '\u{E011D}'),
("VS47", '\u{E011E}'),
("VS48", '\u{E011F}'),
("VS49", '\u{E0120}'),
("VS5", '\u{FE04}'),
("VS50", '\u{E0121}'),
("VS51", '\u{E0122}'),
("VS52", '\u{E0123}'),
("VS53", '\u{E0124}'),
("VS54", '\u{E0125}'),
("VS55", '\u{E0126}'),
("VS56", '\u{E0127}'),
("VS57", '\u{E0128}'),
("VS58", '\u{E0129}'),
("VS59", '\u{E012A}'),
("VS6", '\u{FE05}'),
("VS60", '\u{E012B}'),
("VS61", '\u{E012C}'),
("VS62", '\u{E012D}'),
("VS63", '\u{E012E}'),
("VS64", '\u{E012F}'),
("VS65", '\u{E0130}'),
("VS66", '\u{E0131}'),
("VS67", '\u{E0132}'),
("VS68", '\u{E0133}'),
("VS69", '\u{E0134}'),
("VS7", '\u{FE06}'),
("VS70", '\u{E0135}'),
("VS71", '\u{E0136}'),
("VS72", '\u{E0137}'),
("VS73", '\u{E0138}'),
("VS74", '\u{E0139}'),
("VS75", '\u{E013A}'),
("VS76", '\u{E013B}'),
("VS77", '\u{E013C}'),
("VS78", '\u{E013D}'),
("VS79", '\u{E013E}'),
("VS8", '\u{FE07}'),
("VS80", '\u{E013F}'),
("VS81", '\u{E0140}'),
("VS82", '\u{E0141}'),
("VS83", '\u{E0142}'),
("VS84", '\u{E0143}'),
("VS85", '\u{E0144}'),
("VS86", '\u{E0145}'),
("VS87", '\u{E0146}'),
("VS88", '\u{E0147}'),
("VS89", '\u{E0148}'),
("VS9", '\u{FE08}'),
("VS90", '\u{E0149}'),
("VS91", '\u{E014A}'),
("VS92", '\u{E014B}'),
("VS93", '\u{E014C}'),
("VS94", '\u{E014D}'),
("VS95", '\u{E014E}'),
("VS96", '\u{E014F}'),
("VS97", '\u{E0150}'),
("VS98", '\u{E0151}'),
("VS99", '\u{E0152}'),
("VT", '\u{B}'),
("VTS", '\u{8A}'),
("WEIERSTRASS ELLIPTIC FUNCTION", '\u{2118}'),
("WJ", '\u{2060}'),
("YI SYLLABLE ITERATION MARK", '\u{A015}'),
("ZWJ", '\u{200D}'),
("ZWNBSP", '\u{FEFF}'),
("ZWNJ", '\u{200C}'),
("ZWSP", '\u{200B}'),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_resolve_as_in_cpython() {
        assert_eq!(lookup_character("LATIN SMALL LETTER E WITH ACUTE"), Some('é'));
        assert_eq!(lookup_character("latin small letter e with acute"), Some('é'));
        assert_eq!(lookup_character("BOM"), Some('\u{FEFF}'));
        assert_eq!(lookup_character("TANGUT IDEOGRAPH-17000"), Some('\u{17000}'));
        assert_eq!(lookup_character("HANGUL SYLLABLE GA"), Some('\u{AC00}'));
        assert_eq!(lookup_character("CJK UNIFIED IDEOGRAPH-4E00"), Some('\u{4E00}'));
        assert_eq!(lookup_character("TANGUT IDEOGRAPH-017000"), None);
        assert_eq!(lookup_character("ARABIC SEQUENCE NOON WITH KEHEH"), None);
        assert_eq!(lookup_character("NOPE"), None);
        assert!(NAME_ALIASES.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn classes() {
        assert!(is_alnum('٣') && is_decimal('٣') && !is_decimal('²') && is_alnum('²'));
        assert!(is_space('\u{1c}') && is_space('\u{85}') && !is_space('\u{200b}'));
        assert!(is_xid_start('_') && is_xid_start('가') && !is_xid_start('1') && is_xid_continue('1'));
        assert_eq!(simple_lowercase('\u{212a}'), 'k');
        assert_eq!(simple_uppercase('ß'), 'ß');
    }
}
