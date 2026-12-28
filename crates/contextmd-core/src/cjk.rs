//! CJK script predicates adapted from SilverBullet server-search.
//! Copyright 2022, Zef Hemel. SPDX-License-Identifier: MIT.
//! Source: silverbulletmd/silverbullet @ 1a4e3ad61b2ae696cdb33790a7282b5a30a5e63d,
//! server-search/src/fulltext/script.rs. MIT text retained in docs/contextmd/upstream-notices/SilverBullet-MIT.md.

/// Whether `c` belongs to Chinese, Japanese or Korean script: Han
/// ideographs, kana, Hangul, and the CJK iteration marks.
pub fn is_cjk(c: char) -> bool {
    matches!(
        c,
        '\u{1100}'..='\u{11FF}'
            | '\u{3005}'..='\u{3007}'
            | '\u{3040}'..='\u{309F}'
            | '\u{30A0}'..='\u{30FF}'
            | '\u{3130}'..='\u{318F}'
            | '\u{31F0}'..='\u{31FF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{A960}'..='\u{A97F}'
            | '\u{AC00}'..='\u{D7FF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{FF66}'..='\u{FF9F}'
            | '\u{20000}'..='\u{2FA1F}'
            | '\u{30000}'..='\u{3134F}'
    )
}

/// Whether `c` is a CJK letter or digit, not a CJK punctuation mark or
/// symbol (`・`, `゛`).
pub fn is_cjk_letter(c: char) -> bool {
    c.is_alphanumeric() && is_cjk(c)
}
