//! The refused characters of a feature file, the byte-order mark and files
//! that are not UTF-8 (D15, D16, D65, D149, D150; the names proposal, A1).
//!
//! One fixed table of 236 character numbers with their names, the same rows as
//! the JavaScript runner's list. No Unicode property and no library test for
//! white space is used on the path a feature file takes: a character is
//! refused because its number is in this table, so a later version of Unicode
//! changes nothing. The tab and the line feed are not on the table (D15, D16),
//! nor are the variation selectors U+FE00 to U+FE0F and U+E0100 to U+E01EF
//! (D150). A carriage return is on it, and is refused only where no line feed
//! follows it; a byte-order mark is on it, and is refused everywhere but as
//! the very first character of the file (D15).

use crate::refusal::{frame_text, Place, RefusalName};

/// The refused characters: number and name, in ascending order of number. The
/// names are this table's, never the runtime's; U+2065, which Unicode has not
/// assigned, takes this build's own name, as the JavaScript runner's does.
const REFUSED_CHARACTERS: [(u32, &str); 236] = [
    (0x0000, "NULL"),
    (0x0001, "START OF HEADING"),
    (0x0002, "START OF TEXT"),
    (0x0003, "END OF TEXT"),
    (0x0004, "END OF TRANSMISSION"),
    (0x0005, "ENQUIRY"),
    (0x0006, "ACKNOWLEDGE"),
    (0x0007, "ALERT"),
    (0x0008, "BACKSPACE"),
    (0x000B, "LINE TABULATION"),
    (0x000C, "FORM FEED"),
    (0x000D, "CARRIAGE RETURN"),
    (0x000E, "SHIFT OUT"),
    (0x000F, "SHIFT IN"),
    (0x0010, "DATA LINK ESCAPE"),
    (0x0011, "DEVICE CONTROL ONE"),
    (0x0012, "DEVICE CONTROL TWO"),
    (0x0013, "DEVICE CONTROL THREE"),
    (0x0014, "DEVICE CONTROL FOUR"),
    (0x0015, "NEGATIVE ACKNOWLEDGE"),
    (0x0016, "SYNCHRONOUS IDLE"),
    (0x0017, "END OF TRANSMISSION BLOCK"),
    (0x0018, "CANCEL"),
    (0x0019, "END OF MEDIUM"),
    (0x001A, "SUBSTITUTE"),
    (0x001B, "ESCAPE"),
    (0x001C, "INFORMATION SEPARATOR FOUR"),
    (0x001D, "INFORMATION SEPARATOR THREE"),
    (0x001E, "INFORMATION SEPARATOR TWO"),
    (0x001F, "INFORMATION SEPARATOR ONE"),
    (0x007F, "DELETE"),
    (0x0080, "PADDING CHARACTER"),
    (0x0081, "HIGH OCTET PRESET"),
    (0x0082, "BREAK PERMITTED HERE"),
    (0x0083, "NO BREAK HERE"),
    (0x0084, "INDEX"),
    (0x0085, "NEXT LINE"),
    (0x0086, "START OF SELECTED AREA"),
    (0x0087, "END OF SELECTED AREA"),
    (0x0088, "CHARACTER TABULATION SET"),
    (0x0089, "CHARACTER TABULATION WITH JUSTIFICATION"),
    (0x008A, "LINE TABULATION SET"),
    (0x008B, "PARTIAL LINE FORWARD"),
    (0x008C, "PARTIAL LINE BACKWARD"),
    (0x008D, "REVERSE LINE FEED"),
    (0x008E, "SINGLE SHIFT TWO"),
    (0x008F, "SINGLE SHIFT THREE"),
    (0x0090, "DEVICE CONTROL STRING"),
    (0x0091, "PRIVATE USE ONE"),
    (0x0092, "PRIVATE USE TWO"),
    (0x0093, "SET TRANSMIT STATE"),
    (0x0094, "CANCEL CHARACTER"),
    (0x0095, "MESSAGE WAITING"),
    (0x0096, "START OF GUARDED AREA"),
    (0x0097, "END OF GUARDED AREA"),
    (0x0098, "START OF STRING"),
    (0x0099, "SINGLE GRAPHIC CHARACTER INTRODUCER"),
    (0x009A, "SINGLE CHARACTER INTRODUCER"),
    (0x009B, "CONTROL SEQUENCE INTRODUCER"),
    (0x009C, "STRING TERMINATOR"),
    (0x009D, "OPERATING SYSTEM COMMAND"),
    (0x009E, "PRIVACY MESSAGE"),
    (0x009F, "APPLICATION PROGRAM COMMAND"),
    (0x00A0, "NO-BREAK SPACE"),
    (0x00AD, "SOFT HYPHEN"),
    (0x034F, "COMBINING GRAPHEME JOINER"),
    (0x061C, "ARABIC LETTER MARK"),
    (0x070F, "SYRIAC ABBREVIATION MARK"),
    (0x115F, "HANGUL CHOSEONG FILLER"),
    (0x1160, "HANGUL JUNGSEONG FILLER"),
    (0x1680, "OGHAM SPACE MARK"),
    (0x17B4, "KHMER VOWEL INHERENT AQ"),
    (0x17B5, "KHMER VOWEL INHERENT AA"),
    (0x180B, "MONGOLIAN FREE VARIATION SELECTOR ONE"),
    (0x180C, "MONGOLIAN FREE VARIATION SELECTOR TWO"),
    (0x180D, "MONGOLIAN FREE VARIATION SELECTOR THREE"),
    (0x180E, "MONGOLIAN VOWEL SEPARATOR"),
    (0x180F, "MONGOLIAN FREE VARIATION SELECTOR FOUR"),
    (0x2000, "EN QUAD"),
    (0x2001, "EM QUAD"),
    (0x2002, "EN SPACE"),
    (0x2003, "EM SPACE"),
    (0x2004, "THREE-PER-EM SPACE"),
    (0x2005, "FOUR-PER-EM SPACE"),
    (0x2006, "SIX-PER-EM SPACE"),
    (0x2007, "FIGURE SPACE"),
    (0x2008, "PUNCTUATION SPACE"),
    (0x2009, "THIN SPACE"),
    (0x200A, "HAIR SPACE"),
    (0x200B, "ZERO WIDTH SPACE"),
    (0x200C, "ZERO WIDTH NON-JOINER"),
    (0x200D, "ZERO WIDTH JOINER"),
    (0x200E, "LEFT-TO-RIGHT MARK"),
    (0x200F, "RIGHT-TO-LEFT MARK"),
    (0x2028, "LINE SEPARATOR"),
    (0x2029, "PARAGRAPH SEPARATOR"),
    (0x202A, "LEFT-TO-RIGHT EMBEDDING"),
    (0x202B, "RIGHT-TO-LEFT EMBEDDING"),
    (0x202C, "POP DIRECTIONAL FORMATTING"),
    (0x202D, "LEFT-TO-RIGHT OVERRIDE"),
    (0x202E, "RIGHT-TO-LEFT OVERRIDE"),
    (0x202F, "NARROW NO-BREAK SPACE"),
    (0x205F, "MEDIUM MATHEMATICAL SPACE"),
    (0x2060, "WORD JOINER"),
    (0x2061, "FUNCTION APPLICATION"),
    (0x2062, "INVISIBLE TIMES"),
    (0x2063, "INVISIBLE SEPARATOR"),
    (0x2064, "INVISIBLE PLUS"),
    (0x2065, "RESERVED INVISIBLE CODE POINT"),
    (0x2066, "LEFT-TO-RIGHT ISOLATE"),
    (0x2067, "RIGHT-TO-LEFT ISOLATE"),
    (0x2068, "FIRST STRONG ISOLATE"),
    (0x2069, "POP DIRECTIONAL ISOLATE"),
    (0x206A, "INHIBIT SYMMETRIC SWAPPING"),
    (0x206B, "ACTIVATE SYMMETRIC SWAPPING"),
    (0x206C, "INHIBIT ARABIC FORM SHAPING"),
    (0x206D, "ACTIVATE ARABIC FORM SHAPING"),
    (0x206E, "NATIONAL DIGIT SHAPES"),
    (0x206F, "NOMINAL DIGIT SHAPES"),
    (0x2800, "BRAILLE PATTERN BLANK"),
    (0x3000, "IDEOGRAPHIC SPACE"),
    (0x3164, "HANGUL FILLER"),
    (0xFEFF, "ZERO WIDTH NO-BREAK SPACE"),
    (0xFFA0, "HALFWIDTH HANGUL FILLER"),
    (0xFFF9, "INTERLINEAR ANNOTATION ANCHOR"),
    (0xFFFA, "INTERLINEAR ANNOTATION SEPARATOR"),
    (0xFFFB, "INTERLINEAR ANNOTATION TERMINATOR"),
    (0x1BCA0, "SHORTHAND FORMAT LETTER OVERLAP"),
    (0x1BCA1, "SHORTHAND FORMAT CONTINUING OVERLAP"),
    (0x1BCA2, "SHORTHAND FORMAT DOWN STEP"),
    (0x1BCA3, "SHORTHAND FORMAT UP STEP"),
    (0x1D173, "MUSICAL SYMBOL BEGIN BEAM"),
    (0x1D174, "MUSICAL SYMBOL END BEAM"),
    (0x1D175, "MUSICAL SYMBOL BEGIN TIE"),
    (0x1D176, "MUSICAL SYMBOL END TIE"),
    (0x1D177, "MUSICAL SYMBOL BEGIN SLUR"),
    (0x1D178, "MUSICAL SYMBOL END SLUR"),
    (0x1D179, "MUSICAL SYMBOL BEGIN PHRASE"),
    (0x1D17A, "MUSICAL SYMBOL END PHRASE"),
    (0xE0001, "LANGUAGE TAG"),
    (0xE0020, "TAG SPACE"),
    (0xE0021, "TAG EXCLAMATION MARK"),
    (0xE0022, "TAG QUOTATION MARK"),
    (0xE0023, "TAG NUMBER SIGN"),
    (0xE0024, "TAG DOLLAR SIGN"),
    (0xE0025, "TAG PERCENT SIGN"),
    (0xE0026, "TAG AMPERSAND"),
    (0xE0027, "TAG APOSTROPHE"),
    (0xE0028, "TAG LEFT PARENTHESIS"),
    (0xE0029, "TAG RIGHT PARENTHESIS"),
    (0xE002A, "TAG ASTERISK"),
    (0xE002B, "TAG PLUS SIGN"),
    (0xE002C, "TAG COMMA"),
    (0xE002D, "TAG HYPHEN-MINUS"),
    (0xE002E, "TAG FULL STOP"),
    (0xE002F, "TAG SOLIDUS"),
    (0xE0030, "TAG DIGIT ZERO"),
    (0xE0031, "TAG DIGIT ONE"),
    (0xE0032, "TAG DIGIT TWO"),
    (0xE0033, "TAG DIGIT THREE"),
    (0xE0034, "TAG DIGIT FOUR"),
    (0xE0035, "TAG DIGIT FIVE"),
    (0xE0036, "TAG DIGIT SIX"),
    (0xE0037, "TAG DIGIT SEVEN"),
    (0xE0038, "TAG DIGIT EIGHT"),
    (0xE0039, "TAG DIGIT NINE"),
    (0xE003A, "TAG COLON"),
    (0xE003B, "TAG SEMICOLON"),
    (0xE003C, "TAG LESS-THAN SIGN"),
    (0xE003D, "TAG EQUALS SIGN"),
    (0xE003E, "TAG GREATER-THAN SIGN"),
    (0xE003F, "TAG QUESTION MARK"),
    (0xE0040, "TAG COMMERCIAL AT"),
    (0xE0041, "TAG LATIN CAPITAL LETTER A"),
    (0xE0042, "TAG LATIN CAPITAL LETTER B"),
    (0xE0043, "TAG LATIN CAPITAL LETTER C"),
    (0xE0044, "TAG LATIN CAPITAL LETTER D"),
    (0xE0045, "TAG LATIN CAPITAL LETTER E"),
    (0xE0046, "TAG LATIN CAPITAL LETTER F"),
    (0xE0047, "TAG LATIN CAPITAL LETTER G"),
    (0xE0048, "TAG LATIN CAPITAL LETTER H"),
    (0xE0049, "TAG LATIN CAPITAL LETTER I"),
    (0xE004A, "TAG LATIN CAPITAL LETTER J"),
    (0xE004B, "TAG LATIN CAPITAL LETTER K"),
    (0xE004C, "TAG LATIN CAPITAL LETTER L"),
    (0xE004D, "TAG LATIN CAPITAL LETTER M"),
    (0xE004E, "TAG LATIN CAPITAL LETTER N"),
    (0xE004F, "TAG LATIN CAPITAL LETTER O"),
    (0xE0050, "TAG LATIN CAPITAL LETTER P"),
    (0xE0051, "TAG LATIN CAPITAL LETTER Q"),
    (0xE0052, "TAG LATIN CAPITAL LETTER R"),
    (0xE0053, "TAG LATIN CAPITAL LETTER S"),
    (0xE0054, "TAG LATIN CAPITAL LETTER T"),
    (0xE0055, "TAG LATIN CAPITAL LETTER U"),
    (0xE0056, "TAG LATIN CAPITAL LETTER V"),
    (0xE0057, "TAG LATIN CAPITAL LETTER W"),
    (0xE0058, "TAG LATIN CAPITAL LETTER X"),
    (0xE0059, "TAG LATIN CAPITAL LETTER Y"),
    (0xE005A, "TAG LATIN CAPITAL LETTER Z"),
    (0xE005B, "TAG LEFT SQUARE BRACKET"),
    (0xE005C, "TAG REVERSE SOLIDUS"),
    (0xE005D, "TAG RIGHT SQUARE BRACKET"),
    (0xE005E, "TAG CIRCUMFLEX ACCENT"),
    (0xE005F, "TAG LOW LINE"),
    (0xE0060, "TAG GRAVE ACCENT"),
    (0xE0061, "TAG LATIN SMALL LETTER A"),
    (0xE0062, "TAG LATIN SMALL LETTER B"),
    (0xE0063, "TAG LATIN SMALL LETTER C"),
    (0xE0064, "TAG LATIN SMALL LETTER D"),
    (0xE0065, "TAG LATIN SMALL LETTER E"),
    (0xE0066, "TAG LATIN SMALL LETTER F"),
    (0xE0067, "TAG LATIN SMALL LETTER G"),
    (0xE0068, "TAG LATIN SMALL LETTER H"),
    (0xE0069, "TAG LATIN SMALL LETTER I"),
    (0xE006A, "TAG LATIN SMALL LETTER J"),
    (0xE006B, "TAG LATIN SMALL LETTER K"),
    (0xE006C, "TAG LATIN SMALL LETTER L"),
    (0xE006D, "TAG LATIN SMALL LETTER M"),
    (0xE006E, "TAG LATIN SMALL LETTER N"),
    (0xE006F, "TAG LATIN SMALL LETTER O"),
    (0xE0070, "TAG LATIN SMALL LETTER P"),
    (0xE0071, "TAG LATIN SMALL LETTER Q"),
    (0xE0072, "TAG LATIN SMALL LETTER R"),
    (0xE0073, "TAG LATIN SMALL LETTER S"),
    (0xE0074, "TAG LATIN SMALL LETTER T"),
    (0xE0075, "TAG LATIN SMALL LETTER U"),
    (0xE0076, "TAG LATIN SMALL LETTER V"),
    (0xE0077, "TAG LATIN SMALL LETTER W"),
    (0xE0078, "TAG LATIN SMALL LETTER X"),
    (0xE0079, "TAG LATIN SMALL LETTER Y"),
    (0xE007A, "TAG LATIN SMALL LETTER Z"),
    (0xE007B, "TAG LEFT CURLY BRACKET"),
    (0xE007C, "TAG VERTICAL LINE"),
    (0xE007D, "TAG RIGHT CURLY BRACKET"),
    (0xE007E, "TAG TILDE"),
    (0xE007F, "CANCEL TAG"),
];

