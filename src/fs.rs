use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering as AtomicOrdering};

use walkdir::WalkDir;

use crate::model::{
    DriveInfo, DriveKind, Entry, NetworkItem, NetworkItemKind, QuickIcon, QuickLink, SortKey,
};

pub fn read_dir(path: &Path) -> io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for item in fs::read_dir(path)? {
        let Ok(item) = item else { continue };
        let name = item.file_name().to_string_lossy().to_string();
        let Ok(md) = item.metadata() else { continue };
        let is_dir = md.is_dir();
        out.push(Entry {
            path: item.path(),
            name,
            is_dir,
            size: if is_dir { 0 } else { md.len() },
            created: md.created().ok(),
            modified: md.modified().ok(),
            hidden: is_hidden(&md),
        });
    }
    Ok(out)
}

#[cfg(windows)]
fn is_hidden(md: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
    md.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0
}

#[cfg(not(windows))]
fn is_hidden(md: &fs::Metadata) -> bool {
    md.file_name()
        .map(|n| n.to_string_lossy().starts_with('.'))
        .unwrap_or(false)
}

pub fn sort_entries(entries: &mut [Entry], key: SortKey, asc: bool) {
    entries.sort_by(|a, b| compare(a, b, key, asc));
}

pub fn compare(a: &Entry, b: &Entry, key: SortKey, asc: bool) -> Ordering {
    let dirs = b.is_dir.cmp(&a.is_dir);
    if dirs != Ordering::Equal {
        return dirs;
    }
    let ord = match key {
        SortKey::Name => nat_cmp(&a.name, &b.name),
        SortKey::Modified => a.modified.cmp(&b.modified),
        SortKey::Created => a.created.cmp(&b.created),
        SortKey::Kind => a.type_name().cmp(&b.type_name()).then_with(|| nat_cmp(&a.name, &b.name)),
        SortKey::Size => a.size.cmp(&b.size).then_with(|| nat_cmp(&a.name, &b.name)),
    };
    if asc {
        ord
    } else {
        ord.reverse()
    }
}

fn split_run(s: &str) -> (bool, &str) {
    let Some(first) = s.chars().next() else {
        return (false, "");
    };
    let digits = first.is_ascii_digit();
    let mut end = 0;
    for c in s.chars() {
        if c.is_ascii_digit() != digits {
            break;
        }
        end += c.len_utf8();
    }
    (digits, &s[..end])
}

pub fn nat_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a, b);
    loop {
        if a.is_empty() || b.is_empty() {
            return a.len().cmp(&b.len());
        }
        let (a_digit, a_run) = split_run(a);
        let (b_digit, b_run) = split_run(b);
        let ord = if a_digit && b_digit {
            let an = a_run.trim_start_matches('0');
            let bn = b_run.trim_start_matches('0');
            an.len().cmp(&bn.len()).then_with(|| an.cmp(bn))
        } else {
            a_run.to_lowercase().cmp(&b_run.to_lowercase())
        };
        if ord != Ordering::Equal {
            return ord;
        }
        a = &a[a_run.len()..];
        b = &b[b_run.len()..];
    }
}

pub fn pinned_store() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(|base| PathBuf::from(base).join("provodnik").join("quick_access.txt"))
}

pub fn load_pinned() -> Vec<PathBuf> {
    let Some(store) = pinned_store() else {
        return Vec::new();
    };
    let Ok(text) = fs::read_to_string(store) else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .collect()
}

pub fn save_pinned(paths: &[PathBuf]) {
    let Some(store) = pinned_store() else {
        return;
    };
    if let Some(parent) = store.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut lines = Vec::new();
    for path in paths {
        lines.push(path.display().to_string());
    }
    let _ = fs::write(store, lines.join("\n"));
}

#[derive(Clone, Debug)]
pub struct AppSettings {
    pub dark_theme: bool,
    pub accent_index: usize,
    pub start_folder: Option<PathBuf>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            dark_theme: true,
            accent_index: 0,
            start_folder: None,
        }
    }
}

pub fn settings_store() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(|base| PathBuf::from(base).join("provodnik").join("settings.txt"))
}

