use crate::library::{identity, matches_path, read_file};
use std::{
    collections::BTreeMap,
    fs::{File, Metadata},
    io::{ErrorKind, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

pub(crate) type Compound = BTreeMap<String, Tag>;
pub(crate) const LIMIT: usize = 16 * 1024 * 1024;
const INVALID: &str = "Invalid Minecraft NBT data.";

struct TagBudget {
    remaining: usize,
}

impl TagBudget {
    fn new() -> Self {
        Self { remaining: 250_000 }
    }

    fn visit(&mut self, depth: usize) -> Result<(), String> {
        if depth > 64 || self.remaining == 0 {
            return Err(INVALID.into());
        }
        self.remaining -= 1;
        Ok(())
    }

    fn check_list(&self, kind: u8, count: usize) -> Result<(), String> {
        if count > self.remaining || kind > 12 || (kind == 0 && count != 0) {
            return Err(INVALID.into());
        }
        Ok(())
    }
}

#[derive(Clone)]
pub(crate) enum Tag {
    Byte(u8),
    Int(i32),
    Long(i64),
    String(String),
    List(u8, Vec<Tag>),
    Compound(Compound),
    Opaque(u8, Vec<u8>),
}

impl Tag {
    pub(crate) fn compound(&self) -> Option<&Compound> {
        match self {
            Self::Compound(value) => Some(value),
            _ => None,
        }
    }

    pub(crate) fn string(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    pub(crate) fn long(&self) -> Option<i64> {
        match self {
            Self::Long(value) => Some(*value),
            _ => None,
        }
    }

    fn kind(&self) -> u8 {
        match self {
            Self::Byte(_) => 1,
            Self::Int(_) => 3,
            Self::Long(_) => 4,
            Self::String(_) => 8,
            Self::List(..) => 9,
            Self::Compound(_) => 10,
            Self::Opaque(kind, _) => *kind,
        }
    }

    fn write(
        &self,
        bytes: &mut Vec<u8>,
        depth: usize,
        budget: &mut TagBudget,
    ) -> Result<(), String> {
        budget.visit(depth)?;
        match self {
            Self::Byte(value) => bytes.push(*value),
            Self::Int(value) => bytes.extend(value.to_be_bytes()),
            Self::Long(value) => bytes.extend(value.to_be_bytes()),
            Self::Opaque(_, raw) => bytes.extend_from_slice(raw),
            Self::String(value) => write_string(bytes, value)?,
            Self::List(kind, list) => {
                budget.check_list(*kind, list.len())?;
                bytes.push(*kind);
                bytes.extend((list.len() as i32).to_be_bytes());
                for item in list {
                    if item.kind() != *kind {
                        return Err(INVALID.into());
                    }
                    item.write(bytes, depth + 1, budget)?;
                }
            }
            Self::Compound(map) => {
                for (name, item) in map {
                    bytes.push(item.kind());
                    write_string(bytes, name)?;
                    item.write(bytes, depth + 1, budget)?;
                }
                bytes.push(0);
            }
        }
        if bytes.len() > LIMIT {
            return Err(INVALID.into());
        }
        Ok(())
    }
}

fn write_string(bytes: &mut Vec<u8>, value: &str) -> Result<(), String> {
    let length: usize = value
        .encode_utf16()
        .map(|unit| match unit {
            1..=0x7f => 1,
            0..=0x7ff => 2,
            _ => 3,
        })
        .sum();
    let size = u16::try_from(length).map_err(|_| INVALID)?;
    bytes.extend(size.to_be_bytes());
    for unit in value.encode_utf16() {
        match unit {
            1..=0x7f => bytes.push(unit as u8),
            0..=0x7ff => bytes.extend([0xc0 | (unit >> 6) as u8, 0x80 | (unit & 0x3f) as u8]),
            _ => bytes.extend([
                0xe0 | (unit >> 12) as u8,
                0x80 | ((unit >> 6) & 0x3f) as u8,
                0x80 | (unit & 0x3f) as u8,
            ]),
        }
    }
    Ok(())
}

fn read_string(mut bytes: &[u8]) -> Result<String, String> {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Ok(text.to_owned());
    }
    let mut units = Vec::with_capacity(bytes.len());
    while !bytes.is_empty() {
        let (unit, rest) = match bytes {
            [first @ 0..=0x7f, rest @ ..] => (u16::from(*first), rest),
            [0xc0, 0x80, rest @ ..] => (0, rest),
            [first @ 0xc2..=0xdf, second @ 0x80..=0xbf, rest @ ..] => (
                (u16::from(first & 0x1f) << 6) | u16::from(second & 0x3f),
                rest,
            ),
            [
                first @ 0xe0..=0xef,
                second @ 0x80..=0xbf,
                third @ 0x80..=0xbf,
                rest @ ..,
            ] if *first != 0xe0 || *second >= 0xa0 => (
                (u16::from(first & 0x0f) << 12)
                    | (u16::from(second & 0x3f) << 6)
                    | u16::from(third & 0x3f),
                rest,
            ),
            _ => return Err(INVALID.into()),
        };
        units.push(unit);
        bytes = rest;
    }
    String::from_utf16(&units).map_err(|_| INVALID.into())
}

struct Reader<'a> {
    data: &'a [u8],
    budget: TagBudget,
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let (value, next) = self.data.split_at_checked(count).ok_or(INVALID)?;
        self.data = next;
        Ok(value)
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn int(&mut self) -> Result<i32, String> {
        Ok(i32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn string(&mut self) -> Result<String, String> {
        let count = u16::from_be_bytes(self.take(2)?.try_into().unwrap());
        read_string(self.take(count as usize)?)
    }

    fn tag(&mut self, kind: u8, depth: usize) -> Result<Tag, String> {
        self.budget.visit(depth)?;
        Ok(match kind {
            1 => Tag::Byte(self.byte()?),
            2 | 5 | 6 => Tag::Opaque(
                kind,
                self.take(match kind {
                    2 => 2,
                    5 => 4,
                    _ => 8,
                })?
                .to_vec(),
            ),
            3 => Tag::Int(self.int()?),
            4 => Tag::Long(i64::from_be_bytes(self.take(8)?.try_into().unwrap())),
            7 | 11 | 12 => {
                let count = usize::try_from(self.int()?).map_err(|_| INVALID)?;
                let width = match kind {
                    7 => 1,
                    11 => 4,
                    _ => 8,
                };
                let raw = self.take(count.checked_mul(width).ok_or(INVALID)?)?;
                let mut data = (count as i32).to_be_bytes().to_vec();
                data.extend_from_slice(raw);
                Tag::Opaque(kind, data)
            }
            8 => Tag::String(self.string()?),
            9 => {
                let item = self.byte()?;
                let count = usize::try_from(self.int()?).map_err(|_| INVALID)?;
                self.budget.check_list(item, count)?;
                let mut list = Vec::new();
                for _ in 0..count {
                    list.push(self.tag(item, depth + 1)?);
                }
                Tag::List(item, list)
            }
            10 => {
                let mut compound = Compound::new();
                loop {
                    let item = self.byte()?;
                    if item == 0 {
                        break;
                    }
                    let name = self.string()?;
                    if compound.insert(name, self.tag(item, depth + 1)?).is_some() {
                        return Err(INVALID.into());
                    }
                }
                Tag::Compound(compound)
            }
            _ => return Err(INVALID.into()),
        })
    }
}

pub(crate) struct Save {
    directory: File,
    source: Option<(Metadata, Vec<u8>)>,
}

impl Save {
    pub(crate) fn read(path: &Path) -> Result<Self, String> {
        let parent = path.parent().ok_or(INVALID)?;
        let directory = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
            .open(parent)
            .map_err(|_| INVALID)?;
        if !matches_path(&directory, parent) {
            return Err(INVALID.into());
        }
        let source = match path.symlink_metadata() {
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(_) => return Err(INVALID.into()),
            Ok(_) => {
                let file = read_file(path, LIMIT as u64)?;
                let meta = file.metadata().map_err(|_| INVALID)?;
                if meta.nlink() != 1 {
                    return Err(INVALID.into());
                }
                let mut bytes = Vec::new();
                file.take(LIMIT as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| INVALID)?;
                if bytes.len() as u64 != meta.len() || bytes.len() > LIMIT {
                    return Err(INVALID.into());
                }
                Some((meta, bytes))
            }
        };
        let save = Self { directory, source };
        if !save.unchanged(path) {
            return Err(INVALID.into());
        }
        Ok(save)
    }

    pub(crate) fn bytes(&self) -> Option<&[u8]> {
        self.source.as_ref().map(|(_, bytes)| bytes.as_slice())
    }

    pub(crate) fn same_directory(&self, parent: &Path) -> bool {
        matches_path(&self.directory, parent)
    }

    pub(crate) fn unchanged(&self, path: &Path) -> bool {
        if !path
            .parent()
            .is_some_and(|parent| self.same_directory(parent))
        {
            return false;
        }
        match (&self.source, path.symlink_metadata()) {
            (None, Err(error)) => error.kind() == ErrorKind::NotFound,
            (Some((old, _)), Ok(current)) => {
                identity(old) == identity(&current)
                    && current.nlink() == 1
                    && old.len() == current.len()
                    && old.modified().ok() == current.modified().ok()
                    && old.ctime() == current.ctime()
                    && old.ctime_nsec() == current.ctime_nsec()
            }
            _ => false,
        }
    }

    pub(crate) fn replace(
        &self,
        path: &Path,
        bytes: &[u8],
        stale: &str,
        failure: &str,
    ) -> Result<(), String> {
        let parent = path.parent().ok_or(failure)?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|_| failure)?;
        temporary.write_all(bytes).map_err(|_| failure)?;
        temporary.as_file().sync_data().map_err(|_| failure)?;
        if !self.unchanged(path) {
            return Err(stale.into());
        }
        self.publish(path, temporary, stale, failure)
    }

    fn publish(
        &self,
        path: &Path,
        temporary: tempfile::NamedTempFile,
        stale: &str,
        failure: &str,
    ) -> Result<(), String> {
        use rustix::fs::{RenameFlags, renameat_with};
        let parent = path.parent().ok_or(failure)?;
        let name = path.file_name().ok_or(failure)?;
        let staged = temporary.path().file_name().ok_or(failure)?;
        let rename = |flags| renameat_with(&self.directory, staged, &self.directory, name, flags);
        let Some((original, contents)) = &self.source else {
            return rename(RenameFlags::NOREPLACE).map_err(|_| failure.into());
        };
        rename(RenameFlags::EXCHANGE).map_err(|_| failure)?;
        let matches = read_file(temporary.path(), LIMIT as u64).is_ok_and(|existing| {
            let mut current = Vec::new();
            existing.metadata().is_ok_and(|meta| {
                identity(original) == identity(&meta)
                    && meta.nlink() == 1
                    && meta.len() == original.len()
            }) && existing
                .take(LIMIT as u64 + 1)
                .read_to_end(&mut current)
                .is_ok()
                && current == *contents
        });
        if !matches
            || !matches_path(temporary.as_file(), path)
            || !matches_path(&self.directory, parent)
        {
            if !matches_path(temporary.as_file(), path) || rename(RenameFlags::EXCHANGE).is_err() {
                let backup = temporary.keep().map_err(|_| failure)?.1;
                return Err(format!(
                    "The save changed during publication. Original data preserved in {}.",
                    backup.display()
                ));
            }
            return Err(stale.into());
        }
        Ok(())
    }
}

pub(crate) fn decode(bytes: &[u8]) -> Result<Compound, String> {
    if bytes.len() > LIMIT {
        return Err(INVALID.into());
    }
    let mut reader = Reader {
        data: bytes,
        budget: TagBudget::new(),
    };
    if reader.byte()? != 10 || !reader.string()?.is_empty() {
        return Err(INVALID.into());
    }
    let Tag::Compound(data) = reader.tag(10, 0)? else {
        return Err(INVALID.into());
    };
    if !reader.data.is_empty() {
        return Err(INVALID.into());
    }
    Ok(data)
}

pub(crate) fn encode(tag: &Tag) -> Result<Vec<u8>, String> {
    let mut bytes = vec![10, 0, 0];
    if !matches!(tag, Tag::Compound(_)) {
        return Err(INVALID.into());
    }
    tag.write(&mut bytes, 0, &mut TagBudget::new())?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replacement_between_final_check_and_exchange_is_restored() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("servers.dat");
        for exists in [false, true] {
            if exists {
                std::fs::write(&path, b"old").unwrap();
            }
            let save = Save::read(&path).unwrap();
            let mut staged = tempfile::NamedTempFile::new_in(temp.path()).unwrap();
            staged.write_all(b"new").unwrap();
            assert!(save.unchanged(&path));
            let other = temp.path().join("external");
            std::fs::write(&other, b"other").unwrap();
            std::fs::rename(other, &path).unwrap();
            assert!(save.publish(&path, staged, "stale", "failure").is_err());
            assert_eq!(std::fs::read(&path).unwrap(), b"other");
            assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
            std::fs::remove_file(&path).unwrap();
        }
    }

    #[test]
    fn late_save_creation_edits_and_replaced_parent_are_not_overwritten() {
        for change in ["created", "edited", "deleted", "replaced", "parent"] {
            let temp = tempfile::tempdir().unwrap();
            let folder = temp.path().join("game");
            std::fs::create_dir(&folder).unwrap();
            let path = folder.join("servers.dat");
            if change != "created" {
                std::fs::write(&path, b"original").unwrap();
            }
            let save = Save::read(&path).unwrap();
            match change {
                "created" | "edited" => std::fs::write(&path, b"changed!").unwrap(),
                "deleted" => std::fs::remove_file(&path).unwrap(),
                "replaced" => {
                    let other = folder.join("other");
                    std::fs::write(&other, b"changed!").unwrap();
                    std::fs::rename(&other, &path).unwrap();
                }
                _ => {
                    let old = temp.path().join("old");
                    std::fs::rename(&folder, &old).unwrap();
                    std::fs::create_dir(&folder).unwrap();
                    std::fs::rename(old.join("servers.dat"), &path).unwrap();
                }
            }
            assert_eq!(
                save.replace(&path, b"new", "stale", "failed").unwrap_err(),
                "stale"
            );
            match change {
                "deleted" => assert!(!path.exists()),
                "parent" => assert_eq!(std::fs::read(&path).unwrap(), b"original"),
                _ => assert_eq!(std::fs::read(&path).unwrap(), b"changed!"),
            }
            assert_eq!(
                std::fs::read_dir(folder).unwrap().count(),
                usize::from(change != "deleted")
            );
        }
    }

    #[test]
    fn round_trip_preserves_unrecognized_payloads_and_rejects_invalid_sizes() {
        let raw = b"\x0a\0\0\x0b\0\x01a\0\0\0\x01\0\0\0\x01\x09\0\x01b\x02\0\0\0\x01\x01\x02\0";
        assert_eq!(encode(&Tag::Compound(decode(raw).unwrap())).unwrap(), raw);
        for bad in [
            b"\x0a\0\0\x07\0\x01a\xff\xff\xff\xff\0".as_slice(),
            b"\x0a\0\0\x09\0\x01a\x01\x7f\xff\xff\xff\0",
            b"\x0a\0\0\x08\0\x01a",
        ] {
            assert!(decode(bad).is_err());
        }
        let mut deep = vec![10, 0, 0];
        for _ in 0..70 {
            deep.extend([10, 0, 1, 1]);
        }
        deep.extend([0; 71]);
        assert!(decode(&deep).is_err());
    }

    #[test]
    fn writer_and_reader_accept_the_same_nesting_depth_and_list_kinds() {
        let nested = |tag| Tag::Compound(Compound::from([("nest".into(), tag)]));
        let mut tag = Tag::List(0, Vec::new());
        for _ in 0..64 {
            tag = nested(tag);
        }
        assert!(decode(&encode(&tag).unwrap()).is_ok());
        assert!(encode(&nested(tag)).is_err());
        assert!(encode(&nested(Tag::List(13, Vec::new()))).is_err());
        assert!(encode(&nested(Tag::List(0, vec![Tag::Byte(1)]))).is_err());
        assert!(encode(&nested(Tag::List(1, vec![Tag::Int(1)]))).is_err());
    }

    #[test]
    fn java_modified_utf8_round_trips_keys_and_strings() {
        let raw = b"\x0a\0\0\x08\0\x08\xc0\x80\xed\xa0\xbd\xed\xb8\x80\0\x11A\x7f\xc2\x80\xdf\xbf\xe0\xa0\x80\xc0\x80\xed\xa0\xbd\xed\xb8\x80\0";
        let fields = decode(raw).unwrap();
        assert_eq!(
            fields["\0😀"].string(),
            Some("A\u{7f}\u{80}\u{7ff}\u{800}\0😀")
        );
        assert_eq!(encode(&Tag::Compound(fields)).unwrap(), raw);
        let legacy = b"\x0a\0\0\x08\0\x05\0\xf0\x9f\x98\x80\0\x11A\x7f\xc2\x80\xdf\xbf\xe0\xa0\x80\xc0\x80\xed\xa0\xbd\xed\xb8\x80\0";
        assert_eq!(
            encode(&Tag::Compound(decode(legacy).unwrap())).unwrap(),
            raw
        );
        assert_eq!(read_string(b"\0\xf0\x9f\x98\x80").unwrap(), "\0😀");
    }

    #[test]
    fn encoded_string_length_includes_nul_and_both_surrogates() {
        let maximum = "😀".repeat(10922) + "\0a";
        let mut bytes = Vec::new();
        write_string(&mut bytes, &maximum).unwrap();
        assert_eq!(bytes.len(), 65537);
        assert_eq!(&bytes[..2], &[0xff, 0xff]);
        assert_eq!(read_string(&bytes[2..]).unwrap(), maximum);
        let oversized = maximum + "b";
        assert!(
            encode(&Tag::Compound(Compound::from([(
                oversized.clone(),
                Tag::Byte(0)
            )])))
            .is_err()
        );
        assert!(
            encode(&Tag::Compound(Compound::from([(
                "name".into(),
                Tag::String(oversized)
            )])))
            .is_err()
        );
    }

    #[test]
    fn malformed_modified_utf8_is_rejected() {
        for bad in [
            b"\x80".as_slice(),
            b"\xc0\x81",
            b"\xc1\xbf",
            b"\xc2",
            b"\xe0\x80\x80",
            b"\xe1\x80",
            b"\xe1\x80a",
            b"\xed\xa0\x80",
            b"\xed\xb0\x80",
            b"\xed\xb0\x80\xed\xa0\x80",
            b"\xed\xa0\x80\xed\xa0\x80",
            b"\xf4\x90\x80\x80",
        ] {
            assert!(read_string(bad).is_err());
        }
    }
}
