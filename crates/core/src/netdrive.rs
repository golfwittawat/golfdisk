//! Network drives (T-C7): list, map, disconnect through Windows' own WNet API.
//! Passwords go straight to Windows and are wiped from memory afterwards; GolfDisk never
//! writes a password anywhere (no settings, no log, no error text).

use crate::drives::{list_drives_timeout, DriveKind};
use crate::i18n::Lang;
use crate::winutil::wide;
use std::time::Duration;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{HANDLE, WIN32_ERROR};
use windows::Win32::NetworkManagement::WNet::{
    WNetAddConnection2W, WNetCancelConnection2W, WNetCloseEnum, WNetEnumResourceW, WNetOpenEnumW,
    CONNECT_TEMPORARY, CONNECT_UPDATE_PROFILE, NETRESOURCEW, NET_CONNECT_FLAGS, NET_RESOURCE_SCOPE,
    RESOURCETYPE_DISK, RESOURCEUSAGE_ALL, RESOURCE_CONNECTED, RESOURCE_REMEMBERED,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetStatus {
    /// The share answers.
    Ok,
    /// Mapped (or remembered) but the server does not answer / is not connected.
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetDrive {
    pub letter: char,
    /// `\\server\share`
    pub remote: String,
    pub provider: String,
    pub status: NetStatus,
    /// Will be reconnected at the next sign-in.
    pub remembered: bool,
}

/// Windows error from a WNet call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetError {
    pub code: u32,
}

impl NetError {
    /// Short message in the user's language. Unknown codes show the number.
    pub fn message(&self, lang: Lang) -> String {
        let (th, en) = match self.code {
            5 => ("ไม่มีสิทธิ์เข้าถึง", "Access denied"),
            53 => ("ไม่พบเครื่องหรือเส้นทางเครือข่าย", "Network path not found"),
            55 => (
                "อุปกรณ์เครือข่ายไม่พร้อมใช้งาน",
                "Network device is no longer available",
            ),
            64 => (
                "การเชื่อมต่อเครือข่ายถูกตัด",
                "The network name is no longer available",
            ),
            67 => (
                "ไม่พบชื่อแชร์บนเครื่องปลายทาง",
                "Share name not found on the server",
            ),
            85 => ("อักษรไดรฟ์นี้ถูกใช้อยู่แล้ว", "That drive letter is already in use"),
            86 | 1326 => ("ชื่อผู้ใช้หรือรหัสผ่านไม่ถูกต้อง", "Wrong user name or password"),
            1202 => (
                "อักษรไดรฟ์นี้ถูกจำไว้ก่อนแล้ว",
                "That drive letter is already remembered",
            ),
            1203 | 1222 => ("ไม่พบเครือข่ายหรือเส้นทางไม่ถูกต้อง", "No network or bad path"),
            1219 => (
                "มีการเชื่อมต่อกับเครื่องนี้ด้วยผู้ใช้อื่นอยู่แล้ว ตัดการเชื่อมต่อเดิมก่อน",
                "Already connected to this server as another user; disconnect that first",
            ),
            1231 => (
                "เข้าถึงเครือข่ายปลายทางไม่ได้",
                "Network location cannot be reached",
            ),
            1244 => ("ยังไม่ได้ยืนยันตัวตน", "Not authenticated"),
            1311 => ("ไม่มีเซิร์ฟเวอร์ล็อกอินให้ใช้", "No logon server available"),
            1331 => ("บัญชีถูกปิดใช้งาน", "Account is disabled"),
            1909 => ("บัญชีถูกล็อก", "Account is locked out"),
            2250 => ("ไดรฟ์นี้ไม่ได้เชื่อมต่ออยู่", "This drive is not connected"),
            2401 => (
                "มีไฟล์เปิดค้างอยู่ ตัดการเชื่อมต่อไม่ได้",
                "Open files prevent disconnecting",
            ),
            2404 => ("ไดรฟ์กำลังถูกใช้งาน", "The drive is in use"),
            _ => {
                return match lang {
                    Lang::Th => format!("ผิดพลาด (รหัส {})", self.code),
                    Lang::En => format!("Error (code {})", self.code),
                }
            }
        };
        match lang {
            Lang::Th => th.into(),
            Lang::En => en.into(),
        }
    }
}

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message(Lang::En))
    }
}

impl std::error::Error for NetError {}

fn check(e: WIN32_ERROR) -> Result<(), NetError> {
    if e.0 == 0 {
        Ok(())
    } else {
        Err(NetError { code: e.0 })
    }
}

/// Drive letters that are really free, Z down to D. A letter is NOT free when Windows has a
/// drive on it, or a connection saved for it (even one that is currently unavailable): such
/// saved mappings do not show up in `GetLogicalDrives`, and reusing them would destroy the user's setup.
pub fn free_letters() -> Vec<char> {
    use windows::Win32::Storage::FileSystem::GetLogicalDrives;
    // SAFETY: no arguments.
    let mask = unsafe { GetLogicalDrives() };
    let mut taken: Vec<char> = Vec::new();
    for scope in [RESOURCE_CONNECTED, RESOURCE_REMEMBERED] {
        taken.extend(enumerate(scope).into_iter().map(|(l, _, _)| l));
    }
    ('D'..='Z')
        .rev()
        .filter(|c| mask & (1 << (*c as u8 - b'A')) == 0 && !taken.contains(c))
        .collect()
}

