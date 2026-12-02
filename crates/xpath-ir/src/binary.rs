//! EXPath Binary 4.0 (the QT4 CG editor's draft of 22 October 2026), the
//! module the CL engine loads beside the qt4 corpus (cl
//! src/expath/binary.lisp, CALL-WITH-QT4-CORPUS's optional extensions):
//! its 33 functions, each the engine's BIN-<local> arm for arm (cl plan-0353
//! G2). The module is in a static context only where
//! [`crate::plan::StaticContext::expath_binary`] says so; its signatures are
//! the engine's own rows ([`crate::expath_binary_40`], emitted by
//! tools/emit-expath-binary.py), so the call door has converted every
//! argument before a body here runs. Citations name the module and its
//! section in words, as the engine's do.

use crate::expath_binary_40::BINARY_NS;
use std::rc::Rc;
use xdm::error::{XdmError, XdmResult};
use xdm::rt::{self, Item, Seq};
use xdm::tree::QName;
use xdm::value::{AtomicValue, Int, IntType};

/// BIN-ERROR: the module error CODE, a QName in the module's namespace
/// (EXPath Binary 4.0, 1.1: `as if the standard XPath function error() had
/// been called').
fn bin_error(code: &str, message: impl Into<String>) -> XdmError {
    debug_assert!(crate::expath_binary_40::ERROR_CODES.contains(&code));
    XdmError::named(QName::new(Some(BINARY_NS), Some("bin"), code), format!("bin:{code}: {}", message.into()))
}

fn type_error(message: impl Into<String>) -> XdmError {
    XdmError::new("XPTY0004", message.into())
}

