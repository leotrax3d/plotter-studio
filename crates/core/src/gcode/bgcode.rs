//! Binärer G-Code (`.bgcode`) nach Prusas Spezifikation in `libbgcode`.
//!
//! Der Text bleibt Zeichen für Zeichen erhalten, er wird nur verpackt. Geprüft wird
//! immer der Text, und [`pack`] liest das Ergebnis zur Kontrolle wieder aus.

use crate::gcode::emit::{ascii, format_duration};
use crate::gcode::thumb::Thumb;
use std::fmt::Write as _;

const MAGIC: &[u8; 4] = b"GCDE";
const VERSION: u32 = 1;
const CRC32: u16 = 1;

const FILE_METADATA: u16 = 0;
const GCODE: u16 = 1;
const SLICER_METADATA: u16 = 2;
const PRINTER_METADATA: u16 = 3;
const PRINT_METADATA: u16 = 4;
const THUMBNAIL: u16 = 5;

const PLAIN: u16 = 0;
/// Heatshrink, Fenster 12 Bit, Länge 4 Bit
const HEATSHRINK_12_4: u16 = 3;
const WINDOW_BITS: u32 = 12;
const LENGTH_BITS: u32 = 4;

/// So viel Text steckt höchstens in einem Block, wie bei PrusaSlicer.
const BLOCK: usize = 65536;

/// Verpackt fertigen G-Code. `None`, wenn das Auslesen nicht denselben Text ergibt.
pub fn pack(gcode: &str, seconds: f64, date: &str, thumbs: &[Thumb]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(gcode.len() / 2);
    out.extend(MAGIC);
    out.extend(VERSION.to_le_bytes());
    out.extend(CRC32.to_le_bytes());

    let producer = format!("Plotter-Studio {}", env!("CARGO_PKG_VERSION"));
    let time = format_duration(seconds);
    let time = ("estimated printing time (normal mode)", time.as_str());
    let date = ascii(date);
    let meta = [
        (
            FILE_METADATA,
            vec![("Producer", producer.as_str()), ("Produced on", &date)],
        ),
        (PRINTER_METADATA, vec![("printer_model", "COREONE"), time]),
        (PRINT_METADATA, vec![time]),
        (SLICER_METADATA, vec![("printer_model", "COREONE")]),
    ];
    for (kind, pairs) in meta {
        let mut text = String::new();
        for (k, v) in pairs {
            let _ = writeln!(text, "{k}={v}");
        }
        block(&mut out, kind, PLAIN, &[0], text.as_bytes(), text.len())?;
        if kind == PRINTER_METADATA {
            for t in thumbs {
                // Format 2 ist QOI, das einzige, das die Firmware anzeigt.
                let params = [2, t.width, t.height];
                block(&mut out, THUMBNAIL, PLAIN, &params, &t.qoi, t.qoi.len())?;
            }
        }
    }
    let mut rest = gcode.as_bytes();
    while !rest.is_empty() {
        let mut n = rest.len().min(BLOCK);
        if n < rest.len() {
            // Möglichst nach einer ganzen Zeile trennen.
            n = rest[..n]
                .iter()
                .rposition(|&b| b == b'\n')
                .map_or(n, |i| i + 1);
        }
        let (now, later) = rest.split_at(n);
        block(&mut out, GCODE, HEATSHRINK_12_4, &[0], &compress(now), n)?;
        rest = later;
    }
    (unpack(&out)? == gcode.as_bytes()).then_some(out)
}

fn block(
    out: &mut Vec<u8>,
    kind: u16,
    compression: u16,
    params: &[u16],
    data: &[u8],
    size: usize,
) -> Option<()> {
    let start = out.len();
    out.extend(kind.to_le_bytes());
    out.extend(compression.to_le_bytes());
    out.extend(u32::try_from(size).ok()?.to_le_bytes());
    if compression != PLAIN {
        out.extend(u32::try_from(data.len()).ok()?.to_le_bytes());
    }
    // Bei Metadaten und G-Code nur die Kodierung: 0 heißt INI und Klartext.
    out.extend(params.iter().flat_map(|p| p.to_le_bytes()));
    out.extend(data);
    let sum = crc32(&out[start..]);
    out.extend(sum.to_le_bytes());
    Some(())
}

/// Liest den G-Code wieder aus. `None` bei jeder Unstimmigkeit.
pub fn unpack(file: &[u8]) -> Option<Vec<u8>> {
    let mut r = file;
    let good = take(&mut r, 4)? == MAGIC && u32_le(&mut r)? == VERSION && u16_le(&mut r)? == CRC32;
    if !good {
        return None;
    }
    let mut out = Vec::new();
    while !r.is_empty() {
        let start = r;
        let kind = u16_le(&mut r)?;
        let compression = u16_le(&mut r)?;
        let size = u32_le(&mut r)? as usize;
        let stored = match compression {
            PLAIN => size,
            _ => u32_le(&mut r)? as usize,
        };
        let params = take(&mut r, if kind == THUMBNAIL { 6 } else { 2 })?;
        let data = take(&mut r, stored)?;
        let covered = &start[..start.len() - r.len()];
        if u32_le(&mut r)? != crc32(covered) {
            return None;
        }
        if kind != GCODE {
            continue;
        }
        if params != [0, 0] {
            return None;
        }
        let before = out.len();
        match compression {
            PLAIN => out.extend(data),
            HEATSHRINK_12_4 => decompress(data, size, &mut out)?,
            _ => return None,
        }
        if out.len() - before != size {
            return None;
        }
    }
    Some(out)
}

