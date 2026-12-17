//! CPython's _sre matcher in Rust: `rustpython-sre_engine` 0.6.0 (engine.rs,
//! string.rs; its lib.rs and constants.rs are folded in here), vendored so
//! that it can be fixed where it differs from CPython 3.13's
//! Modules/_sre/sre_lib.h. Changes from the crate:
//!
//! - MIN_UNTIL works on the repeat it belongs to (the crate took the last
//!   one pushed, which is an inner repeat when one is still in its tail), and
//!   restores the repeat's last position after trying one more item
//!   (CPython's LAST_PTR_PUSH/POP). Without that, `([\d_]*)*?\w[a-z]` on
//!   `"_ "` never ends and its context stack grows until memory runs out.
//! - MAX_UNTIL, when it goes straight to the tail, leaves the repeat count as
//!   it was (CPython only stores the new count when it tries another item).
//!   The crate kept the raised count after a failed tail, so a later attempt
//!   stopped one item early: `([^b]{,2}?){1,3}` on `"-"` gave group 1 (0, 1),
//!   CPython (1, 1).
//! - A negative assertion whose pattern matched drops the marks it saved
//!   (CPython's MARK_POP_DISCARD); the crate left them on the stack, so a
//!   later restore put back the wrong group spans.
//! - `\B` does not match in an empty string, as in 3.13 (the crate follows 3.14).
//! - Only `&str` subjects; plain constants instead of num_enum and bitflags,
//!   `Option` instead of the `optional` crate; std instead of core/alloc.
//!
//! Original licence (MIT):
//!
//! Copyright (c) 2025 RustPython Team
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy
//! of this software and associated documentation files (the "Software"), to deal
//! in the Software without restriction, including without limitation the rights
//! to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
//! copies of the Software, and to permit persons to whom the Software is
//! furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
//! AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
//! LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
//! SOFTWARE.

#![allow(dead_code, clippy::all)]

pub(crate) mod engine;
pub(crate) mod string;

pub(crate) use engine::{Request, SearchIter, State};
pub(crate) use string::{StrDrive, StringCursor};

/// SRE_MAGIC of the code this matcher runs: CPython 3.13's.
pub(crate) const SRE_MAGIC: usize = 20230612;

pub(crate) const MAXREPEAT: usize = u32::MAX as usize;
pub(crate) const MAXGROUPS: usize = MAXREPEAT / 2;

pub(crate) const SRE_INFO_PREFIX: u32 = 1;
pub(crate) const SRE_INFO_LITERAL: u32 = 2;
pub(crate) const SRE_INFO_CHARSET: u32 = 4;

/// A `#[repr(u32)]` enum and its `TryFrom<u32>`.
macro_rules! code_enum {
    ($name:ident { $($v:ident = $n:expr,)* }) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Copy, Clone, Debug, PartialEq, Eq)]
        #[repr(u32)]
        pub(crate) enum $name {
            $($v = $n,)*
        }

        impl TryFrom<u32> for $name {
            type Error = u32;
            fn try_from(n: u32) -> Result<Self, u32> {
                match n {
                    $($n => Ok($name::$v),)*
                    _ => Err(n),
                }
            }
        }
    };
}

code_enum!(SreOpcode {
    FAILURE = 0,
    SUCCESS = 1,
    ANY = 2,
    ANY_ALL = 3,
    ASSERT = 4,
    ASSERT_NOT = 5,
    AT = 6,
    BRANCH = 7,
    CATEGORY = 8,
    CHARSET = 9,
    BIGCHARSET = 10,
    GROUPREF = 11,
    GROUPREF_EXISTS = 12,
    IN = 13,
    INFO = 14,
    JUMP = 15,
    LITERAL = 16,
    MARK = 17,
    MAX_UNTIL = 18,
    MIN_UNTIL = 19,
    NOT_LITERAL = 20,
    NEGATE = 21,
    RANGE = 22,
    REPEAT = 23,
    REPEAT_ONE = 24,
    SUBPATTERN = 25,
    MIN_REPEAT_ONE = 26,
    ATOMIC_GROUP = 27,
    POSSESSIVE_REPEAT = 28,
    POSSESSIVE_REPEAT_ONE = 29,
    GROUPREF_IGNORE = 30,
    IN_IGNORE = 31,
    LITERAL_IGNORE = 32,
    NOT_LITERAL_IGNORE = 33,
    GROUPREF_LOC_IGNORE = 34,
    IN_LOC_IGNORE = 35,
    LITERAL_LOC_IGNORE = 36,
    NOT_LITERAL_LOC_IGNORE = 37,
    GROUPREF_UNI_IGNORE = 38,
    IN_UNI_IGNORE = 39,
    LITERAL_UNI_IGNORE = 40,
    NOT_LITERAL_UNI_IGNORE = 41,
    RANGE_UNI_IGNORE = 42,
});

code_enum!(SreAtCode {
    BEGINNING = 0,
    BEGINNING_LINE = 1,
    BEGINNING_STRING = 2,
    BOUNDARY = 3,
    NON_BOUNDARY = 4,
    END = 5,
    END_LINE = 6,
    END_STRING = 7,
    LOC_BOUNDARY = 8,
    LOC_NON_BOUNDARY = 9,
    UNI_BOUNDARY = 10,
    UNI_NON_BOUNDARY = 11,
});

code_enum!(SreCatCode {
    DIGIT = 0,
    NOT_DIGIT = 1,
    SPACE = 2,
    NOT_SPACE = 3,
    WORD = 4,
    NOT_WORD = 5,
    LINEBREAK = 6,
    NOT_LINEBREAK = 7,
    LOC_WORD = 8,
    LOC_NOT_WORD = 9,
    UNI_DIGIT = 10,
    UNI_NOT_DIGIT = 11,
    UNI_SPACE = 12,
    UNI_NOT_SPACE = 13,
    UNI_WORD = 14,
    UNI_NOT_WORD = 15,
    UNI_LINEBREAK = 16,
    UNI_NOT_LINEBREAK = 17,
});