pub fn load_settings() -> AppSettings {
    let mut settings = AppSettings::default();
    let Some(store) = settings_store() else {
        return settings;
    };
    let Ok(text) = fs::read_to_string(store) else {
        return settings;
    };
    for line in text.lines() {
        let Some((key, value)) = line.trim().split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "theme" => settings.dark_theme = !value.eq_ignore_ascii_case("light"),
            "accent" => {
                if let Ok(index) = value.parse::<usize>() {
                    settings.accent_index = index;
                }
            }
            "start_folder" => {
                settings.start_folder = (!value.is_empty()).then(|| PathBuf::from(value));
            }
            _ => {}
        }
    }
    settings
}

pub fn save_settings(settings: &AppSettings) {
    let Some(store) = settings_store() else {
        return;
    };
    if let Some(parent) = store.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut lines = vec![
        format!(
            "theme={}",
            if settings.dark_theme { "dark" } else { "light" }
        ),
        format!("accent={}", settings.accent_index),
    ];
    if let Some(path) = &settings.start_folder {
        lines.push(format!("start_folder={}", path.display()));
    }
    let _ = fs::write(store, lines.join("\n"));
}

pub fn recent_store() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(|base| PathBuf::from(base).join("provodnik").join("recent.txt"))
}

pub fn load_recent() -> Vec<PathBuf> {
    let Some(store) = recent_store() else {
        return Vec::new();
    };
    let Ok(text) = fs::read_to_string(store) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let path = PathBuf::from(line);
        if !path.exists() || paths.iter().any(|existing| same_path(existing, &path)) {
            continue;
        }
        paths.push(path);
        if paths.len() >= 20 {
            break;
        }
    }
    paths
}

pub fn save_recent(paths: &[PathBuf]) {
    let Some(store) = recent_store() else {
        return;
    };
    if let Some(parent) = store.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let lines: Vec<String> = paths.iter().map(|path| path.display().to_string()).collect();
    let _ = fs::write(store, lines.join("\n"));
}

pub fn quick_links() -> Vec<QuickLink> {
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\"));
    let mut links = vec![QuickLink::new("Главная", home.clone(), QuickIcon::Home)];
    let items = [
        ("Рабочий стол", "Desktop", QuickIcon::Desktop),
        ("Загрузки", "Downloads", QuickIcon::Downloads),
        ("Документы", "Documents", QuickIcon::Documents),
        ("Изображения", "Pictures", QuickIcon::Pictures),
        ("Музыка", "Music", QuickIcon::Music),
        ("Видео", "Videos", QuickIcon::Videos),
    ];
    for (label, sub, icon) in items {
        let path = home.join(sub);
        if path.exists() {
            links.push(QuickLink::new(label, path, icon));
        }
    }
    links
}

#[cfg(windows)]
mod win_drive {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetVolumeInformationW(
            root: *const u16,
            volume: *mut u16,
            volume_size: u32,
            serial: *mut u32,
            max_len: *mut u32,
            flags: *mut u32,
            fs_name: *mut u16,
            fs_size: u32,
        ) -> i32;
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            free_available: *mut u64,
            total: *mut u64,
            total_free: *mut u64,
        ) -> i32;
    }

    #[link(name = "mpr")]
    extern "system" {
        fn WNetGetConnectionW(local: *const u16, remote: *mut u16, length: *mut u32) -> u32;
    }

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    }

    fn wide_str(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn utf16(buffer: &[u16]) -> String {
        let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..end])
    }

    pub fn logical_drives() -> u32 {
        unsafe { GetLogicalDrives() }
    }

    pub fn drive_type(path: &Path) -> u32 {
        let root = wide(path);
        unsafe { GetDriveTypeW(root.as_ptr()) }
    }

    pub fn volume_info(path: &Path) -> Option<(String, String)> {
        let root = wide(path);
        let mut volume = [0u16; 261];
        let mut file_system = [0u16; 32];
        let ok = unsafe {
            GetVolumeInformationW(
                root.as_ptr(),
                volume.as_mut_ptr(),
                volume.len() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                file_system.as_mut_ptr(),
                file_system.len() as u32,
            )
        };
        if ok == 0 {
            None
        } else {
            Some((utf16(&volume), utf16(&file_system)))
        }
    }

    pub fn free_space(path: &Path) -> Option<(u64, u64)> {
        let root = wide(path);
        let mut available = 0u64;
        let mut total = 0u64;
        let mut total_free = 0u64;
        let ok = unsafe {
            GetDiskFreeSpaceExW(root.as_ptr(), &mut available, &mut total, &mut total_free)
        };
        if ok == 0 {
            None
        } else {
            Some((total, total_free))
        }
    }

    pub fn network_connection(path: &Path) -> Option<String> {
        let text = path.to_string_lossy();
        let local_name = text.trim_end_matches(['\\', '/']);
        let local = wide_str(local_name);
        let mut remote = [0u16; 1024];
        let mut length = remote.len() as u32;
        let code = unsafe { WNetGetConnectionW(local.as_ptr(), remote.as_mut_ptr(), &mut length) };
        if code == 0 {
            let value = utf16(&remote);
            if value.is_empty() {
                None
            } else {
                Some(value)
            }
        } else {
            None
        }
    }
}

