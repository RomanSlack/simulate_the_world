//! Minimal JSON for `stw.event/1`: a strict parser and an RFC 8785 (JCS)
//! serializer for the integer-only subset the schema allows.
//!
//! Why not `serde_json`: the schema forbids floating-point numbers anywhere
//! and forbids JSON numbers outside the IEEE-754 safe-integer range
//! (|n| <= 2^53 - 1), because JavaScript and Python tooling would round them.
//! A general parser turns `1.0` or `1e3` into a float silently; this one
//! rejects them at the lexer with a position, which is what the acceptance
//! test asks for. It also rejects duplicate object keys and lone surrogates
//! (I-JSON, RFC 7493, which RFC 8785 requires).
//!
//! Canonical form (RFC 8785 restricted to integers): no whitespace; object
//! members sorted by the UTF-16 code units of their names; integers in plain
//! decimal (ES6 `Number.prototype.toString` gives exactly that for safe
//! integers); strings with the minimal JSON escapes (`\"`, `\\`, `\b`, `\f`,
//! `\n`, `\r`, `\t`, other controls as `\u00xx` lowercase), everything else
//! literal UTF-8.

use std::collections::BTreeMap;
use std::fmt;

/// Largest integer every JSON consumer reads exactly (2^53 - 1).
pub const MAX_SAFE: i64 = (1 << 53) - 1;

pub type Map = BTreeMap<String, Value>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Null,
    Bool(bool),
    /// Always within `-MAX_SAFE..=MAX_SAFE`.
    Int(i64),
    Str(String),
    Arr(Vec<Value>),
    Obj(Map),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsonError {
    pub pos: usize,
    pub msg: String,
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "JSON error at byte {}: {}", self.pos, self.msg)
    }
}

impl std::error::Error for JsonError {}

