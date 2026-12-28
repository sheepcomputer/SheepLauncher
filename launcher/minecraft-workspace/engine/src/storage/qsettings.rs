use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Map, Value};

pub(super) fn typed(value: &str) -> bool {
    let prefix = value.strip_prefix('"').unwrap_or(value);
    if [
        "@ByteArray(",
        "@Variant(",
        "@Invalid(",
        "@DateTime(",
        "@String(",
        "@Size(",
        "@Rect(",
        "@Point(",
    ]
    .iter()
    .any(|marker| prefix.starts_with(marker))
    {
        return true;
    }
    let mut quoted = false;
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => return true,
            ';' if !quoted => break,
            _ => {}
        }
    }
    false
}

pub(super) fn payload(value: &str, prefix: &str) -> Option<Vec<u8>> {
    value
        .strip_prefix(prefix)?
        .strip_suffix(')')?
        .chars()
        .map(|c| u8::try_from(c).ok())
        .collect()
}

pub(super) fn byte_array(value: &str, columns: bool) -> Option<String> {
    let bytes = payload(value, "@ByteArray(")?;
    if columns {
        Some(STANDARD.encode(bytes))
    } else {
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }
}

struct Stream<'a>(&'a [u8]);

impl<'a> Stream<'a> {
    fn number<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (number, tail) = self.0.split_first_chunk::<N>()?;
        self.0 = tail;
        Some(*number)
    }

    fn word(&mut self) -> Option<u32> {
        self.number().map(u32::from_be_bytes)
    }

    fn bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.word()?;
        if len == u32::MAX {
            return Some(&[]);
        }
        let (value, tail) = self.0.split_at_checked(len as usize)?;
        self.0 = tail;
        Some(value)
    }

    fn string(&mut self) -> Option<String> {
        let bytes = self.bytes()?;
        let (pairs, tail) = bytes.as_chunks::<2>();
        if !tail.is_empty() {
            return None;
        }
        let units = pairs.iter().copied().map(u16::from_be_bytes);
        char::decode_utf16(units)
            .collect::<Result<String, _>>()
            .ok()
    }

    fn scalar(&mut self) -> Option<Value> {
        Some(match self.word()? {
            1 => match self.number::<1>()?[0] {
                0 => Value::Bool(false),
                1 => Value::Bool(true),
                _ => return None,
            },
            2 => i32::from_be_bytes(self.number()?).into(),
            3 => self.word()?.into(),
            4 => i64::from_be_bytes(self.number()?).into(),
            5 => u64::from_be_bytes(self.number()?).into(),
            6 => f64::from_be_bytes(self.number()?).into(),
            10 => Value::String(self.string()?),
            12 => Value::String(String::from_utf8_lossy(self.bytes()?).into_owned()),
            _ => return None,
        })
    }
}

pub(super) fn environment(value: &str) -> Option<String> {
    let bytes = payload(value, "@Variant(")?;
    let mut stream = Stream(&bytes);
    if stream.word()? != 8 {
        return None;
    }
    let count = stream.word()?;
    if count > 256 {
        return None;
    }
    let mut entries = Map::new();
    for _ in 0..count {
        let key = stream.string()?;
        if entries.insert(key, stream.scalar()?).is_some() {
            return None;
        }
    }
    if !stream.0.is_empty() {
        return None;
    }
    let json = Value::Object(entries).to_string();
    (json.len() <= 65536).then_some(json)
}
