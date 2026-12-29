//! Symbol-dictionary bounds (T.88 7.4.2): synthetic Huffman-coded
//! dictionaries, built bit by bit, exercising the vendored decoder's
//! symbol-count and symbol-memory ceilings (vendor/hayro-jbig2/VENDORED).

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use crate::bilevel::BilevelSink;

/// MSB-first bit writer.
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    used: u8,
}

impl Bits {
    fn put(&mut self, value: u64, count: u8) {
        for i in (0..count).rev() {
            if self.used.is_multiple_of(8) {
                self.bytes.push(0);
                self.used = 0;
            }
            if (value >> i) & 1 == 1 {
                *self.bytes.last_mut().unwrap() |= 0x80 >> self.used;
            }
            self.used += 1;
        }
    }

    fn align(&mut self) {
        self.used = 0;
    }

    fn put_byte(&mut self, byte: u8) {
        self.align();
        self.bytes.push(byte);
        self.used = 8;
    }
}

/// Table B.1 code for `value` (T.88 Annex B).
fn b1(bits: &mut Bits, value: u32) {
    let v = u64::from(value);
    match value {
        0..=15 => bits.put(v, 5),
        16..=271 => bits.put(0b10 << 8 | (v - 16), 10),
        272..=65807 => bits.put(0b110 << 16 | (v - 272), 19),
        _ => {
            bits.put(0b111, 3);
            bits.put(v - 65808, 32);
        }
    }
}

/// Table B.2 code for a width delta in `0..=2`, or OOB.
fn b2(bits: &mut Bits, delta: Option<u8>) {
    match delta {
        Some(0) => bits.put(0b0, 1),
        Some(1) => bits.put(0b10, 2),
        Some(2) => bits.put(0b110, 3),
        Some(_) => panic!("not needed"),
        None => bits.put(0b11_1111, 6),
    }
}

/// Table B.4 code for a height delta in `76..`.
fn b4_large(bits: &mut Bits, delta: u32) {
    bits.put(0b11111, 5);
    bits.put(u64::from(delta - 76), 32);
}

/// A T.88 7.2 segment header plus body, page association 1.
fn segment(out: &mut Vec<u8>, number: u32, kind: u8, body: &[u8]) {
    out.extend_from_slice(&number.to_be_bytes());
    out.extend_from_slice(&[kind, 0, 1]);
    out.extend_from_slice(&u32::try_from(body.len()).unwrap().to_be_bytes());
    out.extend_from_slice(body);
}

/// An embedded stream: page information, then a Huffman symbol dictionary
/// (all standard tables) whose coded data is `data`.
fn stream(exported: u32, new: u32, data: &[u8]) -> Vec<u8> {
    let mut page = Vec::new();
    for v in [8u32, 8, 0, 0] {
        page.extend_from_slice(&v.to_be_bytes());
    }
    page.extend_from_slice(&[0, 0, 0]);
    let mut dict = vec![0x00, 0x01];
    dict.extend_from_slice(&exported.to_be_bytes());
    dict.extend_from_slice(&new.to_be_bytes());
    dict.extend_from_slice(data);
    let mut out = Vec::new();
    segment(&mut out, 0, 48, &page);
    segment(&mut out, 1, 0, &dict);
    segment(&mut out, 2, 49, &[]);
    out
}

/// `classes` height classes (heights 1, 2, ...) of `per_class` symbols of
/// width 1, each collective bitmap uncompressed, all symbols exported.
fn many_narrow_symbols(classes: u32, per_class: u32) -> Vec<u8> {
    let mut bits = Bits::default();
    for height in 1..=classes {
        bits.put(0b0, 1); // height delta 1 (Table B.4)
        b2(&mut bits, Some(1));
        for _ in 1..per_class {
            b2(&mut bits, Some(0));
        }
        b2(&mut bits, None);
        b1(&mut bits, 0); // BMSIZE 0: collective bitmap stored uncompressed
        for _ in 0..height * per_class.div_ceil(8) {
            bits.put_byte(0xAA);
        }
        bits.align();
    }
    let count = classes * per_class;
    b1(&mut bits, 0); // export run: none ...
    b1(&mut bits, count); // ... then all
    stream(count, count, &bits.bytes)
}

fn decode(stream: &[u8]) -> Result<(), String> {
    let image = hayro_jbig2::Image::new_embedded(stream, None).map_err(|e| e.to_string())?;
    let mut sink = BilevelSink::new(image.width(), image.height(), u64::MAX);
    image.decode(&mut sink).map_err(|e| e.to_string())
}

/// T.88 7.4.2.1.4/5 put no limit on a dictionary's symbol count; 70,000
/// conforming symbols decode. Catches the 0.3.0 cap of 65,535 coming back.
#[test]
fn a_dictionary_of_more_than_65535_symbols_decodes() {
    decode(&many_narrow_symbols(2, 35_000)).unwrap();
}

/// T.88 6.5.9 makes a height class's collective bitmap as wide as all its
/// symbols together; one class of 70,000 one-pixel symbols decodes. Catches
/// the 65,535-pixel bitmap width limit being applied to the collective bitmap.
#[test]
fn a_height_class_wider_than_65535_pixels_decodes() {
    decode(&many_narrow_symbols(1, 70_000)).unwrap();
}

/// A header claiming more than 2^20 symbols is refused before any table is
/// read. Catches the count ceiling being dropped.
#[test]
fn a_symbol_count_past_the_ceiling_is_refused() {
    let err = decode(&stream(1 << 20, (1 << 20) + 1, &[0; 64])).unwrap_err();
    assert!(err.contains("too many symbols"), "{err}");
}

/// 4096x32768 symbols take 2^22 words each, so the eighth passes the 2^25-word
/// ceiling and the dictionary is refused there, before its 36,864-wide
/// collective bitmap is allocated. Catches the memory ceiling being dropped.
#[test]
fn symbols_past_the_memory_ceiling_are_refused() {
    let mut bits = Bits::default();
    b4_large(&mut bits, 32_768);
    bits.put(0b11_1110, 6); // width delta 4,096 (Table B.2, 75..)
    bits.put(4_096 - 75, 32);
    for _ in 1..9 {
        b2(&mut bits, Some(0));
    }
    b2(&mut bits, None);
    let err = decode(&stream(9, 9, &bits.bytes)).unwrap_err();
    assert!(err.contains("too many symbols"), "{err}");
}
