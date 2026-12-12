//! Small Win32 helpers shared by modules.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

/// UTF-16, NUL-terminated.
pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

/// Convert a NUL-terminated UTF-16 buffer to String.
pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Stop Windows from showing "no disk in drive" dialogs for this process.
pub fn suppress_critical_error_dialogs() {
    use windows::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS};
    // SAFETY: plain process-wide flag, no pointers.
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS);
    }
}

/// Identity of a file or folder on disk: (volume serial, file index). Two paths with the same
/// identity are the same physical file (hard link, junction, subst drive...). `None` if it
/// cannot be opened.
pub fn file_id(path: &std::path::Path) -> Option<(u32, u64)> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };
    let w = wide(crate::scan::verbatim(path));
    // SAFETY: NUL-terminated path; the handle is closed before returning.
    unsafe {
        let h = CreateFileW(
            PCWSTR(w.as_ptr()),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
        .ok()?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        let ok = GetFileInformationByHandle(h, &mut info).is_ok();
        let _ = CloseHandle(h);
        ok.then_some((
            info.dwVolumeSerialNumber,
            ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_roundtrip() {
        let w = wide("D:\\ไทย😀");
        assert_eq!(*w.last().unwrap(), 0);
        assert_eq!(from_wide(&w), "D:\\ไทย😀");
        assert_eq!(from_wide(&[0x41, 0, 0x42]), "A");
    }
}