fn kind_from_raw(raw: u32) -> DriveKind {
    match raw {
        2 => DriveKind::Removable,
        3 => DriveKind::Fixed,
        4 => DriveKind::Network,
        5 => DriveKind::CdRom,
        6 => DriveKind::Ram,
        _ => DriveKind::Unknown,
    }
}

#[cfg(windows)]
pub fn drive_roots() -> Vec<DriveInfo> {
    let mask = win_drive::logical_drives();
    let mut out = Vec::new();
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let path = PathBuf::from(format!("{letter}:\\"));
        let kind = kind_from_raw(win_drive::drive_type(&path));
        out.push(DriveInfo {
            path,
            letter,
            label: String::new(),
            file_system: String::new(),
            kind,
            total: 0,
            free: 0,
            unc: None,
            available: true,
            ready: false,
        });
    }
    out
}

#[cfg(not(windows))]
pub fn drive_roots() -> Vec<DriveInfo> {
    vec![DriveInfo {
        path: PathBuf::from("/"),
        letter: '/',
        label: "Файловая система".into(),
        file_system: String::new(),
        kind: DriveKind::Fixed,
        total: 0,
        free: 0,
        unc: None,
        available: true,
        ready: true,
    }]
}

pub fn load_drive_details(drive: &mut DriveInfo) {
    #[cfg(not(windows))]
    return;

    #[cfg(windows)]
    {
        if drive.kind == DriveKind::Network {
            drive.unc = win_drive::network_connection(&drive.path);
            if let Some((label, file_system)) = win_drive::volume_info(&drive.path) {
                drive.label = if label.is_empty() {
                    drive
                        .unc
                        .as_deref()
                        .and_then(|unc| unc.rsplit('\\').next())
                        .unwrap_or_default()
                        .to_string()
                } else {
                    label
                };
                drive.file_system = file_system;
                drive.available = true;
                if let Some((total, free)) = win_drive::free_space(&drive.path) {
                    drive.total = total;
                    drive.free = free;
                }
            } else {
                drive.available = false;
            }
            return;
        }

        match win_drive::volume_info(&drive.path) {
            Some((label, file_system)) => {
                drive.label = label;
                drive.file_system = file_system;
                drive.available = true;
            }
            None => {
                drive.available = false;
            }
        }
        if let Some((total, free)) = win_drive::free_space(&drive.path) {
            drive.total = total;
            drive.free = free;
        }
    }
}



pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["Б", "КБ", "МБ", "ГБ", "ТБ"];
    if bytes == 0 {
        return "0 Б".into();
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} Б")
    } else if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

pub fn format_time(time: Option<std::time::SystemTime>) -> String {
    let Some(time) = time else {
        return "—".into();
    };
    let dt: chrono::DateTime<chrono::Local> = time.into();
    dt.format("%d.%m.%Y %H:%M").to_string()
}

#[cfg(windows)]
pub fn set_attributes(
    path: &Path,
    readonly: bool,
    hidden: bool,
    archive: bool,
    system: bool,
) -> bool {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileAttributesW(name: *const u16) -> u32;
        fn SetFileAttributesW(name: *const u16, attributes: u32) -> i32;
    }
    const INVALID: u32 = 0xFFFF_FFFF;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let current = GetFileAttributesW(wide.as_ptr());
        if current == INVALID {
            return false;
        }
        let mut flags = current;
        for (bit, on) in [(0x1, readonly), (0x2, hidden), (0x4, system), (0x20, archive)] {
            if on {
                flags |= bit;
            } else {
                flags &= !bit;
            }
        }
        SetFileAttributesW(wide.as_ptr(), flags) != 0
    }
}