/// OCTETS-OF: a binary argument's octets, None for the empty sequence.
fn octets(seq: &[Item<'_>]) -> XdmResult<Option<Rc<[u8]>>> {
    match seq {
        [] => Ok(None),
        [Item::Atomic(AtomicValue::Base64Binary(b) | AtomicValue::HexBinary(b))] => Ok(Some(b.clone())),
        _ => Err(type_error("not an xs:base64Binary or xs:hexBinary")),
    }
}

fn required_octets(seq: &[Item<'_>]) -> XdmResult<Rc<[u8]>> {
    octets(seq)?.ok_or_else(|| type_error("an empty sequence where an xs:base64Binary is required"))
}

fn binary<'d>(v: Vec<u8>) -> Seq<'d> {
    vec![Item::Atomic(AtomicValue::Base64Binary(v.into()))]
}

/// INTEGER-OF, as an i128 (an argument past it is out of every range).
fn integer(seq: &[Item<'_>]) -> XdmResult<Option<i128>> {
    match seq {
        [] => Ok(None),
        [Item::Atomic(AtomicValue::Integer(i) | AtomicValue::DerivedInteger(i, _))] => Ok(Some(i.to_i128().unwrap_or(if i.is_negative() { i128::MIN } else { i128::MAX }))),
        _ => Err(type_error("not an xs:integer")),
    }
}

fn string(seq: &[Item<'_>]) -> XdmResult<Option<String>> {
    match seq {
        [] => Ok(None),
        [Item::Atomic(a)] => Ok(Some(a.string_value())),
        _ => Err(type_error("not one xs:string")),
    }
}

/// OCTET-ORDER: true for least-significant-first (the enum's three
/// little-endian names); the default and the empty sequence big-endian.
fn little_endian(seq: Option<&[Item<'_>]>) -> XdmResult<bool> {
    Ok(matches!(seq.map(string).transpose()?.flatten().as_deref(), Some("least-significant-first" | "little-endian" | "LE")))
}

/// OCTET-OF: an octet argument 0-255, else 4.0's XPTY0004 (EXPath Binary
/// 4.0, 4.5).
fn octet(i: i128) -> XdmResult<u8> {
    u8::try_from(i).map_err(|_| type_error(format!("{i} is not an xs:unsignedByte")))
}

/// CHECK-RANGE: index-out-of-range for a negative offset, negative-size
/// for a negative size, index-out-of-range for an end beyond the data;
/// the end.
fn check_range(len: usize, offset: i128, size: Option<i128>) -> XdmResult<usize> {
    if offset < 0 {
        return Err(bin_error("index-out-of-range", format!("offset {offset} is negative")));
    }
    if let Some(s) = size {
        if s < 0 {
            return Err(bin_error("negative-size", format!("size {s} is negative")));
        }
    }
    let end = offset.saturating_add(size.unwrap_or(0));
    if offset > len as i128 || end > len as i128 {
        return Err(bin_error("index-out-of-range", format!("offset {offset}{} exceeds the {len} octets of the data", size.map(|s| format!(" + size {s}")).unwrap_or_default())));
    }
    Ok(if size.is_some() { end as usize } else { len })
}

// ---------------------------------------------------------------
// 4 Defining 'constants' and conversions (EXPath Binary 4.0, 4.1-4.7)

/// DIGITS-BINARY: the digits' bit string, BITS each, padded on the left to
/// whole octets; whitespace and underscores stripped first (4.0, PR 1753)
/// and an octal string losing up to two leading zero bits (4.3).
fn digits_binary<'d>(seq: &[Item<'_>], radix: u32, bits_per_digit: usize, what: &str) -> XdmResult<Seq<'d>> {
    let Some(s) = string(seq)? else { return Ok(Vec::new()) };
    let digits: String = s.chars().filter(|c| !matches!(c, '_' | ' ' | '\t' | '\r' | '\n')).collect();
    let mut value: Vec<u8> = Vec::new(); // big-endian bits of the number, one per element
    for c in digits.chars() {
        let d = c.is_ascii().then(|| c.to_digit(radix)).flatten().ok_or_else(|| bin_error("non-numeric-character", format!("{digits:?} is not a {what} string")))?;
        for k in (0..bits_per_digit).rev() {
            value.push(((d >> k) & 1) as u8);
        }
    }
    let mut bits = value.len();
    if radix == 8 {
        // OCTAL-40-BITS: at most two leading zero bits stripped
        let leading = value.iter().take_while(|b| **b == 0).count().min(bits);
        bits -= leading.min(2);
    }
    let width = bits.div_ceil(8) * 8;
    let tail = &value[value.len() - bits.min(value.len())..];
    let mut padded = vec![0u8; width - tail.len()];
    padded.extend_from_slice(tail);
    Ok(binary(padded.chunks(8).map(|c| c.iter().fold(0u8, |a, b| (a << 1) | b)).collect()))
}

// ---------------------------------------------------------------
// 6 Text decoding and encoding (EXPath Binary 4.0, 6.1-6.3)

/// BABEL-ENCODING-FOR-NAME's names this port decodes and encodes, as a
/// canonical name; None is bin:unknown-encoding's.
fn encoding_name(name: &str) -> Option<&'static str> {
    Some(match name.trim().to_ascii_lowercase().as_str() {
        "utf-8" => "UTF-8",
        "utf-16" => "UTF-16",
        "utf-16be" => "UTF-16BE",
        "utf-16le" => "UTF-16LE",
        "iso-8859-1" | "latin1" | "latin-1" => "ISO-8859-1",
        "us-ascii" | "ascii" | "iso-646" => "US-ASCII",
        _ => return None,
    })
}

fn known_encoding(name: &str) -> XdmResult<&'static str> {
    encoding_name(name).ok_or_else(|| bin_error("unknown-encoding", format!("{name:?} is not an encoding this processor supports")))
}

/// FN:INFER-OCTETS-ENCODING (EXPath Binary 4.0, 6.1's six rules): the
/// effective encoding's name and the start after a byte order mark.
fn infer(octets: &[u8], encoding: Option<&str>) -> XdmResult<(String, usize)> {
    if let Some(e) = encoding {
        known_encoding(e)?;
    }
    let e = encoding.map(str::to_uppercase);
    let is = |names: &[&str]| e.as_deref().is_none_or(|e| names.contains(&e));
    Ok(if is(&["UTF-8"]) && octets.starts_with(&[0xEF, 0xBB, 0xBF]) {
        ("UTF-8".into(), 3)
    } else if is(&["UTF-16", "UTF-16LE"]) && octets.starts_with(&[0xFF, 0xFE]) {
        ("UTF-16LE".into(), 2)
    } else if is(&["UTF-16", "UTF-16BE"]) && octets.starts_with(&[0xFE, 0xFF]) {
        ("UTF-16BE".into(), 2)
    } else if e.as_deref() == Some("UTF-16") {
        ("UTF-16BE".into(), 0)
    } else if let Some(original) = encoding {
        (original.to_string(), 0)
    } else {
        ("UTF-8".into(), 0)
    })
}

