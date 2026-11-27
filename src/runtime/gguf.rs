//! Bounded reader for the metadata header of a user-supplied GGUF file.
//!
//! Only the key/value header and tensor shapes are read; tensor data is never
//! touched, so a multi-gigabyte file is inspected in well under a second. Every
//! length is checked against a limit before anything is allocated, because the
//! file comes from the user and may be truncated, hostile or not a GGUF at all.

use anyhow::{bail, ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

const MAGIC: &[u8; 4] = b"GGUF";
// Real chat templates measured at about 19 KB (Gemma 4); 16 MiB leaves room
// for any plausible string while refusing a length field that is garbage.
const MAX_STRING: u64 = 16 << 20;
const MAX_KEYS: u64 = 1 << 16;
// Gemma 4 carries 514,906 merges, the largest array measured.
const MAX_ARRAY: u64 = 1 << 26;
const MAX_TENSORS: u64 = 1 << 20;
const MAX_DIMS: u32 = 8;

/// How the chat template lets a caller switch reasoning off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThinkingSwitch {
    /// `chat_template_kwargs.enable_thinking` is read by the template.
    Template,
    /// The template emits reasoning tags; a zero thinking budget closes them.
    Tags,
    /// No reasoning control was found in the template.
    None,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Tokenizer {
    pub model: String,
    #[serde(default)]
    pub pre: Option<String>,
    pub tokens: u64,
    /// SHA-256 over every token string, each prefixed with its length.
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GgufInfo {
    pub version: u32,
    pub architecture: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub basename: Option<String>,
    #[serde(default)]
    pub size_label: Option<String>,
    /// Sum of all tensor element counts: independent of the quantization.
    pub parameters: u64,
    #[serde(default)]
    pub context_length: Option<u64>,
    #[serde(default)]
    pub tokenizer: Option<Tokenizer>,
    pub chat_template: bool,
    pub thinking: ThinkingSwitch,
}

impl GgufInfo {
    /// A human label: the GGUF name, else its base name.
    pub fn label(&self) -> Option<&str> {
        [&self.name, &self.basename]
            .into_iter()
            .flatten()
            .map(|name| name.trim())
            .find(|name| !name.is_empty())
    }
}

pub fn read(path: &Path) -> Result<GgufInfo> {
    let file = File::open(path).with_context(|| format!("Could not open {}", path.display()))?;
    read_from(BufReader::with_capacity(1 << 20, file))
        .with_context(|| format!("Could not read {} as a GGUF model", path.display()))
}

struct Reader<R> {
    inner: R,
}

impl<R: Read> Reader<R> {
    fn bytes<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut buffer = [0; N];
        self.inner
            .read_exact(&mut buffer)
            .context("the file ends inside its header")?;
        Ok(buffer)
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.bytes()?))
    }

    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.bytes()?))
    }

    fn string(&mut self) -> Result<String> {
        let length = self.u64()?;
        ensure!(
            length <= MAX_STRING,
            "a header string is {length} bytes long"
        );
        let mut buffer = vec![0; length as usize];
        self.inner
            .read_exact(&mut buffer)
            .context("the file ends inside a header string")?;
        // Token tables may hold byte-fallback pieces that are not UTF-8.
        Ok(String::from_utf8(buffer)
            .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned()))
    }

    fn skip(&mut self, bytes: u64) -> Result<()> {
        let copied = std::io::copy(&mut (&mut self.inner).take(bytes), &mut std::io::sink())?;
        ensure!(copied == bytes, "the file ends inside its header");
        Ok(())
    }
}

#[derive(Debug)]
enum Value {
    Unsigned(u64),
    Text(String),
    Other,
}

fn fixed_size(kind: u32) -> Option<u64> {
    Some(match kind {
        0 | 1 | 7 => 1,
        2 | 3 => 2,
        4..=6 => 4,
        10..=12 => 8,
        _ => return None,
    })
}