#[cfg(not(windows))]
pub fn set_attributes(
    _path: &Path,
    _readonly: bool,
    _hidden: bool,
    _archive: bool,
    _system: bool,
) -> bool {
    false
}

#[cfg(windows)]
pub fn share_path(path: &Path) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let target = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let raw = target.display().to_string();
    let target_text = if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else {
        raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string()
    };
    if target_text.starts_with("\\\\") {
        return Some(target_text);
    }
    let drive = target_text.get(..3)?;
    let output = std::process::Command::new("net")
        .arg("share")
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let computer = std::env::var("COMPUTERNAME").ok()?;
    let lower_target = target_text.to_lowercase();
    let lower_drive = drive.to_lowercase();
    let mut best: Option<(usize, String)> = None;
    for line in text.lines() {
        let Some(index) = line.find(drive).or_else(|| line.find(&lower_drive)) else {
            continue;
        };
        let Some(name) = line[..index].split_whitespace().next() else {
            continue;
        };
        if name.ends_with('$') {
            continue;
        }
        let mut shared = line[index..].trim_end();
        if let Some((head, _)) = shared.split_once("  ") {
            shared = head;
        }
        let shared = shared.trim_end_matches('\\');
        if shared.is_empty() {
            continue;
        }
        let lower_shared = shared.to_lowercase();
        let inside = lower_target == lower_shared
            || lower_target.starts_with(&format!("{lower_shared}\\"));
        if !inside {
            continue;
        }
        let relative = target_text[shared.len()..].trim_start_matches('\\');
        let unc = if relative.is_empty() {
            format!("\\\\{computer}\\{name}")
        } else {
            format!("\\\\{computer}\\{name}\\{relative}")
        };
        if best.as_ref().is_none_or(|(len, _)| shared.len() > *len) {
            best = Some((shared.len(), unc));
        }
    }
    best.map(|(_, unc)| unc)
}

#[cfg(not(windows))]
pub fn share_path(path: &Path) -> Option<String> {
    path.to_str()
        .filter(|text| text.starts_with("\\\\"))
        .map(str::to_string)
}

#[cfg(windows)]
pub fn security_entries(path: &Path) -> Vec<String> {
    use std::os::windows::process::CommandExt;
    let Ok(output) = std::process::Command::new("icacls")
        .arg(path)
        .creation_flags(0x0800_0000)
        .output()
    else {
        return Vec::new();
    };
    decode_cp866(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| line.contains(":("))
        .take(12)
        .map(str::to_string)
        .collect()
}

fn decode_cp866(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &byte in bytes {
        let ch = match byte {
            0x00..=0x7F => byte as char,
            0x80..=0x9F => char::from_u32(0x410 + u32::from(byte - 0x80)).unwrap_or('?'),
            0xA0..=0xAF => char::from_u32(0x430 + u32::from(byte - 0xA0)).unwrap_or('?'),
            0xE0..=0xEF => char::from_u32(0x440 + u32::from(byte - 0xE0)).unwrap_or('?'),
            0xF0 => 'Ё',
            0xF1 => 'ё',
            _ => '·',
        };
        out.push(ch);
    }
    out
}

