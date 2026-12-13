//! Bounded reader for the chunk stream and export tables used by level files.
//! Only the terrain and placement sections are exposed to the converter.
use std::io::{self, Error, ErrorKind, Read};

/// Maximum size of either the input file or its decompressed body.
pub const LIMIT: usize = 32 * 1024 * 1024;

/// Keep binary format diagnostics distinct from filesystem failures.
pub fn invalid(reason: impl Into<String>) -> Error {
    Error::new(ErrorKind::InvalidData, reason.into())
}

/// Read an exact byte array without advancing past the end of a chunk.
fn take<const N: usize>(data: &mut &[u8]) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    data.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// Expand literals and overlapping backreferences, including references into
/// previous chunks. The low bit of each flag word describes the first token.
fn expand(mut input: &[u8], out: &mut Vec<u8>, end: usize) -> io::Result<()> {
    while !input.is_empty() {
        let flags = u16::from_le_bytes(take(&mut input)?);
        if input.is_empty() {
            return Err(invalid("empty token group"));
        }
        for bit in 0..16 {
            if input.is_empty() {
                break;
            }
            if flags & (1 << bit) == 0 {
                if out.len() >= end {
                    return Err(invalid("literal exceeds chunk"));
                }
                out.push(take::<1>(&mut input)?[0]);
            } else {
                let [hi, lo] = take(&mut input)?;
                let len = usize::from(hi & 15) + 1;
                let distance = (usize::from(hi & 0xf0) << 4) | usize::from(lo);
                if distance == 0 || distance > out.len() || len > end - out.len() {
                    return Err(invalid("invalid chunk reference"));
                }
                for _ in 0..len {
                    out.push(out[out.len() - distance]);
                }
            }
        }
    }
    if out.len() != end {
        return Err(invalid("incomplete chunk"));
    }
    Ok(())
}

/// Decode the big-endian body size followed by little-endian chunk lengths.
pub fn unpack(mut file: &[u8]) -> io::Result<Vec<u8>> {
    let _header = take::<8>(&mut file)?;
    let size = u32::from_be_bytes(take(&mut file)?) as usize;
    let _relocations = take::<4>(&mut file)?;
    if !(4..=LIMIT).contains(&size) {
        return Err(invalid("invalid container size"));
    }
    let mut body = Vec::with_capacity(size);
    while body.len() < size {
        let plain = u32::from_le_bytes(take(&mut file)?) as usize;
        let packed = u32::from_le_bytes(take(&mut file)?) as usize;
        if plain == 0 || plain > size - body.len() || packed == 0 || packed > file.len() {
            return Err(invalid("invalid chunk lengths"));
        }
        let (chunk, rest) = file.split_at(packed);
        file = rest;
        let end = body.len() + plain;
        if plain == packed {
            body.extend_from_slice(chunk);
        } else {
            expand(chunk, &mut body, end)?;
        }
    }
    Ok(body)
}

/// A little-endian word at an absolute position in the bounded body.
fn word(bytes: &[u8], pos: usize) -> io::Result<usize> {
    let part = bytes
        .get(pos..)
        .and_then(|b| b.first_chunk::<4>())
        .ok_or_else(|| invalid("truncated word"))?;
    Ok(u32::from_le_bytes(*part) as usize)
}

/// The first export of a named section. All pointers in its payload are absolute.
pub struct Section<'a> {
    pub start: usize,
    end: usize,
    body: &'a [u8],
}

impl<'a> Section<'a> {
    /// Find a section and bound its first export by the next data pointer.
    pub fn find(body: &'a [u8], tag: &[u8; 4]) -> io::Result<Option<Self>> {
        let dir = word(body, 0)?;
        let mut lists = vec![];
        let mut cursor = dir;
        loop {
            let item = body
                .get(cursor..)
                .and_then(|s| s.first_chunk::<8>())
                .ok_or_else(|| invalid("truncated directory"))?;
            let at = word(item, 4)?;
            if at == 0 {
                break;
            }
            if at < 4 || at > dir || lists.len() >= 1024 {
                return Err(invalid("invalid export table"));
            }
            lists.push((&item[..4], at));
            cursor += 8;
        }
        let Some(&(_, first)) = lists.first() else {
            return Err(invalid("empty directory"));
        };
        let mut start = None;
        let mut end = first;
        for (i, &(name, at)) in lists.iter().enumerate() {
            let next = lists.get(i + 1).map_or(dir, |&(_, pos)| pos);
            if next < at || !(next - at).is_multiple_of(4) {
                return Err(invalid("misaligned export table"));
            }
            if name == tag && next > at {
                let offset = word(body, at)?;
                if offset == 0 {
                    continue;
                }
                if offset < 4 || offset >= first || start.is_some() {
                    return Err(invalid("invalid section pointer"));
                }
                start = Some(offset);
            }
        }
        let Some(start) = start else { return Ok(None) };
        for pos in (first..dir).step_by(4) {
            let address = word(body, pos)?;
            if address > start {
                end = end.min(address);
            }
        }
        Ok(Some(Self { start, end, body }))
    }

    /// Reject pointers into a different section before reading data.
    pub fn bytes(&self, pos: usize, len: usize) -> io::Result<&'a [u8]> {
        if pos < self.start || pos > self.end || len > self.end - pos {
            return Err(invalid("pointer outside export"));
        }
        Ok(&self.body[pos..pos + len])
    }

    /// Read a section-local field, including absolute pointers.
    pub fn word(&self, pos: usize) -> io::Result<usize> {
        word(self.bytes(pos, 4)?, 0)
    }
}