fn value<R: Read>(reader: &mut Reader<R>, kind: u32) -> Result<Value> {
    Ok(match kind {
        0 => Value::Unsigned(u64::from(reader.bytes::<1>()?[0])),
        2 => Value::Unsigned(u64::from(u16::from_le_bytes(reader.bytes()?))),
        4 => Value::Unsigned(u64::from(reader.u32()?)),
        10 => Value::Unsigned(reader.u64()?),
        // Signed integers appear for counts in some converters.
        5 => Value::Unsigned(u64::try_from(i32::from_le_bytes(reader.bytes()?)).unwrap_or(0)),
        11 => Value::Unsigned(u64::try_from(i64::from_le_bytes(reader.bytes()?)).unwrap_or(0)),
        8 => Value::Text(reader.string()?),
        9 => bail!("nested arrays are handled by the caller"),
        kind => {
            let size = fixed_size(kind).with_context(|| format!("unknown value type {kind}"))?;
            reader.skip(size)?;
            Value::Other
        }
    })
}

fn read_from(inner: impl Read) -> Result<GgufInfo> {
    let mut reader = Reader { inner };
    let magic: [u8; 4] = reader
        .bytes()
        .context("the file is too short to be a GGUF model")?;
    ensure!(
        &magic == MAGIC,
        "this is not a GGUF file. RPGMrt runs models in GGUF format with llama.cpp"
    );
    let version = reader.u32()?;
    ensure!(
        matches!(version, 2 | 3),
        "GGUF version {version} is not supported (versions 2 and 3 are)"
    );
    let tensors = reader.u64()?;
    let keys = reader.u64()?;
    ensure!(
        tensors <= MAX_TENSORS && keys <= MAX_KEYS,
        "the header declares {tensors} tensors and {keys} metadata keys"
    );

    let mut text = std::collections::HashMap::new();
    let mut numbers = std::collections::HashMap::new();
    let mut token_hash = None;
    for _ in 0..keys {
        let key = reader.string()?;
        let kind = reader.u32()?;
        if kind != 9 {
            match value(&mut reader, kind)? {
                Value::Text(value) => {
                    text.insert(key, value);
                }
                Value::Unsigned(value) => {
                    numbers.insert(key, value);
                }
                Value::Other => {}
            }
            continue;
        }
        let element = reader.u32()?;
        let count = reader.u64()?;
        ensure!(count <= MAX_ARRAY, "array {key} has {count} elements");
        if element == 8 {
            let mut hash = (key == "tokenizer.ggml.tokens").then(Sha256::new);
            for _ in 0..count {
                let item = reader.string()?;
                if let Some(hash) = &mut hash {
                    hash.update((item.len() as u64).to_le_bytes());
                    hash.update(item.as_bytes());
                }
            }
            if let Some(hash) = hash {
                token_hash = Some((count, format!("{:x}", hash.finalize())));
            }
        } else {
            let size =
                fixed_size(element).with_context(|| format!("array {key} has type {element}"))?;
            reader.skip(count * size)?;
        }
    }

    let mut parameters: u64 = 0;
    for _ in 0..tensors {
        let _name = reader.string()?;
        let dims = reader.u32()?;
        ensure!(
            (1..=MAX_DIMS).contains(&dims),
            "a tensor has {dims} dimensions"
        );
        let mut elements: u64 = 1;
        for _ in 0..dims {
            elements = elements
                .checked_mul(reader.u64()?)
                .context("a tensor shape overflows")?;
        }
        let _kind = reader.u32()?;
        let _offset = reader.u64()?;
        parameters = parameters
            .checked_add(elements)
            .context("the parameter count overflows")?;
    }

    let architecture = text
        .remove("general.architecture")
        .filter(|value| !value.trim().is_empty())
        .context("the GGUF header has no general.architecture")?;
    let template = text.remove("tokenizer.chat_template");
    let thinking = match &template {
        Some(template) if template.contains("enable_thinking") => ThinkingSwitch::Template,
        Some(template) if template.contains("<think>") => ThinkingSwitch::Tags,
        _ => ThinkingSwitch::None,
    };
    let tokenizer = match (text.remove("tokenizer.ggml.model"), token_hash) {
        (Some(model), Some((tokens, sha256))) => Some(Tokenizer {
            model,
            pre: text.remove("tokenizer.ggml.pre"),
            tokens,
            sha256,
        }),
        _ => None,
    };
    Ok(GgufInfo {
        version,
        context_length: numbers
            .get(&format!("{architecture}.context_length"))
            .copied(),
        architecture,
        name: text.remove("general.name"),
        basename: text.remove("general.basename"),
        size_label: text.remove("general.size_label"),
        parameters,
        tokenizer,
        chat_template: template.is_some(),
        thinking,
    })
}

