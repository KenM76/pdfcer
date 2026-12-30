//! `decode` (fast inflater with fallback) against the `miniz_oxide`
//! reference, over clean and damaged zlib streams. Every case must agree
//! exactly: bytes, error kind and error text.

use super::super::{Bound, FilterError, never_cancelled};
use super::{decode, decode_miniz_only, decode_polled, decode_reference};
use crate::object::{Dict, Name, Object};
use flate2::{Compress, Compression, FlushCompress};

fn zlib(data: &[u8], level: u32) -> Vec<u8> {
    let mut c = Compress::new(Compression::new(level), true);
    let mut out = Vec::with_capacity(data.len() + data.len() / 8 + 1024);
    c.compress_vec(data, &mut out, FlushCompress::Finish)
        .unwrap();
    out
}

/// xorshift32, so the corpus is the same on every run.
struct Rng(u32);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        self.next() as usize % n
    }
}

/// Image-like bytes: runs with noise mixed in.
fn mixed(n: usize, rng: &mut Rng) -> Vec<u8> {
    (0..n)
        .map(|i| {
            let r = rng.next();
            if r.is_multiple_of(5) {
                (r >> 8) as u8
            } else {
                (i / 7) as u8
            }
        })
        .collect()
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

/// One stored (BTYPE 00) block, hand-framed.
fn stored(data: &[u8]) -> Vec<u8> {
    let n = u16::try_from(data.len()).unwrap();
    let mut z = vec![0x78, 0x01, 0x01];
    z.extend_from_slice(&n.to_le_bytes());
    z.extend_from_slice(&(!n).to_le_bytes());
    z.extend_from_slice(data);
    z.extend_from_slice(&adler32(data).to_be_bytes());
    z
}

fn parms(pairs: &[(&[u8], i64)]) -> Dict {
    let mut d = Dict::new();
    for (k, v) in pairs {
        d.insert(Name::from(*k), Object::Integer(*v));
    }
    d
}

/// Asserts both entry points agree on `z`: unbounded, and stopped at each
/// of a spread of lengths around `plain_len`.
fn agree(name: &str, z: &[u8], p: Option<&Dict>, plain_len: usize) -> bool {
    let chunk = super::super::CHUNK;
    let mut stops = vec![0, 1, plain_len / 2, plain_len, plain_len + 1];
    stops.extend([
        plain_len.saturating_sub(1),
        plain_len.saturating_sub(chunk + 1),
    ]);
    stops.extend([chunk, chunk + 1, plain_len + chunk, plain_len + chunk + 1]);
    agree_at(name, z, p, &stops)
}

/// [`agree`] with the stop lengths given.
fn agree_at(name: &str, z: &[u8], p: Option<&Dict>, stops: &[usize]) -> bool {
    let reference = decode_miniz_only(z, p);
    assert_eq!(decode(z, p), reference, "{name}");
    for &n in stops {
        let b = Bound::StopAt(n);
        assert_eq!(
            decode_polled(z, p, b, &never_cancelled),
            decode_reference(z, p, b, &never_cancelled),
            "{name} StopAt({n})"
        );
    }
    reference.is_ok()
}

fn clean_plains() -> Vec<Vec<u8>> {
    let mut rng = Rng(0x9E37_79B9);
    let mut v: Vec<Vec<u8>> = Vec::new();
    for n in [0, 1, 2, 5, 100, 4095, 65_535, 65_536, 65_537, 200_000] {
        v.push(vec![0u8; n]);
        v.push(mixed(n, &mut rng));
        v.push((0..n).map(|_| rng.next() as u8).collect());
        v.push(b"q 1 0 0 1 72 712 cm BT /F1 12 Tf (hello) Tj ET Q\n".repeat(n / 49 + 1));
    }
    v.push(mixed(1_000_000, &mut rng));
    v
}

#[test]
fn clean_streams_agree_at_every_level_and_block_type() {
    let mut clean = 0;
    for plain in clean_plains() {
        for level in [0, 1, 6, 9] {
            let z = zlib(&plain, level);
            let ok = agree(
                &format!("len {} level {level}", plain.len()),
                &z,
                None,
                plain.len(),
            );
            assert!(ok, "a stream pdfcer encoded must decode");
            assert_eq!(decode(&z, None).unwrap(), plain);
            clean += 1;
        }
    }
    // Hand-framed: stored, fixed-Huffman ("a"), and the empty stream.
    assert_eq!(
        decode(&stored(b"stored block"), None).unwrap(),
        b"stored block"
    );
    let fixed = [0x78, 0x9c, 0x4b, 0x04, 0x00, 0x00, 0x62, 0x00, 0x62];
    assert_eq!(decode(&fixed, None).unwrap(), b"a");
    let empty = [0x78, 0x9c, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01];
    assert_eq!(decode(&empty, None).unwrap(), b"");
    for z in [&stored(b"stored block")[..], &fixed, &empty] {
        assert!(agree("hand-framed", z, None, 12));
    }
    assert_eq!(clean, 164);
}

#[test]
fn framing_oddities_agree() {
    let plain = b"0 0 m 100 100 l S\n".repeat(40);
    let z = zlib(&plain, 6);
    let raw_deflate = z.get(2..z.len() - 4).unwrap().to_vec();
    let mut two = z.clone();
    two.extend_from_slice(&zlib(b"second member", 6));
    let mut junk = z.clone();
    junk.extend_from_slice(b"\r\nendstream junk");
    let mut gzip = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
    gzip.extend_from_slice(&raw_deflate);
    let mut dict_flag = z.clone();
    dict_flag[1] = 0xbb; // FDICT set, header check still valid
    let mut small_window = zlib(&mixed(100_000, &mut Rng(7)), 6);
    small_window[0] = 0x18; // declares a 512-byte window the data exceeds
    small_window[1] = 0x19;
    let cases: [(&str, &[u8]); 8] = [
        ("empty input", b""),
        ("raw deflate", &raw_deflate),
        ("two members", &two),
        ("trailing junk", &junk),
        ("gzip wrapper", &gzip),
        ("preset dictionary", &dict_flag),
        ("small window", &small_window),
        ("not zlib", b"this is not zlib data at all"),
    ];
    for (name, bytes) in cases {
        agree(name, bytes, None, plain.len());
    }
    for back in 1..=4 {
        let mut bad = z.clone();
        let at = bad.len() - back;
        bad[at] ^= 0x40;
        assert!(!agree("adler mismatch", &bad, None, plain.len()));
    }
}

#[test]
fn predictors_on_top_agree() {
    let mut rng = Rng(0xC0FF_EE01);
    // 33 rows of 1 tag + 24 bytes, tags cycling through all five PNG types.
    let png: Vec<u8> = (0..33 * 25)
        .map(|i| {
            if i % 25 == 0 {
                (i / 25 % 5) as u8
            } else {
                rng.next() as u8
            }
        })
        .collect();
    let tiff = mixed(24 * 33, &mut rng);
    let sets: [(&[u8], Dict); 6] = [
        (
            &png,
            parms(&[(b"Predictor", 15), (b"Columns", 8), (b"Colors", 3)]),
        ),
        (&png, parms(&[(b"Predictor", 12), (b"Columns", 24)])),
        (
            &tiff,
            parms(&[(b"Predictor", 2), (b"Columns", 8), (b"Colors", 3)]),
        ),
        (&png, parms(&[(b"Predictor", 12), (b"Columns", 7)])), // ragged
        (&png, parms(&[(b"Predictor", 99)])),                  // bad
        (&tiff, parms(&[(b"Predictor", 1)])),
    ];
    for (i, (plain, p)) in sets.iter().enumerate() {
        let z = zlib(plain, 6);
        agree(&format!("predictor set {i}"), &z, Some(p), plain.len());
        for cut in [0, 2, z.len() / 2, z.len() - 1] {
            agree(
                &format!("predictor set {i} cut {cut}"),
                z.get(..cut).unwrap(),
                Some(p),
                0,
            );
        }
    }
}

#[test]
fn every_single_bit_flip_of_small_streams_agrees() {
    let mut rng = Rng(0x0BAD_5EED);
    let text = b"BT /F1 12 Tf 72 712 Td (differential) Tj ET\n".repeat(6);
    let streams = [
        stored(b"a stored block, sixteen bytes and a few more"),
        vec![0x78, 0x9c, 0x4b, 0x04, 0x00, 0x00, 0x62, 0x00, 0x62],
        zlib(&text, 9),
        zlib(&mixed(600, &mut rng), 6),
        zlib(&mixed(600, &mut rng), 1),
    ];
    let (mut cases, mut accepted) = (0, 0);
    for z in &streams {
        for pos in 0..z.len() {
            for bit in 0..8 {
                let mut d = z.clone();
                d[pos] ^= 1 << bit;
                let name = format!("flip {pos}.{bit}");
                accepted += usize::from(agree_at(&name, &d, None, &[0, 300, 600]));
                cases += 1;
            }
        }
    }
    assert!(cases > 2000 && accepted < cases, "{accepted}/{cases}");
}

#[test]
fn damaged_replay_agrees() {
    damaged_replay(40_000, 500);
}

/// The replay at the size the inflaters were first compared at; minutes
/// in an unoptimised build, so run it with `--release -- --ignored`.
#[test]
#[ignore = "slow unoptimised"]
fn damaged_replay_full_size_agrees() {
    damaged_replay(300_000, 4000);
}

/// The damaged-stream replay: five streams, each cut, extended, bit-flipped
/// 400 times and smashed 60 times, then 200 garbage bodies behind a valid
/// header. 2,561 cases.
fn damaged_replay(plain_len: usize, text_lines: usize) {
    let mut rng = Rng(0x9E37_79B9);
    let plain = mixed(plain_len, &mut rng);
    let text = b"q 1 0 0 1 72 712 cm BT /F1 12 Tf (hello) Tj ET Q\n".repeat(text_lines);
    let streams = [
        zlib(&plain, 6),
        zlib(&plain, 1),
        zlib(&text, 9),
        zlib(plain.get(..5).unwrap(), 6),
        zlib(&plain, 0),
    ];
    let mut rng = Rng(0x1234_5678);
    let (mut cases, mut accepted) = (0, 0);
    let mut case = |name: String, d: &[u8]| {
        let reference = decode_miniz_only(d, None);
        accepted += usize::from(reference.is_ok());
        assert_eq!(decode(d, None), reference, "{name}");
        let b = Bound::StopAt(plain_len / 3);
        assert_eq!(
            decode_polled(d, None, b, &never_cancelled),
            decode_reference(d, None, b, &never_cancelled),
            "{name} bounded"
        );
        cases += 1;
    };
    for (si, z) in streams.iter().enumerate() {
        case(format!("s{si} clean"), z);
        let n = z.len();
        for cut in [0, 1, 2, 3, 5, n / 3, n / 2, n - 5, n - 4, n - 1] {
            case(format!("s{si} cut{cut}"), z.get(..cut).unwrap());
        }
        let mut tail = z.clone();
        tail.extend_from_slice(b"\r\nendstream junk");
        case(format!("s{si} trailing"), &tail);
        for k in 0..400 {
            let mut d = z.clone();
            let pos = rng.below(n);
            let bit = rng.next() % 8;
            d[pos] ^= 1 << bit;
            case(format!("s{si} flip{k}@{pos}.{bit}"), &d);
        }
        for k in 0..60 {
            let mut d = z.clone();
            let pos = rng.below(n);
            let len = rng.below(64).min(n - pos);
            for b in d.get_mut(pos..pos + len).unwrap() {
                *b = rng.next() as u8;
            }
            case(format!("s{si} smash{k}@{pos}+{len}"), &d);
        }
    }
    for k in 0..200 {
        let n = 2 + rng.below(200);
        let mut d: Vec<u8> = (0..n).map(|_| rng.next() as u8).collect();
        d[0] = 0x78;
        d[1] = 0x9c;
        case(format!("garbage{k}"), &d);
    }
    case("not-zlib".into(), b"this is not zlib data at all");
    assert_eq!(cases, 2561);
    assert!(accepted > 5, "the replay must include streams that decode");
}

#[test]
fn cancel_poll_is_honoured_by_both_paths() {
    let z = zlib(&vec![7u8; 400_000], 6);
    let polls = std::cell::Cell::new(0);
    let after_two = || {
        polls.set(polls.get() + 1);
        polls.get() > 2
    };
    assert_eq!(
        decode_polled(&z, None, Bound::Ceiling, &after_two),
        Err(FilterError::Cancelled)
    );
}

#[cfg(feature = "fast-inflate")]
mod fast_path {
    use super::super::fast::{Outcome, inflate};
    use super::*;
    use crate::filters::CHUNK;

    fn clean(z: &[u8], bound: Bound) -> Option<Vec<u8>> {
        match inflate(z, bound, &never_cancelled) {
            Outcome::Clean(v) => Some(v),
            _ => None,
        }
    }

    #[test]
    fn a_clean_stream_is_taken_from_the_fast_inflater() {
        let plain = mixed(300_000, &mut Rng(3));
        let z = zlib(&plain, 6);
        assert_eq!(clean(&z, Bound::Ceiling).as_deref(), Some(&plain[..]));
        // Stopped short of the end: clean only while the end marker is
        // within one chunk of the stop.
        let near = plain.len() - CHUNK / 2;
        assert_eq!(clean(&z, Bound::StopAt(near)).as_deref(), plain.get(..near));
        assert_eq!(
            clean(&z, Bound::StopAt(plain.len())).as_deref(),
            Some(&plain[..])
        );
        assert_eq!(
            clean(&z, Bound::StopAt(usize::MAX)).as_deref(),
            Some(&plain[..])
        );
        assert!(clean(&z, Bound::StopAt(1000)).is_none());
    }

    #[test]
    fn anything_else_is_left_to_the_reference_inflater() {
        let plain = mixed(300_000, &mut Rng(3));
        let z = zlib(&plain, 6);
        let mut bad_sum = z.clone();
        *bad_sum.last_mut().unwrap() ^= 1;
        for (name, d) in [
            ("truncated", z.get(..z.len() - 1).unwrap()),
            ("adler", &bad_sum),
            ("empty", b""),
            ("garbage", b"this is not zlib data at all"),
        ] {
            assert!(clean(d, Bound::Ceiling).is_none(), "{name}");
            assert!(clean(d, Bound::StopAt(plain.len())).is_none(), "{name}");
        }
        // A bad checksum past a stop the reference path never reads up to:
        // the reference accepts the prefix, and so must `decode_polled`.
        let b = Bound::StopAt(1000);
        assert_eq!(
            decode_polled(&bad_sum, None, b, &never_cancelled).as_deref(),
            Ok(plain.get(..1000).unwrap())
        );
    }

    #[test]
    fn output_past_the_ceiling_is_not_clean() {
        let z = zlib(&vec![0u8; crate::filters::MAX_DECODED_LEN + 1], 6);
        assert!(clean(&z, Bound::Ceiling).is_none());
        assert_eq!(decode(&z, None), Err(FilterError::OutputTooLarge));
    }
}
