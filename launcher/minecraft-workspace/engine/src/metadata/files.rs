use sha1::{Digest, Sha1};
use sha2::Sha256;
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};
use url::Url;

pub(crate) fn verified(bytes: &[u8], hash: &str) -> bool {
    match hash.len() {
        0 => true,
        40 => hex::encode(Sha1::digest(bytes)).eq_ignore_ascii_case(hash),
        64 => hex::encode(Sha256::digest(bytes)).eq_ignore_ascii_case(hash),
        _ => false,
    }
}

pub(crate) fn child(root: &Path, relative: &str) -> Result<PathBuf, String> {
    if relative.is_empty()
        || relative.contains(['\\', '\0'])
        || relative
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err("Invalid download path.".into());
    }
    if root.is_symlink() {
        return Err("A download path contains a symbolic link.".into());
    }
    let mut path = root.to_owned();
    for part in relative.split('/') {
        path.push(part);
        if path.is_symlink() {
            return Err("A download path contains a symbolic link.".into());
        }
    }
    Ok(path)
}

fn response(
    agent: &ureq::Agent,
    url: &str,
    cancelled: &dyn Fn() -> bool,
) -> Result<ureq::Body, String> {
    let mut url = Url::parse(url).map_err(|e| e.to_string())?;
    for _ in 0..8 {
        if cancelled() {
            return Err("Aborted".into());
        }
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("Invalid download URL.".into());
        }
        let response = agent.get(url.as_str()).call().map_err(|e| e.to_string())?;
        if response.status().is_success() {
            return Ok(response.into_body());
        }
        if !response.status().is_redirection() {
            return Err(format!("HTTP {}", response.status()));
        }
        let location = response
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .ok_or("Missing redirect location.")?;
        let next = url.join(location).map_err(|e| e.to_string())?;
        if url.scheme() == "https" && next.scheme() != "https" {
            return Err("Insecure download redirect.".into());
        }
        url = next;
    }
    Err("Too many redirects.".into())
}

fn transfer(
    agent: &ureq::Agent,
    url: &str,
    limit: u64,
    cancelled: &dyn Fn() -> bool,
    output: &mut dyn Write,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<(), String> {
    progress(0, None);
    let mut body = response(agent, url, cancelled)?;
    let size = body.content_length();
    progress(0, size);
    let mut reader = body.as_reader();
    let mut buffer = [0u8; 65536];
    let mut total = 0;
    loop {
        if cancelled() {
            return Err("Aborted".into());
        }
        let count = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > limit {
            return Err("The download is too large.".into());
        }
        output
            .write_all(&buffer[..count])
            .map_err(|e| e.to_string())?;
        progress(total, size);
    }
    Ok(())
}

pub(crate) fn interruptible<T: Send>(
    agent: &ureq::Agent,
    cancelled: &dyn Fn() -> bool,
    operation: impl FnOnce(&dyn Fn() -> bool) -> Result<T, String> + Send,
) -> Result<T, String> {
    if cancelled() {
        return Err("Aborted".into());
    }
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let (sender, receiver) = mpsc::sync_channel(1);
        let stop = &stop;
        scope.spawn(move || {
            let result = operation(&|| stop.load(Ordering::Acquire));
            let _ = sender.send(result);
        });
        loop {
            if cancelled() {
                stop.store(true, Ordering::Release);
                agent.clone().shutdown();
                return Err("Aborted".into());
            }
            match receiver.recv_timeout(Duration::from_millis(30)) {
                Ok(result) => return result,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("The download did not complete.".into());
                }
            }
        }
    })
}

pub(crate) fn bytes(
    agent: &ureq::Agent,
    url: &str,
    hash: &str,
    limit: u64,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, String> {
    interruptible(agent, cancelled, |stop| {
        let mut bytes = Vec::new();
        transfer(agent, url, limit, stop, &mut bytes, &|_, _| {})?;
        if !verified(&bytes, hash) {
            return Err("Download checksum mismatch.".into());
        }
        Ok(bytes)
    })
}

fn digest_file<D: Digest>(file: &mut File, hash: &str) -> bool {
    let mut digest = D::new();
    let mut buf = [0; 65536];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => digest.update(&buf[..n]),
            Err(_) => return false,
        }
    }
    hex::encode(digest.finalize()).eq_ignore_ascii_case(hash)
}

pub(crate) enum FileCheck {
    Exists,
    NonEmpty,
    Size(u64),
    Digest(String),
}

impl FileCheck {
    pub(crate) fn remote(hash: &str, size: Option<u64>) -> Self {
        if hash.is_empty() {
            size.filter(|&n| n > 0).map_or(Self::NonEmpty, Self::Size)
        } else {
            Self::Digest(hash.to_owned())
        }
    }

    pub(crate) fn matches(&self, path: &Path) -> bool {
        use std::os::unix::fs::OpenOptionsExt;
        if !path.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
            return false;
        }
        let Ok(mut file) = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
        else {
            return false;
        };
        let Ok(meta) = file.metadata() else {
            return false;
        };
        meta.is_file()
            && match self {
                Self::Exists => true,
                Self::NonEmpty => meta.len() > 0,
                Self::Size(size) => meta.len() == *size,
                Self::Digest(hash) => match hash.len() {
                    40 => digest_file::<Sha1>(&mut file, hash),
                    64 => digest_file::<Sha256>(&mut file, hash),
                    _ => false,
                },
            }
    }
}

pub(crate) fn download(
    agent: &ureq::Agent,
    url: &str,
    path: &Path,
    hash: &str,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    interruptible(agent, cancelled, |stop| {
        let check = if hash.is_empty() {
            FileCheck::Exists
        } else {
            FileCheck::Digest(hash.to_owned())
        };
        download_progress(agent, url, path, &check, false, stop, &|_, _| {})
    })
}

pub(crate) fn download_progress(
    agent: &ureq::Agent,
    url: &str,
    path: &Path,
    check: &FileCheck,
    always_stale: bool,
    cancelled: &dyn Fn() -> bool,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<(), String> {
    if !always_stale && check.matches(path) {
        return Ok(());
    }
    if url.is_empty() {
        return Err(format!("Missing required file {}", path.display()));
    }
    let dir = path.parent().ok_or("Missing download directory.")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let temp = dir.join(format!(".sheep-download-{}", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut file = File::create_new(&temp).map_err(|e| e.to_string())?;
        transfer(
            agent,
            url,
            4 * 1024 * 1024 * 1024,
            cancelled,
            &mut file,
            progress,
        )?;
        drop(file);
        if !check.matches(&temp) {
            return Err(match check {
                FileCheck::Digest(_) => "Download checksum mismatch.",
                _ => "Downloaded file has an unexpected size.",
            }
            .into());
        }
        if cancelled() {
            return Err("Aborted".into());
        }
        fs::rename(&temp, path).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_waits_for_the_worker_before_returning() {
        let agent = ureq::Agent::new_with_defaults();
        let running = AtomicBool::new(false);
        let finished = AtomicBool::new(false);
        let result = interruptible(&agent, &|| running.load(Ordering::Acquire), |stop| {
            running.store(true, Ordering::Release);
            while !stop() {
                std::thread::yield_now();
            }
            finished.store(true, Ordering::Release);
            Ok(())
        });
        assert_eq!(result.unwrap_err(), "Aborted");
        assert!(finished.load(Ordering::Acquire));
    }
}
