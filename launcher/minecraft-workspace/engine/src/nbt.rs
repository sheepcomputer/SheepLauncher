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
const MAX_TAGS: usize = 250_000;
const MAX_DEPTH: usize = 1024;

struct TagBudget {
    remaining: usize,
}

impl TagBudget {
    fn new() -> Self {
        Self {
            remaining: MAX_TAGS,
        }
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

fn number_width(kind: u8) -> Option<usize> {
    match kind {
        1 => Some(1),
        2 => Some(2),
        3 | 5 => Some(4),
        4 | 6 => Some(8),
        _ => None,
    }
}

struct Reader<'a> {
    data: &'a [u8],
    budget: TagBudget,
    expand: fn(usize, &str, u8) -> bool,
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

    fn length(&mut self) -> Result<usize, String> {
        usize::try_from(self.int()?).map_err(|_| INVALID.into())
    }

    fn array(&mut self, kind: u8) -> Result<&'a [u8], String> {
        let data = self.data;
        let width = match kind {
            7 => 1,
            11 => 4,
            12 => 8,
            _ => return Err(INVALID.into()),
        };
        let len = self.length()?.checked_mul(width).ok_or(INVALID)?;
        self.take(len)?;
        Ok(&data[..data.len() - self.data.len()])
    }

    fn list_header(&mut self) -> Result<(u8, usize), String> {
        let item = self.byte()?;
        let count = self.length()?;
        if item > 12 || (item == 0 && count != 0) || count > self.data.len() {
            return Err(INVALID.into());
        }
        Ok((item, count))
    }

    fn preserve(&mut self, kind: u8, depth: usize) -> Result<Tag, String> {
        enum Frame {
            List(u8, usize),
            Compound(std::collections::HashSet<String>),
        }

        let start = self.data;
        let mut frames = vec![Frame::List(kind, 1)];
        let mut names = 0;
        while let Some(frame) = frames.last_mut() {
            let item = match frame {
                Frame::List(_, 0) => {
                    frames.pop();
                    continue;
                }
                Frame::List(item, left) => {
                    *left -= 1;
                    *item
                }
                Frame::Compound(keys) => {
                    let item = self.byte()?;
                    if item == 0 {
                        names -= keys.len();
                        frames.pop();
                        continue;
                    }
                    if names >= MAX_TAGS || !keys.insert(self.string()?) {
                        return Err(INVALID.into());
                    }
                    names += 1;
                    item
                }
            };
            let nesting = depth + frames.len() - 1;
            if nesting > MAX_DEPTH {
                return Err(INVALID.into());
            }
            match item {
                7 | 11 | 12 => {
                    self.array(item)?;
                }
                8 => {
                    self.string()?;
                }
                9 => {
                    let (element, count) = self.list_header()?;
                    if count != 0 && nesting == MAX_DEPTH {
                        return Err(INVALID.into());
                    }
                    if let Some(width) = number_width(element) {
                        self.take(count.checked_mul(width).ok_or(INVALID)?)?;
                    } else if count != 0 {
                        frames.push(Frame::List(element, count));
                    }
                }
                10 => frames.push(Frame::Compound(Default::default())),
                _ => {
                    self.take(number_width(item).ok_or(INVALID)?)?;
                }
            }
        }
        Ok(Tag::Opaque(
            kind,
            start[..start.len() - self.data.len()].to_vec(),
        ))
    }