pub fn parse(s: &str) -> Result<Value, JsonError> {
    let mut p = Parser { b: s.as_bytes(), i: 0 };
    p.ws();
    let v = p.value(0)?;
    p.ws();
    if p.i != p.b.len() {
        return Err(p.err("trailing characters after the JSON value"));
    }
    Ok(v)
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

const MAX_DEPTH: usize = 64;

impl Parser<'_> {
    fn err(&self, msg: impl Into<String>) -> JsonError {
        JsonError { pos: self.i, msg: msg.into() }
    }
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }
    fn lit(&mut self, word: &str, v: Value) -> Result<Value, JsonError> {
        if self.b[self.i..].starts_with(word.as_bytes()) {
            self.i += word.len();
            Ok(v)
        } else {
            Err(self.err("invalid literal"))
        }
    }
    fn value(&mut self, depth: usize) -> Result<Value, JsonError> {
        if depth > MAX_DEPTH {
            return Err(self.err("nesting deeper than 64"));
        }
        match self.peek() {
            None => Err(self.err("unexpected end of input")),
            Some(b'n') => self.lit("null", Value::Null),
            Some(b't') => self.lit("true", Value::Bool(true)),
            Some(b'f') => self.lit("false", Value::Bool(false)),
            Some(b'"') => Ok(Value::Str(self.string()?)),
            Some(b'[') => {
                self.i += 1;
                let mut a = Vec::new();
                self.ws();
                if self.peek() == Some(b']') {
                    self.i += 1;
                    return Ok(Value::Arr(a));
                }
                loop {
                    self.ws();
                    a.push(self.value(depth + 1)?);
                    self.ws();
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(Value::Arr(a));
                        }
                        _ => return Err(self.err("expected ',' or ']'")),
                    }
                }
            }
            Some(b'{') => {
                self.i += 1;
                let mut m = Map::new();
                self.ws();
                if self.peek() == Some(b'}') {
                    self.i += 1;
                    return Ok(Value::Obj(m));
                }
                loop {
                    self.ws();
                    if self.peek() != Some(b'"') {
                        return Err(self.err("expected a member name"));
                    }
                    let at = self.i;
                    let k = self.string()?;
                    self.ws();
                    if self.peek() != Some(b':') {
                        return Err(self.err("expected ':'"));
                    }
                    self.i += 1;
                    self.ws();
                    let v = self.value(depth + 1)?;
                    if m.insert(k.clone(), v).is_some() {
                        return Err(JsonError { pos: at, msg: format!("duplicate member name {k:?}") });
                    }
                    self.ws();
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(Value::Obj(m));
                        }
                        _ => return Err(self.err("expected ',' or '}'")),
                    }
                }
            }
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(_) => Err(self.err("unexpected character")),
        }
    }
    fn number(&mut self) -> Result<Value, JsonError> {
        let start = self.i;
        let neg = self.peek() == Some(b'-');
        if neg {
            self.i += 1;
        }
        let d0 = self.i;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.i += 1;
        }
        let digits = &self.b[d0..self.i];
        if digits.is_empty() {
            return Err(self.err("expected digits"));
        }
        if matches!(self.peek(), Some(b'.' | b'e' | b'E')) {
            return Err(JsonError {
                pos: start,
                msg: "floating-point number: stw.event/1 allows integers only (use integer mm/um, binary angles or Q16)".into(),
            });
        }
        if digits.len() > 1 && digits[0] == b'0' {
            return Err(JsonError { pos: start, msg: "leading zero in number".into() });
        }
        if neg && digits == b"0" {
            return Err(JsonError { pos: start, msg: "-0 is not an integer value; write 0".into() });
        }
        let mut v: i64 = 0;
        for &d in digits {
            v = match v.checked_mul(10).and_then(|v| v.checked_add((d - b'0') as i64)) {
                Some(v) if v <= MAX_SAFE => v,
                _ => {
                    return Err(JsonError {
                        pos: start,
                        msg: "integer outside +-(2^53 - 1) written as a JSON number: write u64/i64 as a decimal string".into(),
                    });
                }
            };
        }
        Ok(Value::Int(if neg { -v } else { v }))
    }
    fn hex4(&mut self) -> Result<u32, JsonError> {
        if self.i + 4 > self.b.len() {
            return Err(self.err("short \\u escape"));
        }
        let s = std::str::from_utf8(&self.b[self.i..self.i + 4]).map_err(|_| self.err("bad \\u escape"))?;
        let v = u32::from_str_radix(s, 16).map_err(|_| self.err("bad \\u escape"))?;
        self.i += 4;
        Ok(v)
    }
    fn string(&mut self) -> Result<String, JsonError> {
        self.i += 1; // opening quote
        let mut out = String::new();
        loop {
            let start = self.i;
            while let Some(c) = self.peek() {
                if c == b'"' || c == b'\\' || c < 0x20 {
                    break;
                }
                self.i += 1;
            }
            // The input is a &str, so any run of non-special bytes is valid UTF-8.
            out.push_str(std::str::from_utf8(&self.b[start..self.i]).map_err(|_| self.err("invalid UTF-8"))?);
            match self.peek() {
                None => return Err(self.err("unterminated string")),
                Some(b'"') => {
                    self.i += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.i += 1;
                    let e = self.peek().ok_or_else(|| self.err("unterminated escape"))?;
                    self.i += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hi = self.hex4()?;
                            let cp = if (0xd800..0xdc00).contains(&hi) {
                                if !self.b[self.i..].starts_with(b"\\u") {
                                    return Err(self.err("lone high surrogate"));
                                }
                                self.i += 2;
                                let lo = self.hex4()?;
                                if !(0xdc00..0xe000).contains(&lo) {
                                    return Err(self.err("invalid low surrogate"));
                                }
                                0x10000 + ((hi - 0xd800) << 10) + (lo - 0xdc00)
                            } else if (0xdc00..0xe000).contains(&hi) {
                                return Err(self.err("lone low surrogate"));
                            } else {
                                hi
                            };
                            out.push(char::from_u32(cp).ok_or_else(|| self.err("invalid code point"))?);
                        }
                        _ => return Err(self.err("invalid escape")),
                    }
                }
                Some(_) => return Err(self.err("raw control character in string")),
            }
        }
    }
}

/// RFC 8785 canonical serialization.
pub fn canonical(v: &Value) -> String {
    let mut s = String::new();
    write_canonical(v, &mut s);
    s
}