/// Writes a small valid GGUF header for tests. Tensor data is omitted, which
/// the reader never needs.
#[cfg(test)]
pub(crate) fn synthetic(
    architecture: &str,
    name: &str,
    tokens: &[&str],
    template: &str,
    shapes: &[&[u64]],
) -> Vec<u8> {
    fn string(out: &mut Vec<u8>, text: &str) {
        out.extend((text.len() as u64).to_le_bytes());
        out.extend(text.as_bytes());
    }
    fn text_key(out: &mut Vec<u8>, key: &str, value: &str) {
        string(out, key);
        out.extend(8u32.to_le_bytes());
        string(out, value);
    }
    let mut out = Vec::new();
    out.extend(MAGIC);
    out.extend(3u32.to_le_bytes());
    out.extend((shapes.len() as u64).to_le_bytes());
    out.extend(7u64.to_le_bytes());
    text_key(&mut out, "general.architecture", architecture);
    text_key(&mut out, "general.name", name);
    string(&mut out, &format!("{architecture}.context_length"));
    out.extend(4u32.to_le_bytes());
    out.extend(32768u32.to_le_bytes());
    text_key(&mut out, "tokenizer.ggml.model", "gpt2");
    string(&mut out, "tokenizer.ggml.tokens");
    out.extend(9u32.to_le_bytes());
    out.extend(8u32.to_le_bytes());
    out.extend((tokens.len() as u64).to_le_bytes());
    for token in tokens {
        string(&mut out, token);
    }
    string(&mut out, "tokenizer.ggml.scores");
    out.extend(9u32.to_le_bytes());
    out.extend(6u32.to_le_bytes());
    out.extend((tokens.len() as u64).to_le_bytes());
    out.extend(std::iter::repeat_n(0u8, tokens.len() * 4));
    text_key(&mut out, "tokenizer.chat_template", template);
    for (index, shape) in shapes.iter().enumerate() {
        string(&mut out, &format!("blk.{index}.weight"));
        out.extend((shape.len() as u32).to_le_bytes());
        for dim in *shape {
            out.extend(dim.to_le_bytes());
        }
        out.extend(12u32.to_le_bytes());
        out.extend(0u64.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_identity_tokenizer_parameters_and_thinking_switch() {
        let bytes = synthetic(
            "qwen35",
            "Example-2B",
            &["a", "b", "<think>"],
            "{% if enable_thinking %}<think>{% endif %}",
            &[&[4, 8], &[16]],
        );
        let info = read_from(bytes.as_slice()).unwrap();
        assert_eq!(info.architecture, "qwen35");
        assert_eq!(info.label(), Some("Example-2B"));
        assert_eq!(info.parameters, 48);
        assert_eq!(info.context_length, Some(32768));
        assert_eq!(info.thinking, ThinkingSwitch::Template);
        let tokenizer = info.tokenizer.unwrap();
        assert_eq!((tokenizer.model.as_str(), tokenizer.tokens), ("gpt2", 3));
        let other = read_from(synthetic("qwen35", "x", &["a", "c", "<think>"], "", &[]).as_slice())
            .unwrap();
        assert_ne!(other.tokenizer.unwrap().sha256, tokenizer.sha256);
        assert_eq!(other.thinking, ThinkingSwitch::None);
        let tags = read_from(synthetic("x", "x", &["a"], "<think>", &[]).as_slice()).unwrap();
        assert_eq!(tags.thinking, ThinkingSwitch::Tags);
    }

    #[test]
    fn refuses_other_formats_truncation_and_absurd_lengths() {
        let error = read_from(&b"PK\x03\x04 not a model"[..]).unwrap_err();
        assert!(format!("{error:#}").contains("not a GGUF file"));
        let bytes = synthetic("llama", "x", &["a"], "", &[&[2, 2]]);
        for cut in [3, 10, 40, bytes.len() - 1] {
            assert!(read_from(&bytes[..cut]).is_err(), "cut at {cut}");
        }
        let mut huge = Vec::from(&MAGIC[..]);
        huge.extend(3u32.to_le_bytes());
        huge.extend(0u64.to_le_bytes());
        huge.extend(1u64.to_le_bytes());
        huge.extend(u64::MAX.to_le_bytes());
        assert!(format!("{:#}", read_from(huge.as_slice()).unwrap_err()).contains("bytes long"));
    }
}