    fn tag(&mut self, kind: u8, depth: usize) -> Result<Tag, String> {
        self.budget.visit(depth)?;
        Ok(match kind {
            1 => Tag::Byte(self.byte()?),
            2 | 5 | 6 => Tag::Opaque(
                kind,
                self.take(number_width(kind).ok_or(INVALID)?)?.to_vec(),
            ),
            3 => Tag::Int(self.int()?),
            4 => Tag::Long(i64::from_be_bytes(self.take(8)?.try_into().unwrap())),
            7 | 11 | 12 => Tag::Opaque(kind, self.array(kind)?.to_vec()),
            8 => Tag::String(self.string()?),
            9 => {
                let (item, count) = self.list_header()?;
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
                    let value = if matches!(item, 9 | 10) && !(self.expand)(depth, &name, item) {
                        self.budget.visit(depth + 1)?;
                        self.preserve(item, depth + 1)?
                    } else {
                        self.tag(item, depth + 1)?
                    };
                    if compound.insert(name, value).is_some() {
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

#[cfg(test)]
pub(crate) fn decode(bytes: &[u8]) -> Result<Compound, String> {
    decode_selected(bytes, |_, _, _| true)
}

pub(crate) fn decode_selected(
    bytes: &[u8],
    expand: fn(usize, &str, u8) -> bool,
) -> Result<Compound, String> {
    if bytes.len() > LIMIT {
        return Err(INVALID.into());
    }
    let mut reader = Reader {
        data: bytes,
        budget: TagBudget::new(),
        expand,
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

    fn preserve_containers(bytes: &[u8]) -> Result<Vec<u8>, String> {
        encode(&Tag::Compound(decode_selected(bytes, |_, _, _| false)?))
    }

    #[test]
    fn preserved_fields_honor_the_prism_depth_limit_without_recursive_allocation() {
        fn nested(depth: usize, last: &[u8]) -> Vec<u8> {
            let mut bytes = b"\x0a\0\0".to_vec();
            for _ in 1..depth {
                bytes.extend_from_slice(b"\x0a\0\x01x");
            }
            bytes.extend_from_slice(last);
            bytes.resize(bytes.len() + depth, 0);
            bytes
        }
        for leaf in [
            b"\x01\0\x01x\x01".as_slice(),
            b"\x0a\0\x01x\0",
            b"\x09\0\x01x\x0a\0\0\0\0",
        ] {
            let bytes = nested(1024, leaf);
            assert_eq!(preserve_containers(&bytes).unwrap(), bytes);
            assert!(preserve_containers(&nested(1025, leaf)).is_err());
        }
        for list in [
            b"\x09\0\x01x\x03\0\0\0\x01\0\0\0\x02".as_slice(),
            b"\x09\0\x01x\x0a\0\0\0\x01\0",
        ] {
            let bytes = nested(1023, list);
            assert_eq!(preserve_containers(&bytes).unwrap(), bytes);
            assert!(preserve_containers(&nested(1024, list)).is_err());
        }
    }

    #[test]
    fn preserved_lists_keep_all_payload_types_and_reject_truncation() {
        let mut raw = b"\x0a\0\0\x0a\0\x01x".to_vec();
        for (kind, payload) in [
            (1, b"\x01".as_slice()),
            (2, b"ab"),
            (3, b"abcd"),
            (4, b"abcdefgh"),
            (5, b"\x7f\xc0\0\x01"),
            (6, b"abcdefgh"),
            (7, b"\0\0\0\x02ab"),
            (8, b"\0\x02\xc0\x80"),
            (9, b"\x08\0\0\0\x01\0\x01a"),
            (10, b"\x01\0\x01y\x01\0"),
            (11, b"\0\0\0\x01abcd"),
            (12, b"\0\0\0\x01abcdefgh"),
        ] {
            raw.extend_from_slice(&[9, 0, 1, b'a' + kind, kind, 0, 0, 0, 2]);
            raw.extend_from_slice(payload);
            raw.extend_from_slice(payload);
        }
        raw.extend_from_slice(&[0, 0]);
        assert!(decode(&raw).is_ok());
        assert_eq!(preserve_containers(&raw).unwrap(), raw);
        for end in 0..raw.len() {
            assert!(preserve_containers(&raw[..end]).is_err());
        }
    }

    #[test]
    fn invalid_nested_fields_are_not_silently_carried_into_an_edit() {
        for invalid in [
            b"\x01\0\x01a\0\x01\0\x01a\x01".as_slice(),
            b"\x01\0\x01\0\0\x01\0\x02\xc0\x80\x01",
            b"\x08\0\x01s\0\x03\xed\xa0\x80",
            b"\x07\0\x01x\xff\xff\xff\xff",
            b"\x0c\0\x01x\x7f\xff\xff\xff",
            b"\x09\0\x01x\x04\0\0\0\x02\0\0",
            b"\x09\0\x01x\0\0\0\0\x01",
            b"\x09\0\x01x\x0d\0\0\0\0",
            b"\x0d\0\x01x",
        ] {
            let mut raw = b"\x0a\0\0\x0a\0\x01m".to_vec();
            raw.extend_from_slice(invalid);
            raw.extend_from_slice(&[0, 0]);
            assert!(decode(&raw).is_err());
            assert!(preserve_containers(&raw).is_err());
        }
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
