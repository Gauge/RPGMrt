//! Locate cells in the original source. Writing escapes only the edited
//! spans, which keeps unedited quoting and even mixed line endings intact.

use anyhow::{bail, ensure, Context, Result};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Quotes {
    Doubled,
    Extern,
}

pub(super) struct Cell {
    pub value: String,
    pub span: Range<usize>,
    pub quoted: bool,
    // Decoded byte boundary -> original byte boundary.
    offsets: Vec<usize>,
}

impl Cell {
    pub fn raw(&self, range: Range<usize>) -> Range<usize> {
        self.offsets[range.start]..self.offsets[range.end]
    }
}

pub(super) fn parse(source: &str, quotes: Quotes) -> Result<Vec<Vec<Cell>>> {
    if quotes == Quotes::Extern {
        return parse_extern(source);
    }
    let bytes = source.as_bytes();
    let mut at = usize::from(source.starts_with('\u{feff}')) * '\u{feff}'.len_utf8();
    let mut rows = Vec::new();
    let mut row = Vec::new();
    while at < bytes.len() || !row.is_empty() {
        let start = at;
        let quoted = bytes.get(at) == Some(&b'"');
        at += usize::from(quoted);
        let mut value = Vec::new();
        let mut offsets = vec![at];
        loop {
            match bytes.get(at).copied() {
                Some(b'"') if quoted => {
                    let doubled = bytes.get(at + 1) == Some(&b'"');
                    if doubled {
                        value.push(b'"');
                        at += 2;
                        offsets.push(at);
                        continue;
                    }
                    at += 1;
                    break;
                }
                Some(b',' | b'\r' | b'\n') if !quoted => break,
                Some(b'"') => bail!("quote inside an unquoted cell at byte {at}"),
                None if !quoted => break,
                None => bail!("unclosed quoted cell at byte {start}"),
                _ => {}
            }
            value.push(bytes[at]);
            at += 1;
            offsets.push(at);
        }
        row.push(Cell {
            value: String::from_utf8(value)?,
            span: start..at,
            quoted,
            offsets,
        });
        match bytes.get(at) {
            Some(b',') => {
                at += 1;
                continue;
            }
            Some(b'\r') => {
                ensure!(bytes.get(at + 1) == Some(&b'\n'), "bare CR at byte {at}");
                at += 2;
            }
            Some(b'\n') => at += 1,
            None => {}
            _ => bail!("unexpected data after a cell at byte {at}"),
        }
        rows.push(std::mem::take(&mut row));
    }
    Ok(rows)
}

// CsvImportor jumps across pairs of quotes at any position, then getToken
// strips the first and last character only when the token begins with a
// quote. A quote inside dialogue can temporarily end a quoted region.
fn parse_extern(source: &str) -> Result<Vec<Vec<Cell>>> {
    let bytes = source.as_bytes();
    let mut start = usize::from(source.starts_with('\u{feff}')) * '\u{feff}'.len_utf8();
    let mut at = start;
    let mut rows = Vec::new();
    let mut row = Vec::new();
    while at < bytes.len() {
        match bytes[at] {
            b'"' => {
                let close = source[at + 1..]
                    .find('"')
                    .with_context(|| format!("unmatched ExternMessage quote at byte {at}"))?
                    + at
                    + 1;
                ensure!(
                    bytes[close - 1] != b'\\',
                    "ambiguous ExternMessage quote at byte {close}"
                );
                at = close + 1;
            }
            b',' => {
                row.push(extern_cell(source, start..at)?);
                at += 1;
                start = at;
            }
            b'\n' => {
                let end = at - usize::from(at > start && bytes[at - 1] == b'\r');
                row.push(extern_cell(source, start..end)?);
                rows.push(std::mem::take(&mut row));
                at += 1;
                start = at;
            }
            _ => at += 1,
        }
    }
    if start != at || !row.is_empty() {
        row.push(extern_cell(source, start..at)?);
        rows.push(row);
    }
    Ok(rows)
}

fn extern_cell(source: &str, span: Range<usize>) -> Result<Cell> {
    let raw = &source[span.clone()];
    let quoted = raw.starts_with('"');
    let start = span.start + usize::from(quoted);
    let end = if quoted {
        let last = raw.chars().next_back().context("empty quoted cell")?;
        ensure!(
            last.len_utf16() == 1,
            "quoted token ends inside a UTF-16 pair"
        );
        span.end - last.len_utf8()
    } else {
        span.end
    };
    ensure!(start <= end, "incomplete quoted cell");
    Ok(Cell {
        value: source[start..end].to_owned(),
        offsets: (start..=end).collect(),
        quoted,
        span,
    })
}

