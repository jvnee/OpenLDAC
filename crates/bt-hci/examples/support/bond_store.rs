use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{SystemTime, UNIX_EPOCH};

use bt_hci::inquiry::Address;
use bt_hci::pairing::LinkKey;
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows_sys::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};

const MAX_PROTECTED_KEY: u64 = 4096;

pub(super) struct BondStore {
    path: PathBuf,
    legacy: Option<PathBuf>,
    context: String,
}

impl BondStore {
    pub(super) fn new(controller: Address, peer: Address) -> Result<Self, String> {
        let name = format!("{}-{}", controller.to_hex(), peer.to_hex());
        let file = format!("{name}.key");
        let root = match std::env::var_os("OPENLDAC_BOND_ROOT") {
            Some(root) => PathBuf::from(root),
            None => PathBuf::from(
                std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unavailable")?,
            )
            .join("OpenLDAC")
            .join("bonds"),
        };
        Ok(Self {
            path: root.join(&file),
            legacy: std::env::var_os("OPENLDAC_LEGACY_BONDS")
                .map(|legacy| PathBuf::from(legacy).join(&file)),
            // DPAPI entropy is part of the saved key format, not display branding.
            context: format!("OpenLDAC BR/EDR link key v1 {name}"),
        })
    }

    pub(super) fn load(&self) -> Result<Option<LinkKey>, String> {
        let file = File::open(&self.path).or_else(|error| match &self.legacy {
            Some(legacy) if error.kind() == io::ErrorKind::NotFound => File::open(legacy),
            _ => Err(error),
        });
        let file = match file {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("Open serein bond: {error}")),
        };
        let mut sealed = Vec::new();
        file.take(MAX_PROTECTED_KEY + 1)
            .read_to_end(&mut sealed)
            .map_err(|error| format!("Read serein bond: {error}"))?;
        if sealed.is_empty() || sealed.len() as u64 > MAX_PROTECTED_KEY {
            return Err("Invalid serein bond file size.".into());
        }
        let plaintext = crypt(&mut sealed, &self.context, false)?;
        let bytes = plaintext
            .bytes()
            .try_into()
            .map_err(|_| "Incorrect serein link-key length")?;
        LinkKey::new(bytes)
            .map(Some)
            .map_err(|_| "Invalid serein link key".into())
    }

    pub(super) fn prepare(&self) -> Result<(), String> {
        let folder = self
            .path
            .parent()
            .ok_or("Could not locate the serein bond folder")?;
        fs::create_dir_all(folder).map_err(|error| format!("Prepare serein bond folder: {error}"))
    }

    pub(super) fn save(&self, key: &LinkKey, replace_existing: bool) -> Result<(), String> {
        let mut bytes = *key.as_bytes();
        let sealed = crypt(&mut bytes, &self.context, true);
        bytes.fill(0);
        let sealed = sealed?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let temp = self
            .path
            .with_extension(format!("{}.{}.tmp", std::process::id(), stamp));
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)
            .map_err(|error| format!("Create temporary serein bond: {error}"))?;
        let result = file.write_all(sealed.bytes()).and_then(|_| file.sync_all());
        drop(file);
        let result = result.and_then(|_| move_key(&temp, &self.path, replace_existing));
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result.map_err(|error| format!("Save serein bond: {error}"))
    }
}

fn move_key(from: &Path, to: &Path, replace_existing: bool) -> io::Result<()> {
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    let from = wide(from);
    let to = wide(to);
    let mut flags = MOVEFILE_WRITE_THROUGH;
    if replace_existing {
        flags |= MOVEFILE_REPLACE_EXISTING;
    }
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), flags) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

struct CryptOutput(CRYPT_INTEGER_BLOB);

impl CryptOutput {
    fn bytes(&self) -> &[u8] {
        if self.0.cbData == 0 {
            return &[];
        }
        // Successful DPAPI output is a buffer owned by this wrapper.
        unsafe { std::slice::from_raw_parts(self.0.pbData, self.0.cbData as usize) }
    }
}

impl Drop for CryptOutput {
    fn drop(&mut self) {
        if self.0.pbData.is_null() {
            return;
        }
        // The allocation belongs to DPAPI and is writable through `pbData`.
        unsafe {
            for offset in 0..self.0.cbData as usize {
                self.0.pbData.add(offset).write_volatile(0);
            }
            LocalFree(self.0.pbData.cast());
        }
    }
}

fn crypt(data: &mut [u8], context: &str, protect: bool) -> Result<CryptOutput, String> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_mut_ptr(),
    };
    let mut context = context.as_bytes().to_vec();
    let entropy = CRYPT_INTEGER_BLOB {
        cbData: context.len() as u32,
        pbData: context.as_mut_ptr(),
    };
    let mut output = CryptOutput(CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    });
    // Buffers are kept alive through the noninteractive current-user DPAPI call.
    let result = unsafe {
        if protect {
            CryptProtectData(
                &input,
                null(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output.0,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output.0,
            )
        }
    };
    if result == 0 {
        return Err(format!(
            "Windows DPAPI could not process the serein bond: {}",
            io::Error::last_os_error()
        ));
    }
    if output.0.pbData.is_null() || output.0.cbData == 0 {
        return Err("DPAPI returned an empty serein bond.".into());
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renamed_app_reads_a_bond_encrypted_before_the_rename() {
        let controller = Address::from_hex("010203040506").unwrap();
        let peer = Address::from_hex("111213141516").unwrap();
        let mut store = BondStore::new(controller, peer).unwrap();
        let folder = std::env::temp_dir().join(format!(
            "serein-bond-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&folder).unwrap();
        store.path = folder.join("fixture.key");
        store.legacy = None;
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_file(self.0.join("fixture.key"));
                let _ = fs::remove_dir(&self.0);
            }
        }
        let _cleanup = Cleanup(folder);
        let mut key = [0xc2; 16];
        let protected = crypt(
            &mut key,
            "OpenLDAC BR/EDR link key v1 010203040506-111213141516",
            true,
        )
        .unwrap();
        fs::write(&store.path, protected.bytes()).unwrap();
        assert_eq!(store.load().unwrap().unwrap().as_bytes(), &key);
    }

    #[test]
    fn windows_dpapi_round_trips_only_with_the_matching_bond_context() {
        let mut test_key = [0xc1; 16];
        let protected = crypt(&mut test_key, "serein test bond", true).unwrap();
        let mut ciphertext = protected.bytes().to_vec();
        assert_ne!(ciphertext, test_key);
        assert_eq!(
            crypt(&mut ciphertext, "serein test bond", false)
                .unwrap()
                .bytes(),
            test_key
        );
        assert!(crypt(&mut ciphertext, "Another controller", false).is_err());
    }
}