/// The name of a refused character, or None for a character that is accepted.
fn refused_name(c: char) -> Option<&'static str> {
    let n = c as u32;
    // Printable ASCII is the common case: decided without the search.
    if (0x20..0x7F).contains(&n) {
        return None;
    }
    REFUSED_CHARACTERS
        .binary_search_by_key(&n, |&(code, _)| code)
        .ok()
        .map(|i| REFUSED_CHARACTERS[i].1)
}

/// The first refused character of a feature file's text, in file order.
pub(crate) struct Found {
    pub(crate) line: usize,
    /// 1-based, in Unicode characters (a tab is one); a skipped leading
    /// byte-order mark still takes column 1 of line 1.
    pub(crate) column: usize,
    pub(crate) code: u32,
    name: &'static str,
}

/// Scan the text once, before anything is read from it. Lines end at a line
/// feed only (a carriage return before one is part of the line break).
pub(crate) fn find_refused(text: &str) -> Option<Found> {
    let mut line = 1;
    let mut column = 1;
    let mut first = true;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let skipped = first && c == '\u{FEFF}';
        first = false;
        if c == '\n' {
            line += 1;
            column = 1;
            continue;
        }
        if !skipped && !(c == '\r' && chars.peek() == Some(&'\n')) {
            if let Some(name) = refused_name(c) {
                return Some(Found {
                    line,
                    column,
                    code: c as u32,
                    name,
                });
            }
        }
        column += 1;
    }
    None
}

