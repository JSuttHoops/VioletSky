//! The OS normally seals the storage key. Untrusted developer installs may
//! use a separate local passphrase or stay entirely in memory. No plaintext fallback.
use crate::http::{Error, Result, STORAGE};
use argon2::{Algorithm, Argon2, Params, Version};
use ring::{
    aead::{self, Aad, LessSafeKey, Nonce, UnboundKey},
    rand::{SecureRandom, SystemRandom},
};
use serde::{de::DeserializeOwned, Serialize};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;
const PREFIX: &[u8] = b"VSK1";
const DAMAGED: Error = Error("Can’t open saved data. The original is unchanged.");
const LOCKED: Error = Error("Unlock VioletOS to restore your session.");
const WRONG: Error = Error("Check your local passphrase and try again.");
const MAX: usize = 8 * 1024 * 1024;
type Key = Zeroizing<[u8; 32]>;

fn sync(file: &File) -> io::Result<()> {
    for delay in [15, 35, 90, 180] {
        match file.sync_all() {
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                std::thread::sleep(std::time::Duration::from_millis(delay))
            }
            other => return other,
        }
    }
    file.sync_all()
}
pub fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let stage = path.with_extension(format!(
        "{}.new",
        path.extension().and_then(|v| v.to_str()).unwrap_or("tmp")
    ));
    let mut f = File::create(&stage)?;
    f.write_all(bytes)?;
    sync(&f)?;
    drop(f);
    fs::rename(&stage, path)?;
    #[cfg(unix)]
    sync(&File::open(
        path.parent()
            .ok_or_else(|| io::Error::other("No data directory"))?,
    )?)?;
    Ok(())
}
pub fn read(path: &Path, limit: usize) -> Result<Option<Vec<u8>>> {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(STORAGE),
    };
    let mut data = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| STORAGE)?;
    if data.len() > limit {
        return Err(DAMAGED);
    }
    Ok(Some(data))
}
fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    SystemRandom::new().fill(&mut bytes).map_err(|_| STORAGE)?;
    Ok(bytes)
}
fn key(bytes: &[u8]) -> Result<LessSafeKey> {
    Ok(LessSafeKey::new(
        UnboundKey::new(&aead::CHACHA20_POLY1305, bytes).map_err(|_| DAMAGED)?,
    ))
}
fn seal(k: &Key, slot: &str, data: &[u8]) -> Result<Vec<u8>> {
    let nonce = random::<12>()?;
    let mut body = Zeroizing::new(data.to_vec());
    key(k.as_ref())?
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(slot.as_bytes()),
            &mut *body,
        )
        .map_err(|_| STORAGE)?;
    Ok([PREFIX, &nonce, &body].concat())
}
fn open(k: &Key, slot: &str, bytes: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    if !bytes.starts_with(PREFIX) || bytes.len() < 32 {
        return Err(DAMAGED);
    }
    let mut body = Zeroizing::new(bytes[16..].to_vec());
    let n = key(k.as_ref())?
        .open_in_place(
            Nonce::try_assume_unique_for_key(&bytes[4..16]).map_err(|_| DAMAGED)?,
            Aad::from(slot.as_bytes()),
            &mut body,
        )
        .map_err(|_| DAMAGED)?
        .len();
    body.truncate(n);
    Ok(body)
}
fn derive(pass: &str, salt: &[u8]) -> Result<Key> {
    if !(10..=256).contains(&pass.len()) || pass.trim().chars().count() < 10 {
        return Err(Error("Choose at least 10 characters."));
    }
    let mut out = Key::default();
    let p = Params::new(19456, 2, 1, Some(32)).map_err(|_| DAMAGED)?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, p)
        .hash_password_into(pass.as_bytes(), salt, out.as_mut())
        .map_err(|_| STORAGE)?;
    Ok(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Memory,
    Device,
    Locked,
    Passphrase,
    Unavailable,
}
pub struct Store {
    dir: PathBuf,
    secret: Option<Key>,
    pub mode: Mode,
}
impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            secret: None,
            mode: Mode::Memory,
        }
    }
    pub(crate) fn directory(&self) -> &Path {
        &self.dir
    }
    pub fn file(&self, name: &str) -> PathBuf {
        debug_assert!(name.bytes().all(|x| x.is_ascii_alphanumeric() || x == b'-'));
        let prefix = if cfg!(feature = "offline-fixtures") {
            "violetsky.test-"
        } else {
            "violetsky."
        };
        self.dir.join(format!("{prefix}{name}"))
    }
    pub fn boot(&mut self) -> Result<Mode> {
        self.secret = None;
        if read(&self.file("local"), 512)?.is_some() {
            self.mode = Mode::Locked;
            return Ok(self.mode);
        }
        self.mode = Mode::Unavailable;
        #[cfg(all(target_arch = "aarch64", target_os = "linux"))]
        {
            use violet::credential_vault as vault;
            let path = self.file("key");
            // An unused wrapper from a previous sideload is bound to that exact
            // binary. Only reuse an existing key when there is saved state.
            let saved = read(&self.file("sessions"), MAX)?.is_some();
            let key = if saved {
                let bytes = read(&path, 512)?.ok_or(DAMAGED)?;
                let wrapper = bytes.as_slice().try_into().map_err(|_| DAMAGED)?;
                Key::new(
                    vault::unwrap_or_migrate("account", wrapper, |w| replace(&path, w))
                        .map_err(|_| LOCKED)?,
                )
            } else {
                let secret = Key::new(random()?);
                let Ok(wrapper) = vault::wrap("account", &secret) else {
                    self.mode = Mode::Memory;
                    return Ok(self.mode);
                };
                replace(&path, &wrapper).map_err(|_| STORAGE)?;
                secret
            };
            self.secret = Some(key);
            self.mode = Mode::Device;
        }
        #[cfg(not(all(target_arch = "aarch64", target_os = "linux")))]
        {
            if read(&self.file("key"), 512)?.is_some() {
                return Err(LOCKED);
            }
            self.mode = Mode::Memory
        }
        Ok(self.mode)
    }
    /// Local, explicit recovery only. A failed vault open never triggers erasure.
    pub fn forget(&mut self) -> Result<()> {
        self.lock();
        let prefix = self.file("drafts-");
        let Some(head) = prefix.file_name().and_then(|s| s.to_str()) else {
            return Err(STORAGE);
        };
        // A broken wrapper may prevent enumerating owners via the session index.
        // Remove only this build's exact account draft names.
        let mut slots = Vec::new();
        if let Ok(entries) = fs::read_dir(&self.dir) {
            for entry in entries.flatten() {
                let file = entry.file_name();
                if let Some(suffix) = file
                    .to_str()
                    .and_then(|s| s.strip_prefix(head))
                    .filter(|s| s.len() == 24 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                {
                    slots.push(format!("drafts-{suffix}"));
                }
            }
        }
        for slot in slots {
            self.remove(&slot)?
        }
        for slot in [
            "timeline", "signin", "return", "sessions", "local", "key", "playback",
        ] {
            self.remove(slot)?
        }
        Ok(())
    }
    pub fn lock(&mut self) {
        self.secret = None;
        if self.mode == Mode::Passphrase {
            self.mode = Mode::Locked
        } else if self.mode == Mode::Device {
            self.mode = Mode::Unavailable
        }
    }
    pub fn unlock(&mut self, pass: &str) -> Result<()> {
        if self.mode != Mode::Locked {
            return Err(LOCKED);
        }
        let bytes = read(&self.file("local"), 512)?.ok_or(DAMAGED)?;
        if bytes.len() != 80 {
            return Err(DAMAGED);
        }
        let k = derive(pass, &bytes[..16])?;
        let plain = open(&k, "account key", &bytes[16..]).map_err(|_| WRONG)?;
        self.secret = Some(Key::new(plain.as_slice().try_into().map_err(|_| DAMAGED)?));
        self.mode = Mode::Passphrase;
        Ok(())
    }
    pub fn enable(&mut self, pass: &str) -> Result<()> {
        if self.mode != Mode::Memory {
            return Err(LOCKED);
        }
        for name in ["local", "sessions"] {
            if read(&self.file(name), MAX)?.is_some() {
                return Err(LOCKED);
            }
        }
        let salt = random::<16>()?;
        let secret = Key::new(random()?);
        let k = derive(pass, &salt)?;
        let mut bytes = salt.to_vec();
        bytes.extend(seal(&k, "account key", secret.as_ref())?);
        replace(&self.file("local"), &bytes).map_err(|_| STORAGE)?;
        self.secret = Some(secret);
        self.mode = Mode::Passphrase;
        Ok(())
    }
    pub fn save<T: Serialize>(&self, name: &str, value: &T) -> Result<()> {
        let k = self.secret.as_ref().ok_or(LOCKED)?;
        let bytes = Zeroizing::new(serde_json::to_vec(value).map_err(|_| STORAGE)?);
        if bytes.len() > MAX - 32 {
            return Err(STORAGE);
        }
        replace(&self.file(name), &seal(k, name, &bytes)?).map_err(|_| STORAGE)
    }
    pub fn load<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        let k = self.secret.as_ref().ok_or(LOCKED)?;
        let Some(bytes) = read(&self.file(name), MAX)? else {
            return Ok(None);
        };
        let plaintext = open(k, name, &bytes)?;
        Ok(Some(
            serde_json::from_slice(&plaintext).map_err(|_| DAMAGED)?,
        ))
    }
    pub fn unlocked(&self) -> bool {
        self.secret.is_some()
    }
    pub fn remove(&self, name: &str) -> Result<()> {
        match fs::remove_file(self.file(name)) {
            Ok(()) => {
                #[cfg(unix)]
                sync(&File::open(&self.dir).map_err(|_| STORAGE)?).map_err(|_| STORAGE)?;
                Ok(())
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(STORAGE),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn record_sealing_binds_location_and_refuses_corruption() {
        let key = Key::new(random().unwrap());
        let mut bytes = seal(&key, "sessions", b"sample").unwrap();
        assert_ne!(bytes, seal(&key, "sessions", b"sample").unwrap());
        assert!(open(&key, "wrong", &bytes).is_err());
        assert_eq!(&*open(&key, "sessions", &bytes).unwrap(), b"sample");
        bytes[17] ^= 32;
        assert!(open(&key, "sessions", &bytes).is_err());
        assert!(open(&key, "sessions", &bytes[..12]).is_err());
    }
    #[test]
    fn restart_and_relock_with_no_plaintext_fallback() {
        let path = std::env::temp_dir().join(format!(
            "violetsky-test-{}",
            u64::from_le_bytes(random().unwrap())
        ));
        fs::create_dir(&path).unwrap();
        let mut s = Store::new(&path);
        assert_eq!(s.boot().unwrap(), Mode::Memory);
        assert!(s.save("sessions", &"sample").is_err());
        assert!(!s.file("sessions").exists());
        s.enable("test passphrase").unwrap();
        s.save("sessions", &"private field").unwrap();
        assert!(
            !String::from_utf8_lossy(&fs::read(s.file("sessions")).unwrap())
                .contains("private field")
        );
        s.lock();
        assert!(s.load::<String>("sessions").is_err());
        let mut s = Store::new(&path);
        assert_eq!(s.boot().unwrap(), Mode::Locked);
        assert!(s.unlock("different passphrase").is_err());
        s.unlock("test passphrase").unwrap();
        assert_eq!(
            s.load::<String>("sessions").unwrap().unwrap(),
            "private field"
        );
        s.remove("sessions").unwrap();
        s.remove("local").unwrap();
        fs::remove_dir(path).unwrap();
    }
}