#[cfg(not(windows))]
pub fn security_entries(_path: &Path) -> Vec<String> {
    Vec::new()
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    if let (Ok(a), Ok(b)) = (a.canonicalize(), b.canonicalize()) {
        return a == b;
    }
    #[cfg(windows)]
    {
        let a = a.to_string_lossy();
        let b = b.to_string_lossy();
        a.trim_end_matches(['\\', '/'])
            .eq_ignore_ascii_case(b.trim_end_matches(['\\', '/']))
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
fn volume_key(path: &Path) -> Option<String> {
    let normalized = path
        .canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .to_lowercase();
    let text = if let Some(rest) = normalized.strip_prefix(r"\\?\unc\") {
        format!(r"\\{rest}")
    } else {
        normalized
            .strip_prefix(r"\\?\")
            .unwrap_or(&normalized)
            .to_string()
    };
    Path::new(&text).components().find_map(|component| match component {
        std::path::Component::Prefix(prefix) => {
            Some(prefix.as_os_str().to_string_lossy().to_lowercase())
        }
        _ => None,
    })
}

#[cfg(not(windows))]
fn volume_key(path: &Path) -> Option<String> {
    path.canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .components()
        .next()
        .map(|component| component.as_os_str().to_string_lossy().to_lowercase())
}

pub fn same_volume(a: &Path, b: &Path) -> bool {
    match (volume_key(a), volume_key(b)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

pub fn remove_any(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

pub fn system_info(drives: &[DriveInfo]) -> Vec<(String, String)> {
    let env = |key: &str| {
        std::env::var(key)
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    };
    let mut rows: Vec<(String, String)> = Vec::new();
    if let Some(name) = env("COMPUTERNAME") {
        rows.push(("Компьютер".into(), name));
    }
    if let Some(user) = env("USERNAME") {
        rows.push(("Пользователь".into(), user));
    }
    if let Some(version) = windows_version() {
        rows.push(("Система".into(), version));
    }
    if let Some(cpu) = env("PROCESSOR_IDENTIFIER") {
        let cpu = cpu.split_whitespace().collect::<Vec<_>>().join(" ");
        rows.push(("Процессор".into(), cpu));
    }
    if let Some(cores) = env("NUMBER_OF_PROCESSORS") {
        rows.push(("Логических процессоров".into(), cores));
    }
    if let Some(arch) = env("PROCESSOR_ARCHITECTURE") {
        rows.push(("Архитектура".into(), arch));
    }
    let mut count = 0usize;
    let mut total = 0u64;
    let mut free = 0u64;
    for drive in drives {
        if drive.available && drive.ready && drive.total > 0 {
            count += 1;
            total += drive.total;
            free += drive.free;
        }
    }
    if count > 0 {
        rows.push((
            "Диски".into(),
            format!(
                "{count} · свободно {} из {}",
                format_size(free),
                format_size(total)
            ),
        ));
    }
    rows
}

pub fn windows_version() -> Option<String> {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct OsVersionInfoExW {
            size: u32,
            major: u32,
            minor: u32,
            build: u32,
            platform: u32,
            csd: [u16; 128],
            service_pack_major: u16,
            service_pack_minor: u16,
            suite_mask: u16,
            product_type: u8,
            reserved: u8,
        }
        #[link(name = "ntdll")]
        extern "system" {
            fn RtlGetVersion(info: *mut OsVersionInfoExW) -> i32;
        }
        let mut info = OsVersionInfoExW {
            size: std::mem::size_of::<OsVersionInfoExW>() as u32,
            major: 0,
            minor: 0,
            build: 0,
            platform: 0,
            csd: [0; 128],
            service_pack_major: 0,
            service_pack_minor: 0,
            suite_mask: 0,
            product_type: 0,
            reserved: 0,
        };
        let status = unsafe { RtlGetVersion(&mut info) };
        if status == 0 {
            let name = if info.major == 10 && info.build >= 22000 {
                "Windows 11"
            } else if info.major == 10 {
                "Windows 10"
            } else if info.major == 6 && info.minor == 3 {
                "Windows 8.1"
            } else if info.major == 6 && info.minor == 2 {
                "Windows 8"
            } else if info.major == 6 && info.minor == 1 {
                "Windows 7"
            } else {
                "Windows"
            };
            Some(format!(
                "{name} (сборка {}.{}.{})",
                info.major, info.minor, info.build
            ))
        } else {
            None
        }
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
pub fn resolve_shortcut(path: &Path) -> Option<PathBuf> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
    use windows::Win32::UI::Shell::IShellLinkW;

    let clsid = windows::core::GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let link: IShellLinkW =
            CoCreateInstance(&clsid, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(PCWSTR::from_raw(wide.as_ptr()), STGM_READ).ok()?;
        let mut buffer = [0u16; 32768];
        link.GetPath(&mut buffer, std::ptr::null_mut(), 0).ok()?;
        let end = buffer.iter().position(|&ch| ch == 0)?;
        if end == 0 {
            return None;
        }
        let target = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..end]));
        if target.exists() {
            Some(target)
        } else {
            None
        }
    }
}

#[cfg(not(windows))]
pub fn resolve_shortcut(_path: &Path) -> Option<PathBuf> {
    None
}

#[cfg(windows)]
pub fn create_shortcut(target: &Path, link_path: &Path, description: &str) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::IShellLinkW;

    let clsid = windows::core::GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
    let wide_target: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
    let wide_link: Vec<u16> = link_path.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let Ok(link) = CoCreateInstance::<_, IShellLinkW>(
            &clsid,
            None,
            CLSCTX_INPROC_SERVER,
        ) else {
            return false;
        };
        if link
            .SetPath(PCWSTR::from_raw(wide_target.as_ptr()))
            .is_err()
        {
            return false;
        }
        if !description.is_empty() {
            let wide_description: Vec<u16> =
                description.encode_utf16().chain(Some(0)).collect();
            let _ = link.SetDescription(PCWSTR::from_raw(wide_description.as_ptr()));
        }
        let Ok(file) = link.cast::<IPersistFile>() else {
            return false;
        };
        file.Save(PCWSTR::from_raw(wide_link.as_ptr()), true).is_ok()
    }
}

#[cfg(not(windows))]
pub fn create_shortcut(_target: &Path, _link_path: &Path, _description: &str) -> bool {
    false
}

pub fn create_shortcut_in_dir(target: &Path, dir: &Path) -> io::Result<PathBuf> {
    let name = target
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_else(|| "Ярлык".into());
    let base = if name.to_lowercase().ends_with(".lnk") {
        name.clone()
    } else {
        format!("{name}.lnk")
    };
    let link_path = unique_child(dir, &base);
    if create_shortcut(target, &link_path, &format!("Ярлык на {}", name)) {
        Ok(link_path)
    } else {
        Err(io::Error::other("не удалось создать ярлык"))
    }
}

pub fn free_drive_letter() -> Option<char> {
    #[cfg(windows)]
    {
        let mask = win_drive::logical_drives();
        for letter in (b'E'..=b'Z').rev() {
            let bit = letter - b'A';
            if mask & (1u32 << bit) == 0 {
                let root = format!("{}:\\", letter as char);
                if !Path::new(&root).exists() {
                    return Some(letter as char);
                }
            }
        }
    }
    None
}

#[cfg(windows)]
fn classify_network_location(location: &str) -> (NetworkItemKind, String) {
    let lower = location.to_lowercase();
    if location.starts_with("\\\\") {
        let rest = location.trim_start_matches('\\').trim_end_matches('\\');
        if rest.contains('\\') {
            (NetworkItemKind::Share, "Сетевой ресурс".into())
        } else {
            (NetworkItemKind::Computer, "Компьютер в сети".into())
        }
    } else if lower.contains("microsoft.networking.ssdp") || lower.contains("upnp") {
        (NetworkItemKind::Device, "Медиаустройство в сети".into())
    } else {
        (NetworkItemKind::Device, "Устройство в сети".into())
    }
}

#[cfg(windows)]
pub fn network_items() -> Vec<NetworkItem> {
    use windows::core::PWSTR;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
    use windows::Win32::UI::Shell::{
        IEnumShellItems, IShellItem, BHID_EnumItems, FOLDERID_NetworkFolder, KF_FLAG_DEFAULT,
        SHGetKnownFolderItem, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY,
    };

    unsafe fn take_string(pw: PWSTR) -> String {
        if pw.0.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        while *pw.0.add(len) != 0 {
            len += 1;
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(pw.0, len));
        CoTaskMemFree(Some(pw.0 as *const std::ffi::c_void));
        text
    }

    let initialized = unsafe { OleInitialize(None) }.is_ok();
    let mut out: Vec<NetworkItem> = Vec::new();
    unsafe {
        if let Ok(folder) = SHGetKnownFolderItem::<IShellItem>(
            &FOLDERID_NetworkFolder,
            KF_FLAG_DEFAULT,
            None,
        ) {
            let enumerator_result: windows::core::Result<IEnumShellItems> =
                folder.BindToHandler(None, &BHID_EnumItems);
            if let Ok(enumerator) = enumerator_result {
                loop {
                    let mut batch: [Option<IShellItem>; 32] =
                        std::array::from_fn(|_| None);
                    let mut fetched = 0u32;
                    let result = enumerator.Next(&mut batch, Some(&mut fetched));
                    if fetched == 0 {
                        break;
                    }
                    for slot in batch.iter_mut().take(fetched as usize) {
                        let Some(item) = slot.take() else { continue };
                        let name = item
                            .GetDisplayName(SIGDN_NORMALDISPLAY)
                            .map(|pw| take_string(pw))
                            .unwrap_or_default();
                        let location = item
                            .GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING)
                            .map(|pw| take_string(pw))
                            .unwrap_or_default();
                        let name = if name.trim().is_empty() {
                            location.clone()
                        } else {
                            name
                        };
                        if name.is_empty() {
                            continue;
                        }
                        let (kind, detail) = classify_network_location(&location);
                        if out
                            .iter()
                            .any(|existing| existing.kind == kind && existing.name.eq_ignore_ascii_case(&name))
                        {
                            continue;
                        }
                        let path = if kind != NetworkItemKind::Device
                            && location.starts_with("\\\\")
                        {
                            Some(PathBuf::from(&location))
                        } else {
                            None
                        };
                        out.push(NetworkItem {
                            name,
                            detail,
                            location,
                            path,
                            kind,
                        });
                    }
                    if result.is_err() || fetched < 32 {
                        break;
                    }
                }
            }
        }
    }
    if initialized {
        unsafe {
            OleUninitialize();
        }
    }
    out.sort_by_key(|item| item.name.to_lowercase());
    out
}