fn take<'a>(r: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (a, b) = r.split_at_checked(n)?;
    *r = b;
    Some(a)
}

fn u16_le(r: &mut &[u8]) -> Option<u16> {
    Some(u16::from_le_bytes(take(r, 2)?.try_into().ok()?))
}

fn u32_le(r: &mut &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(take(r, 4)?.try_into().ok()?))
}

fn crc32(data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut t = [0; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 == 1 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
                k += 1;
            }
            t[i] = c;
            i += 1;
        }
        t
    };
    !data.iter().fold(!0, |c, &b| {
        TABLE[((c ^ u32::from(b)) & 255) as usize] ^ (c >> 8)
    })
}

struct Bits {
    out: Vec<u8>,
    hold: u32,
    n: u32,
}

impl Bits {
    /// Höchstes Bit zuerst
    fn put(&mut self, v: u32, bits: u32) {
        self.hold = self.hold << bits | v;
        self.n += bits;
        while self.n >= 8 {
            self.n -= 8;
            self.out.push((self.hold >> self.n) as u8);
        }
    }
}

/// Heatshrink: 1 und ein Byte, oder 0, Abstand − 1 und Länge − 1.
fn compress(data: &[u8]) -> Vec<u8> {
    const NONE: usize = usize::MAX;
    /// Ab hier ist ein Verweis kürzer als die Zeichen selbst.
    const LEAST: usize = 3;
    /// So viele frühere Stellen werden verglichen.
    const TRIES: usize = 64;
    let longest = 1 << LENGTH_BITS;
    let window = (1 << WINDOW_BITS) - 1;
    let key = |i: usize| {
        let k = u32::from_le_bytes([data[i], data[i + 1], data[i + 2], 0]);
        (k.wrapping_mul(0x9E37_79B1) >> 18) as usize
    };
    let mut last = vec![NONE; 1 << 14];
    let mut before = vec![NONE; data.len()];
    let mut bits = Bits {
        out: Vec::with_capacity(data.len() / 2),
        hold: 0,
        n: 0,
    };
    let mut i = 0;
    while i < data.len() {
        let most = longest.min(data.len() - i);
        let (mut best, mut distance) = (0, 0);
        if most >= LEAST {
            let mut at = last[key(i)];
            for _ in 0..TRIES {
                if at == NONE || i - at > window || best == most {
                    break;
                }
                let same = (0..most).take_while(|&k| data[at + k] == data[i + k]);
                let n = same.count();
                if n > best {
                    (best, distance) = (n, i - at);
                }
                at = before[at];
            }
        }
        let n = if best >= LEAST {
            bits.put(0, 1);
            bits.put(distance as u32 - 1, WINDOW_BITS);
            bits.put(best as u32 - 1, LENGTH_BITS);
            best
        } else {
            bits.put(1, 1);
            bits.put(u32::from(data[i]), 8);
            1
        };
        for j in i..i + n {
            if j + LEAST <= data.len() {
                let slot = &mut last[key(j)];
                before[j] = *slot;
                *slot = j;
            }
        }
        i += n;
    }
    if bits.n > 0 {
        bits.put(0, 8 - bits.n);
    }
    bits.out
}

fn decompress(data: &[u8], size: usize, out: &mut Vec<u8>) -> Option<()> {
    let mut at = 0;
    let mut get = |n: u32| {
        let mut v = 0;
        for _ in 0..n {
            let byte = *data.get(at / 8)?;
            v = v << 1 | usize::from(byte >> (7 - at % 8) & 1);
            at += 1;
        }
        Some(v)
    };
    let start = out.len();
    while out.len() - start < size {
        if get(1)? == 1 {
            out.push(get(8)? as u8);
        } else {
            let distance = get(WINDOW_BITS)? + 1;
            let n = get(LENGTH_BITS)? + 1;
            for _ in 0..n {
                let from = out.len().checked_sub(distance).filter(|&f| f >= start)?;
                out.push(out[from]);
            }
        }
    }
    // Danach darf nur noch aufgefüllt sein.
    (data.len() * 8 - at < 8).then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(lines: usize) -> String {
        let mut s = String::from("M862.3 P \"COREONE\"\nM104 S0\nG28\n");
        for i in 0..lines {
            let a = i as f64 * 0.37;
            let (x, y) = (120.0 + 80.0 * a.sin(), 130.0 + 60.0 * (a * 1.3).cos());
            let _ = writeln!(s, "G1 X{x:.3} Y{y:.3} F2400");
        }
        s
    }

    #[test]
    fn pruefsumme() {
        // Prüfwert aus der Definition von CRC-32
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn hin_und_zurueck() {
        let long = sample(9000);
        for text in ["", "G", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n", &long] {
            let file = pack(text, 75.0, "2025-01-02", &[]).unwrap();
            assert_eq!(unpack(&file).unwrap(), text.as_bytes());
        }
        let file = pack(&long, 75.0, "", &[]).unwrap();
        assert!(
            file.len() * 10 < long.len() * 7,
            "{} {}",
            file.len(),
            long.len()
        );
    }

    #[test]
    fn beschaedigte_datei_faellt_auf() {
        let file = pack(&sample(300), 75.0, "", &[]).unwrap();
        for i in (0..file.len()).step_by(7) {
            let mut bad = file.clone();
            bad[i] ^= 0x10;
            assert!(unpack(&bad).is_none(), "Byte {i}");
        }
        for n in (1..file.len()).step_by(11) {
            let cut = unpack(&file[..n]);
            assert!(cut.is_none_or(|c| c.len() < 300), "{n}");
        }
    }
}
