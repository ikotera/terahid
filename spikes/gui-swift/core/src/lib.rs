//! Swift から呼ぶ Rust コアの最小の例（C ABI）。S1 のコアの代わりに、版と文字列のあいまい一致だけを出す。
#![allow(unsafe_code)] // C ABI の境界で生ポインタを扱うため

use std::ffi::{CStr, c_char};

/// 版の文字列（NUL 終端の静的な文字列）。
#[unsafe(no_mangle)]
pub extern "C" fn terahid_core_version() -> *const c_char {
    c"0.2.0 (S0 spike core)".as_ptr()
}

/// 最小のあいまい一致の得点（query の文字が candidate に順に現れるか）。現れなければ -1。
///
/// # Safety
/// `query`・`candidate` は NUL 終端の有効な UTF-8 文字列、または NULL。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn terahid_core_fuzzy_score(query: *const c_char, candidate: *const c_char) -> i32 {
    if query.is_null() || candidate.is_null() {
        return -1;
    }
    let (Ok(q), Ok(c)) = (unsafe { CStr::from_ptr(query) }.to_str(), unsafe { CStr::from_ptr(candidate) }.to_str()) else {
        return -1;
    };
    let c = c.to_lowercase();
    let mut it = c.chars();
    let mut score = 0;
    for qc in q.to_lowercase().chars() {
        match it.position(|x| x == qc) {
            Some(p) => score += p as i32,
            None => return -1,
        }
    }
    score
}
