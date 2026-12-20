#[cfg(windows)]
mod imp {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::PathBuf;
    use std::ptr;
    use std::time::Duration;

    use windows::core::{w, BOOL};
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
        IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT};
    use windows::Win32::UI::Shell::{DragQueryFileW, DROPFILES, HDROP};

    const CF_HDROP_FORMAT: u32 = 15;

    struct ClipboardGuard;

    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    fn open_clipboard(hwnd: Option<isize>) -> Option<ClipboardGuard> {
        let owner = hwnd.map(|value| HWND(value as *mut std::ffi::c_void));
        for _ in 0..8 {
            if unsafe { OpenClipboard(owner) }.is_ok() {
                return Some(ClipboardGuard);
            }
            std::thread::sleep(Duration::from_millis(12));
        }
        None
    }

    fn set_global_bytes(format: u32, bytes: &[u8]) -> bool {
        let Ok(memory) = (unsafe {
            GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len().max(1))
        }) else {
            return false;
        };
        let pointer = unsafe { GlobalLock(memory) };
        if pointer.is_null() {
            let _ = unsafe { GlobalFree(Some(memory)) };
            return false;
        }
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), pointer.cast::<u8>(), bytes.len());
            let _ = GlobalUnlock(memory);
        }
        match unsafe { SetClipboardData(format, Some(HANDLE(memory.0))) } {
            Ok(_) => true,
            Err(_) => {
                let _ = unsafe { GlobalFree(Some(memory)) };
                false
            }
        }
    }

    pub fn write_files(hwnd: Option<isize>, paths: &[PathBuf], cut: bool) -> bool {
        if paths.is_empty() {
            return false;
        }
        let mut wide: Vec<u16> = Vec::new();
        for path in paths {
            let mut text: Vec<u16> = path.as_os_str().encode_wide().collect();
            if text.is_empty() {
                continue;
            }
            wide.append(&mut text);
            wide.push(0);
        }
        if wide.is_empty() {
            return false;
        }
        wide.push(0);

        let header_size = std::mem::size_of::<DROPFILES>();
        let mut payload = vec![0u8; header_size + wide.len() * 2];
        unsafe {
            let header = payload.as_mut_ptr().cast::<DROPFILES>();
            (*header).pFiles = header_size as u32;
            (*header).fNC = BOOL(0);
            (*header).fWide = BOOL(1);
            ptr::copy_nonoverlapping(
                wide.as_ptr().cast::<u8>(),
                payload.as_mut_ptr().add(header_size),
                wide.len() * 2,
            );
        }

        let Some(_guard) = open_clipboard(hwnd) else {
            return false;
        };
        if unsafe { EmptyClipboard() }.is_err() {
            return false;
        }
        if !set_global_bytes(CF_HDROP_FORMAT, &payload) {
            return false;
        }
        let effect_format = unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) };
        if effect_format != 0 {
            let effect: u32 = if cut { 2 } else { 1 };
            let _ = set_global_bytes(effect_format, &effect.to_ne_bytes());
        }
        true
    }

    fn read_drop_effect() -> bool {
        let format = unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) };
        if format == 0 {
            return false;
        }
        let Ok(handle) = (unsafe { GetClipboardData(format) }) else {
            return false;
        };
        if handle.0.is_null() {
            return false;
        }
        let memory = HGLOBAL(handle.0);
        let pointer = unsafe { GlobalLock(memory) };
        if pointer.is_null() {
            return false;
        }
        let effect = unsafe { ptr::read_unaligned(pointer.cast::<u32>()) };
        unsafe {
            let _ = GlobalUnlock(memory);
        }
        effect & 2 != 0
    }

    pub fn read_files() -> Option<(Vec<PathBuf>, bool)> {
        if unsafe { IsClipboardFormatAvailable(CF_HDROP_FORMAT) }.is_err() {
            return None;
        }
        let _guard = open_clipboard(None)?;
        let handle = unsafe { GetClipboardData(CF_HDROP_FORMAT) }.ok()?;
        if handle.0.is_null() {
            return None;
        }
        let drop = HDROP(handle.0);
        let count = unsafe { DragQueryFileW(drop, u32::MAX, None) };
        if count == 0 {
            return None;
        }
        let mut paths = Vec::with_capacity(count as usize);
        for index in 0..count {
            let length = unsafe { DragQueryFileW(drop, index, None) } as usize;
            if length == 0 {
                continue;
            }
            let mut buffer = vec![0u16; length + 1];
            let written = unsafe { DragQueryFileW(drop, index, Some(&mut buffer)) } as usize;
            if written == 0 {
                continue;
            }
            buffer.truncate(written);
            let text = std::ffi::OsString::from_wide(&buffer);
            paths.push(PathBuf::from(text));
        }
        if paths.is_empty() {
            return None;
        }
        Some((paths, read_drop_effect()))
    }

    pub fn clear(hwnd: Option<isize>) {
        if unsafe { IsClipboardFormatAvailable(CF_HDROP_FORMAT) }.is_err() {
            return;
        }
        let Some(_guard) = open_clipboard(hwnd) else {
            return;
        };
        unsafe {
            let _ = EmptyClipboard();
        }
    }

    pub fn sequence() -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::PathBuf;

    pub fn write_files(_hwnd: Option<isize>, _paths: &[PathBuf], _cut: bool) -> bool {
        false
    }
    pub fn read_files() -> Option<(Vec<PathBuf>, bool)> {
        None
    }
    pub fn clear(_hwnd: Option<isize>) {}
    pub fn sequence() -> u32 {
        0
    }
}

pub use imp::{clear, read_files, sequence, write_files};