#[cfg(not(windows))]
pub fn network_items() -> Vec<NetworkItem> {
    Vec::new()
}

#[cfg(windows)]
fn network_error_text(code: u32) -> String {
    let reason = match code {
        5 => "нет доступа",
        53 => "сетевой путь не найден",
        67 => "сетевое имя не найдено",
        85 => "буква диска уже используется",
        86 => "неверный пароль",
        1200 => "неверное имя устройства",
        1219 => "конфликт учётных данных",
        1231 => "сетевой ресурс недоступен",
        1232 => "сеть недоступна",
        1326 => "неверное имя пользователя или пароль",
        2404 => "устройство уже используется",
        _ => "ошибка подключения",
    };
    format!("Не удалось подключить сетевой ресурс: {reason} (код {code})")
}

#[cfg(windows)]
pub fn map_network_drive(
    remote_path: &str,
    letter: Option<char>,
    persistent: bool,
) -> Result<char, String> {
    #[repr(C)]
    struct NetResourceW {
        scope: u32,
        resource_type: u32,
        display_type: u32,
        usage: u32,
        local_name: *mut u16,
        remote_name: *mut u16,
        comment: *mut u16,
        provider: *mut u16,
    }
    #[link(name = "mpr")]
    extern "system" {
        fn WNetAddConnection2W(
            net_resource: *const NetResourceW,
            password: *const u16,
            username: *const u16,
            flags: u32,
        ) -> u32;
    }

    let remote = remote_path.trim();
    if remote.is_empty() || !remote.starts_with("\\\\") {
        return Err("Укажите сетевой путь вида \\\\сервер\\ресурс".into());
    }
    let letter = match letter {
        Some(letter) => {
            let upper = letter.to_ascii_uppercase();
            if !upper.is_ascii_alphabetic() {
                return Err("Буква диска должна быть латинской, например Z".into());
            }
            let root = format!("{upper}:\\");
            if Path::new(&root).exists() {
                return Err(format!("Диск {upper}: уже существует"));
            }
            upper
        }
        None => free_drive_letter().ok_or_else(|| "Нет свободной буквы диска".to_string())?,
    };

    let local_name = format!("{letter}:");
    let mut local: Vec<u16> = local_name.encode_utf16().chain(Some(0)).collect();
    let mut remote_wide: Vec<u16> = remote.encode_utf16().chain(Some(0)).collect();
    let resource = NetResourceW {
        scope: 0,
        resource_type: 1,
        display_type: 0,
        usage: 0,
        local_name: local.as_mut_ptr(),
        remote_name: remote_wide.as_mut_ptr(),
        comment: std::ptr::null_mut(),
        provider: std::ptr::null_mut(),
    };
    let flags = if persistent { 0 } else { 0x0000_0004 };
    let code = unsafe {
        WNetAddConnection2W(&resource, std::ptr::null(), std::ptr::null(), flags)
    };
    if code == 0 {
        Ok(letter)
    } else {
        Err(network_error_text(code))
    }
}

