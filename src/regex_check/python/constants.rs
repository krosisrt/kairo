//! Lib/re/_constants.py: opcodes, position and category codes, flags.
//! The values are the matcher's (`sre::SreOpcode` and friends, SRE_MAGIC
//! 20230612); a test checks they agree.

pub(crate) const MAXREPEAT: u64 = u32::MAX as u64;
pub(crate) const MAXGROUPS: u64 = (u32::MAX / 2) as u64;
pub(crate) const MAXCODE: u64 = u32::MAX as u64;

// Opcodes.
pub(crate) const FAILURE: u32 = 0;
pub(crate) const SUCCESS: u32 = 1;
pub(crate) const ANY: u32 = 2;
pub(crate) const ANY_ALL: u32 = 3;
pub(crate) const ASSERT: u32 = 4;
pub(crate) const ASSERT_NOT: u32 = 5;
pub(crate) const AT: u32 = 6;
pub(crate) const BRANCH: u32 = 7;
pub(crate) const CATEGORY: u32 = 8;
pub(crate) const CHARSET: u32 = 9;
pub(crate) const BIGCHARSET: u32 = 10;
pub(crate) const GROUPREF: u32 = 11;
pub(crate) const GROUPREF_EXISTS: u32 = 12;
pub(crate) const IN: u32 = 13;
pub(crate) const INFO: u32 = 14;
pub(crate) const JUMP: u32 = 15;
pub(crate) const LITERAL: u32 = 16;
pub(crate) const MARK: u32 = 17;
pub(crate) const MAX_UNTIL: u32 = 18;
pub(crate) const MIN_UNTIL: u32 = 19;
pub(crate) const NOT_LITERAL: u32 = 20;
pub(crate) const NEGATE: u32 = 21;
pub(crate) const RANGE: u32 = 22;
pub(crate) const REPEAT: u32 = 23;
pub(crate) const REPEAT_ONE: u32 = 24;
pub(crate) const MIN_REPEAT_ONE: u32 = 26;
pub(crate) const ATOMIC_GROUP: u32 = 27;
pub(crate) const POSSESSIVE_REPEAT: u32 = 28;
pub(crate) const POSSESSIVE_REPEAT_ONE: u32 = 29;
pub(crate) const GROUPREF_IGNORE: u32 = 30;
pub(crate) const IN_IGNORE: u32 = 31;
pub(crate) const LITERAL_IGNORE: u32 = 32;
pub(crate) const NOT_LITERAL_IGNORE: u32 = 33;
pub(crate) const GROUPREF_UNI_IGNORE: u32 = 38;
pub(crate) const IN_UNI_IGNORE: u32 = 39;
pub(crate) const LITERAL_UNI_IGNORE: u32 = 40;
pub(crate) const NOT_LITERAL_UNI_IGNORE: u32 = 41;
pub(crate) const RANGE_UNI_IGNORE: u32 = 42;

// Positions (AT codes).
pub(crate) const AT_BEGINNING: u32 = 0;
pub(crate) const AT_BEGINNING_LINE: u32 = 1;
pub(crate) const AT_BEGINNING_STRING: u32 = 2;
pub(crate) const AT_BOUNDARY: u32 = 3;
pub(crate) const AT_NON_BOUNDARY: u32 = 4;
pub(crate) const AT_END: u32 = 5;
pub(crate) const AT_END_LINE: u32 = 6;
pub(crate) const AT_END_STRING: u32 = 7;
pub(crate) const AT_UNI_BOUNDARY: u32 = 10;
pub(crate) const AT_UNI_NON_BOUNDARY: u32 = 11;

// Categories; the Unicode ones are these + 10 (CH_UNICODE).
pub(crate) const CATEGORY_DIGIT: u32 = 0;
pub(crate) const CATEGORY_NOT_DIGIT: u32 = 1;
pub(crate) const CATEGORY_SPACE: u32 = 2;
pub(crate) const CATEGORY_NOT_SPACE: u32 = 3;
pub(crate) const CATEGORY_WORD: u32 = 4;
pub(crate) const CATEGORY_NOT_WORD: u32 = 5;
pub(crate) const CH_UNICODE_OFFSET: u32 = 10;

// Flags.
pub(crate) const SRE_FLAG_IGNORECASE: u32 = 2;
pub(crate) const SRE_FLAG_LOCALE: u32 = 4;
pub(crate) const SRE_FLAG_MULTILINE: u32 = 8;
pub(crate) const SRE_FLAG_DOTALL: u32 = 16;
pub(crate) const SRE_FLAG_UNICODE: u32 = 32;
pub(crate) const SRE_FLAG_VERBOSE: u32 = 64;
pub(crate) const SRE_FLAG_ASCII: u32 = 256;
pub(crate) const TYPE_FLAGS: u32 = SRE_FLAG_ASCII | SRE_FLAG_LOCALE | SRE_FLAG_UNICODE;

// INFO block flags.
pub(crate) const SRE_INFO_PREFIX: u32 = 1;
pub(crate) const SRE_INFO_LITERAL: u32 = 2;
pub(crate) const SRE_INFO_CHARSET: u32 = 4;
