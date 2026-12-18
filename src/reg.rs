//! String values under HKLM/HKCU, behind a trait so tests can use a map instead.

use std::collections::BTreeMap;

pub const SYSTEM_FONTS: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts";
pub const USER_FONTS: &str = r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Fonts";

pub trait Reg {
    fn values(&self, key: &str) -> Vec<(String, String)>;
    fn get(&self, key: &str, name: &str) -> Option<String>;
    fn set(&mut self, key: &str, name: &str, value: &str) -> Result<(), String>;
    /// Deleting a value that is not there succeeds.
    fn delete(&mut self, key: &str, name: &str) -> Result<(), String>;
}

#[derive(Default, Debug, Clone, PartialEq)]
pub struct MemReg(pub BTreeMap<(String, String), String>);

impl Reg for MemReg {
    fn values(&self, key: &str) -> Vec<(String, String)> {
        self.0
            .iter()
            .filter(|((k, _), _)| k.eq_ignore_ascii_case(key))
            .map(|((_, n), v)| (n.clone(), v.clone()))
            .collect()
    }

    fn get(&self, key: &str, name: &str) -> Option<String> {
        self.0
            .iter()
            .find(|((k, n), _)| k.eq_ignore_ascii_case(key) && n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    }

    fn set(&mut self, key: &str, name: &str, value: &str) -> Result<(), String> {
        self.0
            .retain(|(k, n), _| !(k.eq_ignore_ascii_case(key) && n.eq_ignore_ascii_case(name)));
        self.0
            .insert((key.to_string(), name.to_string()), value.to_string());
        Ok(())
    }

    fn delete(&mut self, key: &str, name: &str) -> Result<(), String> {
        self.0
            .retain(|(k, n), _| !(k.eq_ignore_ascii_case(key) && n.eq_ignore_ascii_case(name)));
        Ok(())
    }
}

pub struct WinReg;

mod win {
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE,
        REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteValueW,
        RegEnumValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };

    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn split(key: &str) -> Option<(HKEY, &str)> {
        let (root, sub) = key.split_once('\\')?;
        match root.to_ascii_uppercase().as_str() {
            "HKLM" => Some((HKEY_LOCAL_MACHINE, sub)),
            "HKCU" => Some((HKEY_CURRENT_USER, sub)),
            _ => None,
        }
    }

    pub struct Key(HKEY);

    impl Drop for Key {
        fn drop(&mut self) {
            unsafe { RegCloseKey(self.0) };
        }
    }

    pub fn open(key: &str, write: bool) -> Result<Key, String> {
        let (root, sub) = split(key).ok_or_else(|| format!("bad key {key}"))?;
        let sub = wide(sub);
        let mut h: HKEY = std::ptr::null_mut();
        let rc = unsafe {
            if write {
                RegCreateKeyExW(
                    root,
                    sub.as_ptr(),
                    0,
                    std::ptr::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_READ | KEY_SET_VALUE,
                    std::ptr::null(),
                    &mut h,
                    std::ptr::null_mut(),
                )
            } else {
                RegOpenKeyExW(root, sub.as_ptr(), 0, KEY_READ, &mut h)
            }
        };
        if rc == ERROR_SUCCESS {
            Ok(Key(h))
        } else {
            Err(format!("{key}: error {rc}"))
        }
    }

    fn from_wide(buf: &[u16]) -> String {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    }

    pub fn values(k: &Key) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut i = 0;
        let mut cap = 4096;
        loop {
            // 16 383 characters is the registry's own limit for a value name.
            let mut name = vec![0u16; 16_384];
            let mut name_len = name.len() as u32;
            let mut data = vec![0u16; cap];
            let mut data_len = (data.len() * 2) as u32;
            let mut kind = 0;
            let rc = unsafe {
                RegEnumValueW(
                    k.0,
                    i,
                    name.as_mut_ptr(),
                    &mut name_len,
                    std::ptr::null(),
                    &mut kind,
                    data.as_mut_ptr().cast(),
                    &mut data_len,
                )
            };
            if rc == ERROR_MORE_DATA {
                // A long value must not end the listing; read the same index again with room for it.
                cap = data_len as usize / 2 + 1;
                continue;
            }
            if rc != ERROR_SUCCESS {
                break;
            }
            if kind == REG_SZ {
                data.truncate(data_len as usize / 2);
                out.push((from_wide(&name[..name_len as usize]), from_wide(&data)));
            }
            i += 1;
        }
        out
    }

    pub fn get(k: &Key, name: &str) -> Option<String> {
        let name = wide(name);
        let mut data = vec![0u16; 4096];
        let mut len = (data.len() * 2) as u32;
        let mut kind = 0;
        let rc = unsafe {
            RegQueryValueExW(
                k.0,
                name.as_ptr(),
                std::ptr::null(),
                &mut kind,
                data.as_mut_ptr().cast(),
                &mut len,
            )
        };
        (rc == ERROR_SUCCESS && kind == REG_SZ).then(|| {
            data.truncate(len as usize / 2);
            from_wide(&data)
        })
    }

    pub fn set(k: &Key, name: &str, value: &str) -> Result<(), String> {
        let name = wide(name);
        let value = wide(value);
        let rc = unsafe {
            RegSetValueExW(
                k.0,
                name.as_ptr(),
                0,
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        };
        if rc == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("write failed: error {rc}"))
        }
    }

    pub fn delete(k: &Key, name: &str) -> Result<(), String> {
        let name = wide(name);
        let rc = unsafe { RegDeleteValueW(k.0, name.as_ptr()) };
        if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(format!("delete failed: error {rc}"))
        }
    }
}

impl Reg for WinReg {
    fn values(&self, key: &str) -> Vec<(String, String)> {
        win::open(key, false)
            .map(|k| win::values(&k))
            .unwrap_or_default()
    }

    fn get(&self, key: &str, name: &str) -> Option<String> {
        win::open(key, false).ok().and_then(|k| win::get(&k, name))
    }

    fn set(&mut self, key: &str, name: &str, value: &str) -> Result<(), String> {
        win::set(&win::open(key, true)?, name, value)
    }

    fn delete(&mut self, key: &str, name: &str) -> Result<(), String> {
        // A missing key has nothing to delete; a key we can read but not write is a real error.
        if win::open(key, false).is_err() {
            return Ok(());
        }
        win::delete(&win::open(key, true)?, name)
    }
}

pub use win::wide;