pub(super) enum Encoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    Ascii,
    ShiftJis(Vec<usize>),
}

impl Encoding {
    pub fn decode(bytes: &[u8], charset: &str) -> Result<(Self, String)> {
        if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
            let little = bytes.starts_with(&[0xff, 0xfe]);
            let (pairs, remainder) = bytes.as_chunks::<2>();
            ensure!(remainder.is_empty(), "odd-length UTF-16 data");
            let units: Vec<_> = pairs
                .iter()
                .map(|&pair| {
                    if little {
                        u16::from_le_bytes(pair)
                    } else {
                        u16::from_be_bytes(pair)
                    }
                })
                .collect();
            return Ok((
                if little { Self::Utf16Le } else { Self::Utf16Be },
                String::from_utf16(&units)?,
            ));
        }
        if bytes.starts_with(b"\xef\xbb\xbf")
            || charset.eq_ignore_ascii_case("utf-8")
            || charset.eq_ignore_ascii_case("utf8")
        {
            return Ok((Self::Utf8, std::str::from_utf8(bytes)?.to_owned()));
        }
        if matches!(
            charset.to_ascii_lowercase().as_str(),
            "shift_jis" | "shift-jis" | "sjis" | "windows-31j" | "ms932" | "x-sjis"
        ) {
            let (source, offsets) = super::shift_jis::decode(bytes)?;
            return Ok((Self::ShiftJis(offsets), source));
        }
        ensure!(
            bytes.is_ascii() && charset.eq_ignore_ascii_case("us-ascii"),
            "unsupported or invalid CSV encoding {charset}"
        );
        Ok((Self::Ascii, std::str::from_utf8(bytes)?.to_owned()))
    }

    /// The name a decoder in the game's runtime knows this encoding by.
    pub fn charset(&self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Utf16Le => "utf-16le",
            Self::Utf16Be => "utf-16be",
            Self::Ascii => "us-ascii",
            Self::ShiftJis(_) => "shift_jis",
        }
    }

    /// The original file's byte offset of a boundary in the decoded text.
    pub fn byte_offset(&self, source: &str, at: usize) -> usize {
        match self {
            Self::Utf8 | Self::Ascii => at,
            Self::Utf16Le | Self::Utf16Be => source[..at].encode_utf16().count() * 2,
            Self::ShiftJis(offsets) => offsets[at],
        }
    }

    pub fn encode(&self, text: &str) -> Result<Vec<u8>> {
        match self {
            Self::Ascii => {
                ensure!(
                    text.is_ascii(),
                    "translation requires a different CSV encoding"
                );
                Ok(text.as_bytes().to_vec())
            }
            Self::ShiftJis(_) => super::shift_jis::encode(text),
            Self::Utf8 => Ok(text.as_bytes().to_vec()),
            Self::Utf16Le => Ok(text.encode_utf16().flat_map(u16::to_le_bytes).collect()),
            Self::Utf16Be => Ok(text.encode_utf16().flat_map(u16::to_be_bytes).collect()),
        }
    }
}

pub(super) fn text_lines(source: &str) -> Vec<Vec<Cell>> {
    source
        .trim_start_matches('\u{feff}')
        .lines()
        .map(|line| {
            vec![Cell {
                value: line.to_owned(),
                span: 0..0,
                quoted: false,
                offsets: Vec::new(),
            }]
        })
        .collect()
}

pub(super) fn patch(
    source: &str,
    bytes: &[u8],
    encoding: &Encoding,
    edits: Vec<(Range<usize>, String)>,
) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut from = 0;
    for (range, replacement) in edits {
        unchanged(source, bytes, encoding, &mut out, from..range.start)?;
        out.extend(encoding.encode(&replacement)?);
        from = range.end;
    }
    unchanged(source, bytes, encoding, &mut out, from..source.len())?;
    Ok(out)
}

fn unchanged(
    source: &str,
    bytes: &[u8],
    encoding: &Encoding,
    out: &mut Vec<u8>,
    span: Range<usize>,
) -> Result<()> {
    if let Encoding::ShiftJis(offsets) = encoding {
        out.extend_from_slice(&bytes[offsets[span.start]..offsets[span.end]]);
    } else {
        out.extend(encoding.encode(&source[span])?);
    }
    Ok(())
}
