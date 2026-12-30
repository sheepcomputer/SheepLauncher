use lzma_rust2::XzReader;
use std::io::{self, Read, Seek};
use std::ops::Deref;
use zip::{
    CompressionMethod, ZipArchive,
    read::ZipFile,
    result::{ZipError, ZipResult},
};

const MAX_DICTIONARY_MIB: u32 = 128;
const MEMORY_LIMIT: ZipError =
    ZipError::UnsupportedArchive("The ZIP entry needs too much decoder memory.");

enum Decoder<'a, R: Read + Seek> {
    Standard(ZipFile<'a, R>),
    Xz {
        reader: Box<XzReader<ZipFile<'a, R>>>,
        checksum: crc32fast::Hasher,
    },
}

pub struct Entry<'a, R: Read + Seek> {
    decoder: Decoder<'a, R>,
    remaining: u64,
}

impl<'a, R: Read + Seek> Deref for Entry<'a, R> {
    type Target = ZipFile<'a, R>;

    fn deref(&self) -> &Self::Target {
        match &self.decoder {
            Decoder::Standard(file) => file,
            Decoder::Xz { reader, .. } => reader.inner(),
        }
    }
}

impl<R: Read + Seek> Read for Entry<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = match &mut self.decoder {
            Decoder::Standard(file) => file.read(buf)?,
            Decoder::Xz { reader, checksum } => {
                let n = reader.read(buf)?;
                checksum.update(&buf[..n]);
                if n == 0 && checksum.clone().finalize() != reader.inner().crc32() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Invalid ZIP checksum.",
                    ));
                }
                n
            }
        };
        self.remaining = self
            .remaining
            .checked_sub(n as u64)
            .filter(|remaining| n != 0 || *remaining == 0)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Invalid ZIP entry size."))?;
        Ok(n)
    }
}

pub fn by_name<'a, R: Read + Seek>(
    archive: &'a mut ZipArchive<R>,
    name: &str,
) -> ZipResult<Entry<'a, R>> {
    let index = archive.index_for_name(name).ok_or(ZipError::FileNotFound)?;
    by_index(archive, index)
}

pub fn by_index<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    index: usize,
) -> ZipResult<Entry<'_, R>> {
    with_limit(archive, index, MAX_DICTIONARY_MIB)
}

fn with_limit<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    index: usize,
    memory_limit_mib: u32,
) -> ZipResult<Entry<'_, R>> {
    let entry = archive.by_index_data(index)?;
    if entry.encrypted() {
        return Err(ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED));
    }
    let remaining = entry.size();
    let decoder = match entry.compression() {
        CompressionMethod::Xz => {
            let file = archive.by_index_raw(index)?;
            Decoder::Xz {
                reader: Box::new(XzReader::new_mem_limit(
                    file,
                    false,
                    memory_limit_mib * 1024,
                )),
                checksum: crc32fast::Hasher::new(),
            }
        }
        CompressionMethod::Lzma => {
            let mut properties = [0; 9];
            archive.by_index_raw(index)?.read_exact(&mut properties)?;
            let dictionary = u32::from_le_bytes(properties[5..9].try_into().unwrap());
            if dictionary > memory_limit_mib << 20 {
                return Err(MEMORY_LIMIT);
            }
            Decoder::Standard(archive.by_index(index)?)
        }
        CompressionMethod::Ppmd => {
            let mut header = [0; 2];
            archive.by_index_raw(index)?.read_exact(&mut header)?;
            let memory_mib = 1 + (u32::from(u16::from_le_bytes(header)) >> 4 & 0xff);
            if memory_mib > memory_limit_mib {
                return Err(MEMORY_LIMIT);
            }
            Decoder::Standard(archive.by_index(index)?)
        }
        _ => Decoder::Standard(archive.by_index(index)?),
    };
    Ok(Entry { decoder, remaining })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::{ZipWriter, write::SimpleFileOptions};

    const CONTENT: &[u8] = b"InstanceType=OneSix\n";

    fn single(method: CompressionMethod, bytes: &[u8]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        writer
            .start_file(
                "instance.cfg",
                SimpleFileOptions::default().compression_method(method),
            )
            .unwrap();
        writer.write_all(bytes).unwrap();
        writer.finish().unwrap().into_inner()
    }

    fn lzma() -> Vec<u8> {
        let options = lzma_rust2::LzmaOptions::with_preset(2);
        let mut encoder =
            lzma_rust2::LzmaWriter::new_no_header(Vec::new(), &options, true).unwrap();
        let mut raw = vec![9, 4, 5, 0, encoder.props()];
        raw.extend_from_slice(&options.dict_size.to_le_bytes());
        encoder.write_all(CONTENT).unwrap();
        raw.extend(encoder.finish().unwrap());

        let mut bytes = single(CompressionMethod::Stored, &raw);
        let archive = ZipArchive::new(Cursor::new(&bytes)).unwrap();
        let central = archive.central_directory_start() as usize;
        for header in [0, central + 2] {
            bytes[header + 8..header + 10].copy_from_slice(&14u16.to_le_bytes());
            bytes[header + 14..header + 18]
                .copy_from_slice(&crc32fast::hash(CONTENT).to_le_bytes());
            bytes[header + 22..header + 26].copy_from_slice(&(CONTENT.len() as u32).to_le_bytes());
        }
        bytes
    }

    #[test]
    fn tiny_output_still_obeys_decoder_memory_limits() {
        for bytes in [lzma(), single(CompressionMethod::Xz, CONTENT)] {
            let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
            let mut output = Vec::new();
            let result = with_limit(&mut archive, 0, 1)
                .and_then(|mut file| Ok(file.read_to_end(&mut output)?));
            assert!(result.is_err());
            assert!(output.is_empty());
            let mut file = by_name(&mut archive, "instance.cfg").unwrap();
            assert_eq!(file.read(&mut []).unwrap(), 0);
            file.read_to_end(&mut output).unwrap();
            assert_eq!(output, CONTENT);
        }
    }
}