#[cfg(not(windows))]
pub fn map_network_drive(
    _remote_path: &str,
    _letter: Option<char>,
    _persistent: bool,
) -> Result<char, String> {
    Err("Подключение сетевых дисков поддерживается только в Windows".into())
}

pub fn unique_child(dir: &Path, base: &str) -> PathBuf {
    let first = dir.join(base);
    if !first.exists() {
        return first;
    }
    let path = Path::new(base);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| base.to_string());
    let ext = path.extension().map(|s| s.to_string_lossy().to_string());
    for n in 2..100_000u32 {
        let name = match &ext {
            Some(ext) => format!("{stem} ({n}).{ext}"),
            None => format!("{stem} ({n})"),
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    first
}

pub fn copy_to(src: &Path, target: &Path) -> io::Result<()> {
    if src.is_dir() {
        copy_dir(src, target)
    } else {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, target).map(|_| ())
    }
}

pub fn move_to(src: &Path, target: &Path) -> io::Result<()> {
    match fs::rename(src, target) {
        Ok(()) => Ok(()),
        Err(_) => {
            copy_to(src, target)?;
            remove_any(src)
        }
    }
}

fn copy_dir(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for item in WalkDir::new(src).min_depth(1) {
        let item = item.map_err(io::Error::other)?;
        let rel = item
            .path()
            .strip_prefix(src)
            .map_err(io::Error::other)?;
        let target = dst.join(rel);
        if item.file_type().is_dir() {
            fs::create_dir_all(&target)?;
        } else {
            fs::copy(item.path(), &target)?;
        }
    }
    Ok(())
}