/// The sentence of the `invisible-character` refusal, after the frame's
/// `file:line: error[invisible-character]: ` (the words are the JavaScript
/// runner's, byte for byte).
pub(crate) fn invisible_message(found: &Found) -> String {
    format!(
        "column {} holds U+{:04X} {}, a character a reader cannot see for what it is. \
         Nothing from this file runs. Remove or replace it; a text that needs it names it \
         by its number and builds it in step code.",
        found.column, found.code, found.name
    )
}

/// The framed refusal for the first refused character of `text`, if any.
pub(crate) fn invisible_refusal(text: &str, file: &str) -> Option<(usize, String)> {
    let found = find_refused(text)?;
    let framed = frame_text(
        RefusalName::InvisibleCharacter,
        &Place::Line {
            file: file.to_string(),
            line: u32::try_from(found.line).unwrap_or(u32::MAX),
        },
        &invisible_message(&found),
    );
    Some((found.line, framed))
}

/// Where a byte string stops being well-formed UTF-8 (D149): the line (line
/// feed bytes before it, from 1) and the first byte of the first ill-formed
/// sequence. Rust's validator is Unicode Table 3-7: no over-long form, no
/// surrogate half, nothing above U+10FFFF, no sequence cut short. The text is
/// never decoded with a replacement character.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct BadUtf8 {
    pub(crate) line: usize,
    pub(crate) byte: u8,
}