/// Every mapped (connected or remembered) network drive, in letter order.
pub fn list_net_drives() -> Vec<NetDrive> {
    let mut out: Vec<NetDrive> = Vec::new();
    for (scope, remembered) in [(RESOURCE_CONNECTED, false), (RESOURCE_REMEMBERED, true)] {
        for (letter, remote, provider) in enumerate(scope) {
            match out.iter_mut().find(|d| d.letter == letter) {
                Some(d) => d.remembered |= remembered,
                None => out.push(NetDrive {
                    letter,
                    remote,
                    provider,
                    status: NetStatus::Unavailable,
                    remembered,
                }),
            }
        }
    }
    // A dead server must not freeze the list: ask Windows with a time limit.
    if !out.is_empty() {
        let drives = list_drives_timeout(Duration::from_secs(3));
        for d in &mut out {
            let ready = drives
                .iter()
                .any(|x| x.letter == d.letter && x.kind == DriveKind::Network && x.ready);
            d.status = if ready {
                NetStatus::Ok
            } else {
                NetStatus::Unavailable
            };
        }
    }
    out.sort_by_key(|d| d.letter);
    out
}

fn enumerate(scope: NET_RESOURCE_SCOPE) -> Vec<(char, String, String)> {
    let mut found = Vec::new();
    let mut h = HANDLE::default();
    // SAFETY: valid out-pointer for the handle.
    let rc = unsafe { WNetOpenEnumW(scope, RESOURCETYPE_DISK, RESOURCEUSAGE_ALL, None, &mut h) };
    if rc.0 != 0 {
        return found;
    }
    // u64 buffer keeps the NETRESOURCEW array aligned.
    let mut buf = vec![0u64; 16 * 1024 / 8];
    loop {
        let mut count = u32::MAX;
        let mut size = (buf.len() * 8) as u32;
        // SAFETY: buffer and size describe the same allocation.
        let rc = unsafe { WNetEnumResourceW(h, &mut count, buf.as_mut_ptr() as *mut _, &mut size) };
        match rc.0 {
            0 => {
                let items = buf.as_ptr() as *const NETRESOURCEW;
                for i in 0..count as usize {
                    // SAFETY: Windows filled `count` entries; strings live inside `buf`.
                    let r = unsafe { &*items.add(i) };
                    let local = pwstr_to_string(r.lpLocalName);
                    let b = local.as_bytes();
                    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
                        found.push((
                            (b[0] as char).to_ascii_uppercase(),
                            pwstr_to_string(r.lpRemoteName),
                            pwstr_to_string(r.lpProvider),
                        ));
                    }
                }
            }
            234 => buf.resize((size as usize).div_ceil(8) + 8, 0), // ERROR_MORE_DATA
            _ => break,                                            // 259 = no more items
        }
    }
    // SAFETY: handle came from WNetOpenEnumW.
    unsafe {
        let _ = WNetCloseEnum(h);
    }
    found
}

fn pwstr_to_string(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: Windows returns NUL-terminated strings.
    unsafe { p.to_string().unwrap_or_default() }
}

/// Map `letter:` to `remote` (`\\server\share`). With `user`/`password` None Windows uses the
/// signed-in account. `remember` reconnects at the next sign-in.
pub fn map_drive(
    letter: char,
    remote: &str,
    user: Option<&str>,
    password: Option<&str>,
    remember: bool,
) -> Result<(), NetError> {
    let local = wide(format!("{}:", letter.to_ascii_uppercase()));
    let mut remote_w = wide(remote.trim_end_matches('\\'));
    let mut local_w = local;
    let nr = NETRESOURCEW {
        dwType: RESOURCETYPE_DISK,
        lpLocalName: PWSTR(local_w.as_mut_ptr()),
        lpRemoteName: PWSTR(remote_w.as_mut_ptr()),
        ..Default::default()
    };
    let mut user_w = user.filter(|u| !u.is_empty()).map(wide);
    let mut pass_w = password.filter(|p| !p.is_empty()).map(wide);
    let flags: NET_CONNECT_FLAGS = if remember {
        CONNECT_UPDATE_PROFILE
    } else {
        CONNECT_TEMPORARY
    };
    let pw_ptr = pass_w
        .as_ref()
        .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));
    let user_ptr = user_w
        .as_ref()
        .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));
    // SAFETY: all pointers refer to live NUL-terminated buffers for the duration of the call.
    let rc = unsafe { WNetAddConnection2W(&nr, pw_ptr, user_ptr, flags) };
    // wipe the password copy
    if let Some(p) = pass_w.as_mut() {
        p.iter_mut().for_each(|c| *c = 0);
    }
    if let Some(u) = user_w.as_mut() {
        u.iter_mut().for_each(|c| *c = 0);
    }
    check(rc)
}

/// Disconnect `letter:` and forget it (removes the saved mapping too). Only call this for a
/// drive the user asked to disconnect. `force` disconnects even with open files.
pub fn disconnect(letter: char, force: bool) -> Result<(), NetError> {
    let local = wide(format!("{}:", letter.to_ascii_uppercase()));
    // SAFETY: NUL-terminated buffer outlives the call.
    let rc =
        unsafe { WNetCancelConnection2W(PCWSTR(local.as_ptr()), CONNECT_UPDATE_PROFILE, force) };
    check(rc)
}

#[cfg(test)]
mod tests;