pub fn is_within(child: &Path, parent: &Path) -> bool {
    let Ok(child) = child.canonicalize() else {
        return false;
    };
    let Ok(parent) = parent.canonicalize() else {
        return false;
    };
    child != parent && child.starts_with(&parent)
}

pub fn search_recursive(root: &Path, query: &str, limit: usize) -> Vec<Entry> {
    let q = query.to_lowercase();
    let mut out = Vec::new();
    for item in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || e.file_name() != "AppData")
    {
        let Ok(item) = item else { continue };
        if item.depth() == 0 {
            continue;
        }
        let name = item.file_name().to_string_lossy().to_string();
        if !name.to_lowercase().contains(&q) {
            continue;
        }
        let Ok(md) = item.metadata() else { continue };
        out.push(Entry {
            path: item.path().to_path_buf(),
            name,
            is_dir: item.file_type().is_dir(),
            size: if item.file_type().is_dir() { 0 } else { md.len() },
            created: md.created().ok(),
            modified: md.modified().ok(),
            hidden: false,
        });
        if out.len() >= limit {
            break;
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct DupGroup {
    pub size: u64,
    pub files: Vec<PathBuf>,
}

pub fn find_duplicates(
    root: &Path,
    min_size: u64,
    cancel: &AtomicBool,
    scanned: &AtomicUsize,
) -> Vec<DupGroup> {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for item in WalkDir::new(root).follow_links(false).into_iter().filter_map(Result::ok) {
        if cancel.load(AtomicOrdering::Relaxed) {
            return Vec::new();
        }
        if !item.file_type().is_file() {
            continue;
        }
        let Ok(md) = item.metadata() else { continue };
        let size = md.len();
        if size < min_size {
            continue;
        }
        by_size.entry(size).or_default().push(item.path().to_path_buf());
        scanned.fetch_add(1, AtomicOrdering::Relaxed);
    }

    let mut groups = Vec::new();
    for (size, files) in by_size {
        if files.len() < 2 {
            continue;
        }
        let mut by_hash: HashMap<[u8; 32], Vec<PathBuf>> = HashMap::new();
        for file in files {
            if cancel.load(AtomicOrdering::Relaxed) {
                return Vec::new();
            }
            if let Some(hash) = hash_file(&file) {
                by_hash.entry(hash).or_default().push(file);
            }
        }
        for (_, mut twins) in by_hash {
            if twins.len() > 1 {
                twins.sort_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok());
                groups.push(DupGroup { size, files: twins });
            }
        }
    }
    groups.sort_by_key(|group| std::cmp::Reverse(group.size));
    groups
}

fn hash_file(path: &Path) -> Option<[u8; 32]> {
    use std::io::Read;
    let mut file = fs::File::open(path).ok()?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let read = file.read(&mut buf).ok()?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Some(*hasher.finalize().as_bytes())
}