/// The text of `bytes`, or where it stops being UTF-8.
pub(crate) fn decode(bytes: &[u8]) -> Result<&str, BadUtf8> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Ok(text),
        Err(e) => {
            let at = e.valid_up_to();
            let line = 1 + bytes[..at].iter().filter(|&&b| b == b'\n').count();
            Err(BadUtf8 {
                line,
                byte: bytes[at],
            })
        }
    }
}

/// The sentence of the `not-utf8` refusal. PROPOSED NAME, NOT YET APPROVED BY
/// THE OWNER (map question 7): built under the name the JavaScript runner
/// builds, with its words.
pub(crate) fn not_utf8_message(bad: &BadUtf8) -> String {
    format!(
        "the file holds a sequence of bytes that is not valid UTF-8, beginning with the byte \
         0x{:02X} (a file saved in an older encoding holds bytes like it). Nothing from this \
         file runs, and no bad byte is read as a replacement character. Save the file as UTF-8.",
        bad.byte
    )
}

/// The framed refusal for bytes that are not UTF-8.
pub(crate) fn not_utf8_refusal(bad: &BadUtf8, file: &str) -> String {
    frame_text(
        RefusalName::NotUtf8,
        &Place::Line {
            file: file.to_string(),
            line: u32::try_from(bad.line).unwrap_or(u32::MAX),
        },
        &not_utf8_message(bad),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Option<(usize, usize, u32)> {
        find_refused(text).map(|f| (f.line, f.column, f.code))
    }

    #[test]
    fn the_table_is_236_numbers_in_ascending_order_with_no_repeat() {
        assert_eq!(REFUSED_CHARACTERS.len(), 236);
        assert!(REFUSED_CHARACTERS.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn the_tab_the_line_feed_and_the_variation_selectors_are_not_on_it() {
        for c in ['\t', '\n', '\u{FE00}', '\u{FE0F}', '\u{E0100}', '\u{E01EF}'] {
            assert!(refused_name(c).is_none(), "{c:?}");
        }
        assert_eq!(
            refused_name('\u{2065}'),
            Some("RESERVED INVISIBLE CODE POINT")
        );
        assert_eq!(refused_name('\u{7F}'), Some("DELETE"));
    }

    #[test]
    fn a_leading_mark_is_skipped_and_still_takes_column_one() {
        assert_eq!(at("\u{FEFF}Feature: C"), None);
        assert_eq!(at("\u{FEFF}\u{FEFF}Feature: C"), Some((1, 2, 0xFEFF)));
        assert_eq!(at("\u{FEFF}F\u{200B}"), Some((1, 3, 0x200B)));
        assert_eq!(at("F\n\u{FEFF}"), Some((2, 1, 0xFEFF)));
    }

    #[test]
    fn a_carriage_return_is_refused_only_when_no_line_feed_follows() {
        assert_eq!(at("a\r\nb\r\n"), None);
        assert_eq!(at("a\rb"), Some((1, 2, 0x0D)));
        assert_eq!(at("a\r\r\n"), Some((1, 2, 0x0D)));
        assert_eq!(at("a\n\r  b"), Some((2, 1, 0x0D)));
        assert_eq!(at("a\r"), Some((1, 2, 0x0D)));
    }

    #[test]
    fn a_column_counts_characters_and_a_tab_is_one() {
        assert_eq!(at("\tx\u{200B}"), Some((1, 3, 0x200B)));
        // An emoji is one column, not two UTF-16 units and not four bytes.
        assert_eq!(at("\u{1F600}\u{E0041}"), Some((1, 2, 0xE0041)));
        // The line counts line feeds only: U+2028 and U+0085 end no line.
        assert_eq!(at("a\u{2028}"), Some((1, 2, 0x2028)));
    }

    #[test]
    fn the_first_refused_character_is_the_one_named() {
        assert_eq!(at("a\u{A0}b\u{200B}"), Some((1, 2, 0xA0)));
    }

    #[test]
    fn bad_utf8_names_the_line_of_the_first_bad_byte() {
        let bad = decode(b"a\nb\n\xA0c").expect_err("refused");
        assert_eq!((bad.line, bad.byte), (3, 0xA0));
        // A sequence cut short by the end of the file: its first byte.
        let cut = decode(b"a\n\xE2\x82").expect_err("refused");
        assert_eq!((cut.line, cut.byte), (2, 0xE2));
        assert_eq!(decode("é\u{FFFD}".as_bytes()), Ok("é\u{FFFD}"));
    }
}