/// DECODE-OCTETS: any failure to decode is bin:conversion-error.
fn decode(octets: &[u8], name: &str) -> XdmResult<String> {
    let bad = || bin_error("conversion-error", format!("the octets are not well-formed {name}"));
    let utf16 = |be: bool| -> XdmResult<String> {
        if octets.len() % 2 != 0 {
            return Err(bad());
        }
        let units: Vec<u16> = octets.chunks(2).map(|c| if be { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) }).collect();
        String::from_utf16(&units).map_err(|_| bad())
    };
    match known_encoding(name)? {
        "UTF-8" => String::from_utf8(octets.to_vec()).map_err(|_| bad()),
        // babel's :UTF-16 reads a byte order mark, else big-endian
        "UTF-16" => match octets {
            [0xFF, 0xFE, rest @ ..] => decode(rest, "UTF-16LE"),
            [0xFE, 0xFF, rest @ ..] => decode(rest, "UTF-16BE"),
            _ => utf16(true),
        },
        "UTF-16BE" => utf16(true),
        "UTF-16LE" => utf16(false),
        "ISO-8859-1" => Ok(octets.iter().map(|b| *b as char).collect()),
        _ => {
            if octets.iter().any(|b| *b > 127) {
                return Err(bad());
            }
            Ok(octets.iter().map(|b| *b as char).collect())
        }
    }
}

/// BIN-ENCODE-STRING's encoder: UTF-16 big-endian with no byte order mark;
/// a character the encoding cannot represent is bin:conversion-error.
fn encode(s: &str, name: Option<&str>) -> XdmResult<Vec<u8>> {
    let enc = match name {
        None => "UTF-8",
        Some(n) => known_encoding(n)?,
    };
    let bad = || bin_error("conversion-error", format!("{s:?} cannot be encoded in {}", name.unwrap_or("utf-8")));
    Ok(match enc {
        "UTF-8" => s.as_bytes().to_vec(),
        "UTF-16" | "UTF-16BE" => s.encode_utf16().flat_map(u16::to_be_bytes).collect(),
        "UTF-16LE" => s.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        "ISO-8859-1" => s.chars().map(|c| u8::try_from(c as u32).map_err(|_| bad())).collect::<XdmResult<_>>()?,
        _ => s.chars().map(|c| if c.is_ascii() { Ok(c as u8) } else { Err(bad()) }).collect::<XdmResult<_>>()?,
    })
}

// ---------------------------------------------------------------
// 7 Packing and unpacking (EXPath Binary 4.0, 7.1-7.8)

fn ordered(mut v: Vec<u8>, little: bool) -> Vec<u8> {
    if little {
        v.reverse();
    }
    v
}