pub fn write_canonical(v: &Value, out: &mut String) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(n) => {
            debug_assert!(n.unsigned_abs() <= MAX_SAFE as u64);
            out.push_str(&n.to_string());
        }
        Value::Str(s) => write_str(s, out),
        Value::Arr(a) => {
            out.push('[');
            for (k, x) in a.iter().enumerate() {
                if k > 0 {
                    out.push(',');
                }
                write_canonical(x, out);
            }
            out.push(']');
        }
        Value::Obj(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            // BTreeMap orders by UTF-8 bytes; JCS orders by UTF-16 code units.
            // They differ only between U+E000..U+FFFF and supplementary planes.
            keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
            out.push('{');
            for (k, key) in keys.into_iter().enumerate() {
                if k > 0 {
                    out.push(',');
                }
                write_str(key, out);
                out.push(':');
                write_canonical(&m[key], out);
            }
            out.push('}');
        }
    }
}

fn write_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

// ------------------------------------------------------------- helpers

impl Value {
    pub fn as_obj(&self) -> Option<&Map> {
        match self {
            Value::Obj(m) => Some(m),
            _ => None,
        }
    }
    pub fn as_arr(&self) -> Option<&[Value]> {
        match self {
            Value::Arr(a) => Some(a),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::Int(n) => Some(*n),
            _ => None,
        }
    }
    pub fn str(s: impl Into<String>) -> Value {
        Value::Str(s.into())
    }
}

/// A canonical decimal string for a 64-bit integer: "0" or an optional '-'
/// followed by a nonzero digit and digits. Rejects "+1", "01", "-0", " 1".
pub fn parse_dec_i64(s: &str) -> Option<i64> {
    let digits = s.strip_prefix('-').unwrap_or(s);
    let neg = digits.len() != s.len();
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if (digits.len() > 1 && digits.starts_with('0')) || (neg && digits == "0") {
        return None;
    }
    s.parse().ok()
}

pub fn parse_dec_u64(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|c| c.is_ascii_digit()) || (s.len() > 1 && s.starts_with('0')) {
        return None;
    }
    s.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_floats_and_unsafe_integers() {
        for bad in ["1.0", "1e3", "1E3", "[0.5]", "{\"a\":-2.5}", "-0", "01", "9007199254740992", "-9007199254740992"] {
            assert!(parse(bad).is_err(), "{bad} should be rejected");
        }
        assert_eq!(parse("9007199254740991").unwrap(), Value::Int(MAX_SAFE));
        assert_eq!(parse("-9007199254740991").unwrap(), Value::Int(-MAX_SAFE));
        let e = parse("{\"x\": 3.25}").unwrap_err();
        assert!(e.msg.contains("floating-point"), "{e}");
        let e = parse("{\"x\": 18446744073709551615}").unwrap_err();
        assert!(e.msg.contains("decimal string"), "{e}");
    }

    #[test]
    fn rejects_duplicates_and_lone_surrogates() {
        assert!(parse("{\"a\":1,\"a\":2}").is_err());
        assert!(parse("\"\\ud800\"").is_err());
        assert!(parse("\"\\udc00\"").is_err());
        assert_eq!(parse("\"\\ud83c\\udf32\"").unwrap(), Value::str("\u{1f332}"));
    }

    #[test]
    fn canonical_sorts_by_utf16_and_escapes_minimally() {
        // U+1F332 (UTF-16 D83C DF32) sorts before U+FB01 in UTF-16, after it in UTF-8 bytes.
        let v = parse("{\"\u{1f332}\":1,\"\u{fb01}\":2,\"b\":[true,null,\"\\u0001\\n\\/\"],\"a\":{}}").unwrap();
        assert_eq!(canonical(&v), "{\"a\":{},\"b\":[true,null,\"\\u0001\\n/\"],\"\u{1f332}\":1,\"\u{fb01}\":2}");
    }

    #[test]
    fn decimal_strings_are_canonical() {
        assert_eq!(parse_dec_i64("-1893456000000000"), Some(-1_893_456_000_000_000));
        assert_eq!(parse_dec_u64("18446744073709551615"), Some(u64::MAX));
        for bad in ["", "-", "+1", "01", "-0", " 1", "1 ", "18446744073709551616"] {
            assert_eq!(parse_dec_u64(bad), None, "{bad}");
        }
        assert_eq!(parse_dec_i64("-0"), None);
    }
}
