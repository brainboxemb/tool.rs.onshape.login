//! Current-user Windows DPAPI vault. No plaintext on disk.
use serde::{Deserialize, Serialize};
use std::{ffi::c_void, fs, path::{Path, PathBuf}, ptr};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

#[derive(Serialize, Deserialize, Clone, Zeroize, ZeroizeOnDrop)]
pub struct Grant {
    pub client_id: String,
    pub client_secret: String,
    pub refresh_token: String,
}

#[repr(C)]
struct Blob { size: u32, data: *mut u8 }

#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(input: *const Blob, description: *const u16, entropy: *const Blob,
        reserved: *mut c_void, prompt: *mut c_void, flags: u32, output: *mut Blob) -> i32;
    fn CryptUnprotectData(input: *const Blob, description: *mut *mut u16, entropy: *const Blob,
        reserved: *mut c_void, prompt: *mut c_void, flags: u32, output: *mut Blob) -> i32;
}
#[link(name = "kernel32")]
extern "system" { fn LocalFree(memory: *mut c_void) -> *mut c_void; }

fn transform(bytes: &mut [u8], decrypt: bool) -> Result<Zeroizing<Vec<u8>>, String> {
    let size = u32::try_from(bytes.len()).map_err(|_| "Invalid vault size.")?;
    let input = Blob { size, data: bytes.as_mut_ptr() };
    let mut output = Blob { size: 0, data: ptr::null_mut() };
    // SAFETY: input and output are valid for the duration of the synchronous call.
    // DPAPI allocates output with LocalAlloc; clear and free it exactly once.
    unsafe {
        let success = if decrypt {
            CryptUnprotectData(&input, ptr::null_mut(), ptr::null(), ptr::null_mut(), ptr::null_mut(), 1, &mut output)
        } else {
            CryptProtectData(&input, ptr::null(), ptr::null(), ptr::null_mut(), ptr::null_mut(), 1, &mut output)
        };
        if success == 0 || output.data.is_null() {
            return Err("Windows credential protection failed.".into());
        }
        let result = Zeroizing::new(std::slice::from_raw_parts(output.data, output.size as usize).to_vec());
        std::slice::from_raw_parts_mut(output.data, output.size as usize).zeroize();
        LocalFree(output.data.cast());
        Ok(result)
    }
}

pub fn path() -> Result<PathBuf, String> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
        .map(|p| p.join("BrainboxOnshapeRust").join("oauth.dpapi"))
        .ok_or_else(|| "LOCALAPPDATA unavailable.".into())
}

pub fn save(path: &Path, grant: &Grant) -> Result<(), String> {
    let mut plain = Zeroizing::new(serde_json::to_vec(grant).map_err(|_| "Vault serialization failed.")?);
    let protected = transform(&mut plain, false)?;
    fs::create_dir_all(path.parent().ok_or("Invalid vault path.")?).map_err(|_| "Vault directory unavailable.")?;
    let temp = path.with_extension("tmp");
    fs::write(&temp, protected.as_slice()).map_err(|_| "Vault write failed.")?;
    fs::rename(&temp, path).map_err(|_| "Vault update failed.")?;
    Ok(())
}

pub fn load(path: &Path) -> Result<Grant, String> {
    let mut data = fs::read(path).map_err(|_| "Vault unavailable.")?;
    let plaintext = transform(&mut data, true)?;
    serde_json::from_slice(&plaintext).map_err(|_| "Invalid stored grant.".into())
}

pub fn forget(path: &Path) -> Result<(), String> {
    for entry in [path.to_path_buf(), path.with_extension("tmp")] {
        match fs::remove_file(entry) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("Could not remove local grant.".into()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dpapi_rotation_and_forget() {
        let path = std::env::temp_dir().join(format!("onshape-login-test-{}", std::process::id())).join("test.dpapi");
        let mut grant = Grant { client_id: "dummy-id".into(), client_secret: "dummy-secret".into(), refresh_token: "dummy-refresh".into() };
        save(&path, &grant).unwrap();
        let bytes = fs::read(&path).unwrap();
        assert!(!bytes.windows(12).any(|w| w == b"dummy-secret"));
        assert_eq!(load(&path).unwrap().refresh_token, "dummy-refresh");
        grant.refresh_token = "rotated".into();
        save(&path, &grant).unwrap();
        assert_eq!(load(&path).unwrap().refresh_token, "rotated");
        forget(&path).unwrap();
        assert!(!path.exists());
        let _ = fs::remove_dir(path.parent().unwrap());
    }
}