/// The double an argument promoted to xs:double holds.
fn double_of(seq: &[Item<'_>]) -> XdmResult<f64> {
    match seq {
        [Item::Atomic(AtomicValue::Double(x))] => Ok(*x),
        [Item::Atomic(AtomicValue::Float(x))] => Ok(*x as f64),
        [Item::Atomic(a)] => a.string_value().trim().parse::<f64>().map_err(|_| type_error("not an xs:double")),
        _ => Err(type_error("not one xs:double")),
    }
}

/// UNPACK-BITS: the unsigned integer SIZE octets from OFFSET denote.
fn unpack_bits(seq: &[Item<'_>], offset: &[Item<'_>], size: i128, order: Option<&[Item<'_>]>) -> XdmResult<Vec<u8>> {
    let little = little_endian(order)?;
    let data = required_octets(seq)?;
    let offset = integer(offset)?.unwrap_or(0);
    let end = check_range(data.len(), offset, Some(size))?;
    let mut v = data[offset as usize..end].to_vec();
    if little {
        v.reverse();
    }
    Ok(v)
}

fn big_endian_int(v: &[u8]) -> Int {
    v.iter().fold(Int::from(0), |n, b| n.mul(&Int::from(256)).add(&Int::from(*b as i64)))
}

// ---------------------------------------------------------------
// 8 Bitwise operations (EXPath Binary 4.0, 8.1-8.9)

/// The bit string of V shifted BY places, left when positive, keeping its
/// length; bits shifted out are gone (BIN-SHIFT), or come round (ROTATE).
fn shifted(v: &[u8], by: i128, rotate: bool) -> Vec<u8> {
    let bits = v.len() as i128 * 8;
    if bits == 0 {
        return Vec::new();
    }
    let bit = |i: i128| -> u8 { (v[(i / 8) as usize] >> (7 - (i % 8))) & 1 };
    let mut out = vec![0u8; v.len()];
    for i in 0..bits {
        let from = if rotate { (i + by).rem_euclid(bits) } else { i + by };
        if (0..bits).contains(&from) && bit(from) == 1 {
            out[(i / 8) as usize] |= 1 << (7 - (i % 8));
        }
    }
    out
}

/// BIT-INDEX: (octet, mask) of bit INDEX, numbered from the most
/// significant bit of the first octet; bin:index-out-of-range outside.
fn bit_index(len: usize, index: i128) -> XdmResult<(usize, u8)> {
    if !(0..len as i128 * 8).contains(&index) {
        return Err(bin_error("index-out-of-range", format!("bit {index} is outside the {} bits of the data", len * 8)));
    }
    Ok(((index / 8) as usize, 1 << (7 - (index % 8))))
}

fn bitwise<'d>(a: &[Item<'_>], b: &[Item<'_>], name: &str, op: fn(u8, u8) -> u8) -> XdmResult<Seq<'d>> {
    let (Some(x), Some(y)) = (octets(a)?, octets(b)?) else { return Ok(Vec::new()) };
    if x.len() != y.len() {
        return Err(bin_error("differing-length-arguments", format!("bin:{name} of {} and {} octets", x.len(), y.len())));
    }
    Ok(binary(x.iter().zip(y.iter()).map(|(p, q)| op(*p, *q)).collect()))
}

/// The function LOCAL of the module called with the converted arguments A.
pub fn call<'d>(local: &str, a: &[Seq<'d>]) -> XdmResult<Seq<'d>> {
    let arg = |i: usize| -> &[Item<'d>] { a.get(i).map(Vec::as_slice).unwrap_or(&[]) };
    let opt = |i: usize| -> Option<&[Item<'d>]> { a.get(i).map(Vec::as_slice).filter(|s| !s.is_empty()) };
    match local {
        "hex" => digits_binary(arg(0), 16, 4, "hexadecimal"),
        "bin" => digits_binary(arg(0), 2, 1, "binary"),
        "octal" => digits_binary(arg(0), 8, 3, "octal"),
        // 4.4: each octet an xs:unsignedByte — an item per octet, asked
        // for first (cl plan-0469, decision 751)
        "to-octets" => {
            let o = required_octets(arg(0))?;
            xdm::metered::ask(o.len().saturating_mul(crate::funcs::ITEM), "bin:to-octets")?;
            Ok(o.iter().map(|o| Item::Atomic(AtomicValue::DerivedInteger(Int::from(*o as i64), IntType::UnsignedByte))).collect())
        }
        "from-octets" => Ok(binary(arg(0).iter().map(|i| integer(std::slice::from_ref(i))?.ok_or_else(|| type_error("an empty octet")).and_then(octet)).collect::<XdmResult<_>>()?)),
        // 4.6: the base64 form with - and _, unpadded (RFC 4648 section 5)
        "to-base64url" => match octets(arg(0))? {
            None => Ok(Vec::new()),
            Some(b) => Ok(rt::string(AtomicValue::Base64Binary(b).string_value().replace('+', "-").replace('/', "_").trim_end_matches('=').to_string().as_str())),
        },
        "from-base64url" => {
            let Some(s) = string(arg(0))? else { return Ok(Vec::new()) };
            let t: String = s.chars().filter(|c| !matches!(c, ' ' | '\t' | '\r' | '\n')).collect();
            let t = t.trim_end_matches('=');
            let bad = || bin_error("conversion-error", format!("{s:?} is not a Base64url string"));
            if !t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(bad());
            }
            let padded = format!("{}{}", t.replace('-', "+").replace('_', "/"), "=".repeat((4 - t.len() % 4) % 4));
            match xdm::value::base64_decode(&padded) {
                Some(b) => Ok(binary(b)),
                None => Err(bad()),
            }
        }
        "length" => Ok(rt::integer(required_octets(arg(0))?.len() as i64)),
        "part" => {
            let Some(data) = octets(arg(0))? else { return Ok(Vec::new()) };
            let offset = integer(arg(1))?.unwrap_or(0);
            let end = check_range(data.len(), offset, opt(2).map(integer).transpose()?.flatten())?;
            Ok(binary(data[offset as usize..end].to_vec()))
        }
        "join" => {
            let mut v = Vec::new();
            for i in arg(0) {
                v.extend_from_slice(&required_octets(std::slice::from_ref(i))?);
            }
            Ok(binary(v))
        }
        "insert-before" => {
            let Some(data) = octets(arg(0))? else { return Ok(Vec::new()) };
            let offset = integer(arg(1))?.unwrap_or(0);
            check_range(data.len(), offset, None)?;
            match octets(arg(2))? {
                None => Ok(arg(0).to_vec()),
                Some(extra) => {
                    let mut v = data[..offset as usize].to_vec();
                    v.extend_from_slice(&extra);
                    v.extend_from_slice(&data[offset as usize..]);
                    Ok(binary(v))
                }
            }
        }
        "pad-left" | "pad-right" => {
            let Some(data) = octets(arg(0))? else { return Ok(Vec::new()) };
            let size = integer(arg(1))?.unwrap_or(0);
            if size < 0 {
                return Err(bin_error("negative-size", format!("size {size} is negative")));
            }
            let fill = match opt(2) {
                Some(o) => octet(integer(o)?.unwrap_or(0))?,
                None => 0,
            };
            let size = usize::try_from(size).map_err(|_| bin_error("negative-size", "size past this processor's memory"))?;
            // SIZE octets from an integer, and the result beside them,
            // asked for first (cl plan-0469, decision 751)
            xdm::metered::ask(size.saturating_add(data.len()).saturating_mul(2), if local == "pad-left" { "bin:pad-left" } else { "bin:pad-right" })?;
            let padding = vec![fill; size];
            Ok(binary(if local == "pad-left" { [padding, data.to_vec()].concat() } else { [data.to_vec(), padding].concat() }))
        }
        "find" => {
            let Some(data) = octets(arg(0))? else { return Ok(Vec::new()) };
            let offset = integer(arg(1))?.unwrap_or(0);
            let pattern = required_octets(arg(2))?;
            check_range(data.len(), offset, None)?;
            let offset = offset as usize;
            if pattern.is_empty() {
                return Ok(rt::integer(offset as i64));
            }
            Ok(data[offset..].windows(pattern.len()).position(|w| w == &pattern[..]).map(|p| rt::integer((offset + p) as i64)).unwrap_or_default())
        }
        "infer-encoding" => {
            let data = required_octets(arg(0))?;
            let (name, start) = infer(&data, opt(1).map(string).transpose()?.flatten().as_deref())?;
            let mut m = rt::XMap::default();
            m.put(AtomicValue::String(Rc::from("encoding"), xdm::value::StrType::Str), rt::string(&name));
            m.put(AtomicValue::String(Rc::from("offset"), xdm::value::StrType::Str), rt::integer(start as i64));
            Ok(vec![rt::map_item(m)])
        }
        // 6.2: the effective value bin:part's, its encoding and start
        // bin:infer-encoding's (DECODE-STRING-40)
        "decode-string" => {
            let Some(all) = octets(arg(0))? else { return Ok(Vec::new()) };
            let encoding = opt(1).map(string).transpose()?.flatten();
            let (offset, size) = (opt(2).map(integer).transpose()?.flatten(), opt(3).map(integer).transpose()?.flatten());
            let data: Vec<u8> = if offset.is_some() || size.is_some() {
                let start = offset.unwrap_or(0);
                let end = check_range(all.len(), start, size)?;
                all[start as usize..end].to_vec()
            } else {
                all.to_vec()
            };
            let (name, start) = infer(&data, encoding.as_deref())?;
            Ok(rt::string(&decode(&data[start..], &name)?))
        }
        "encode-string" => {
            let Some(s) = string(arg(0))? else { return Ok(Vec::new()) };
            Ok(binary(encode(&s, opt(1).map(string).transpose()?.flatten().as_deref())?))
        }
        // 7.3-7.5: IEEE 754, the one NaN the quiet 0x7ff8… / 0x7fc0…
        "pack-double" => {
            let x = double_of(arg(0))?;
            let bits = if x.is_nan() { 0x7FF8_0000_0000_0000 } else { x.to_bits() };
            Ok(binary(ordered(bits.to_be_bytes().to_vec(), little_endian(opt(1))?)))
        }
        "pack-float" => {
            let x = double_of(arg(0))? as f32;
            let bits = if x.is_nan() { 0x7FC0_0000 } else { x.to_bits() };
            Ok(binary(ordered(bits.to_be_bytes().to_vec(), little_endian(opt(1))?)))
        }
        "pack-integer" => {
            let little = little_endian(opt(2))?;
            let n = match arg(0) {
                [Item::Atomic(AtomicValue::Integer(i) | AtomicValue::DerivedInteger(i, _))] => i.clone(),
                _ => return Err(type_error("not an xs:integer")),
            };
            let size = integer(arg(1))?.unwrap_or(0);
            if size < 0 {
                return Err(bin_error("negative-size", format!("size {size} is negative")));
            }
            // the low SIZE octets of the two's complement
            let m = Int::from(256);
            let (mut q, mut v) = (n.clone(), Vec::new());
            for _ in 0..size {
                let (d, r) = q.div_floor(&m);
                v.push(r.to_i64().unwrap_or(0) as u8);
                q = d;
            }
            v.reverse();
            Ok(binary(ordered(v, little)))
        }
        "unpack-double" => {
            let v = unpack_bits(arg(0), arg(1), 8, opt(2))?;
            Ok(rt::double(f64::from_bits(u64::from_be_bytes(v.try_into().expect("8 octets")))))
        }
        "unpack-float" => {
            let v = unpack_bits(arg(0), arg(1), 4, opt(2))?;
            Ok(vec![Item::Atomic(AtomicValue::Float(f32::from_bits(u32::from_be_bytes(v.try_into().expect("4 octets")))))])
        }
        "unpack-integer" | "unpack-unsigned-integer" => {
            let size = integer(arg(2))?.unwrap_or(0);
            let v = unpack_bits(arg(0), arg(1), size, opt(3))?;
            let n = big_endian_int(&v);
            // 7.7: sign-extended
            if local == "unpack-integer" && v.first().is_some_and(|b| b & 0x80 != 0) {
                let modulus = (0..v.len()).fold(Int::from(1), |m, _| m.mul(&Int::from(256)));
                return Ok(rt::big_integer(n.sub(&modulus)));
            }
            Ok(rt::big_integer(n))
        }
        "or" => bitwise(arg(0), arg(1), "or", |x, y| x | y),
        "xor" => bitwise(arg(0), arg(1), "xor", |x, y| x ^ y),
        "and" => bitwise(arg(0), arg(1), "and", |x, y| x & y),
        "not" => Ok(octets(arg(0))?.map(|b| binary(b.iter().map(|o| !o).collect())).unwrap_or_default()),
        "shift" | "rotate" => {
            let Some(data) = octets(arg(0))? else { return Ok(Vec::new()) };
            let by = integer(arg(1))?.unwrap_or(0);
            Ok(binary(shifted(&data, by, local == "rotate")))
        }
        "is-bit-set" => {
            let Some(data) = octets(arg(0))? else { return Ok(Vec::new()) };
            let (o, mask) = bit_index(data.len(), integer(arg(1))?.unwrap_or(0))?;
            Ok(rt::boolean(data[o] & mask != 0))
        }
        "set-bits" => {
            let Some(data) = octets(arg(0))? else { return Ok(Vec::new()) };
            let on = matches!(arg(2), [Item::Atomic(AtomicValue::Boolean(true))]);
            let mut v = data.to_vec();
            for i in arg(1) {
                let (o, mask) = bit_index(v.len(), integer(std::slice::from_ref(i))?.unwrap_or(0))?;
                if on {
                    v[o] |= mask;
                } else {
                    v[o] &= !mask;
                }
            }
            Ok(binary(v))
        }
        "count-bits-set" => Ok(octets(arg(0))?.map(|b| rt::integer(b.iter().map(|o| o.count_ones() as i64).sum())).unwrap_or_default()),
        _ => Err(crate::plan::not_yet_error("missing function", format!("bin:{local}#{}", a.len()))),
    }
}
