use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub created: Option<SystemTime>,
    pub modified: Option<SystemTime>,
    pub hidden: bool,
}

impl Entry {
    pub fn kind(&self) -> FileKind {
        if self.is_dir {
            return FileKind::Folder;
        }
        FileKind::from_ext(&self.ext())
    }

    pub fn ext(&self) -> String {
        self.path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    }

    pub fn type_name(&self) -> String {
        if self.is_dir {
            return "Папка с файлами".into();
        }
        let ext = self.ext();
        let name = match ext.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tiff" | "tif" | "ico" | "svg" => {
                "Изображение"
            }
            "txt" | "md" | "log" | "ini" | "cfg" | "rtf" => "Текстовый документ",
            "pdf" => "Документ PDF",
            "doc" | "docx" => "Документ Word",
            "xls" | "xlsx" | "csv" => "Лист Excel",
            "ppt" | "pptx" => "Презентация",
            "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" => "Архив",
            "exe" | "msi" | "bat" | "cmd" | "com" => "Приложение",
            "rs" | "py" | "js" | "ts" | "jsx" | "tsx" | "html" | "htm" | "css" | "json"
            | "toml" | "yaml" | "yml" | "xml" | "sh" | "ps1" | "c" | "h" | "cpp" | "hpp" | "go"
            | "java" | "kt" | "sql" | "lock" => "Файл кода",
            "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "wma" => "Аудиофайл",
            "mp4" | "mkv" | "avi" | "mov" | "webm" | "wmv" | "flv" => "Видеофайл",
            "ttf" | "otf" | "woff" | "woff2" => "Шрифт",
            _ => "",
        };
        if name.is_empty() {
            if ext.is_empty() {
                "Файл".into()
            } else {
                format!("Файл {}", ext.to_uppercase())
            }
        } else {
            name.into()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileKind {
    Folder,
    Image,
    Text,
    Code,
    Sheet,
    Audio,
    Video,
    Archive,
    Exe,
    Other,
}

impl FileKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Folder => "Папка с файлами",
            Self::Image => "Изображение",
            Self::Text => "Документ",
            Self::Code => "Файл кода",
            Self::Sheet => "Таблица",
            Self::Audio => "Аудиофайл",
            Self::Video => "Видеофайл",
            Self::Archive => "Архив",
            Self::Exe => "Приложение",
            Self::Other => "Файл",
        }
    }

    pub fn from_ext(ext: &str) -> Self {
        match ext {
            "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tiff" | "tif" | "ico" | "svg" => {
                Self::Image
            }
            "txt" | "md" | "log" | "ini" | "cfg" | "rtf" | "pdf" | "doc" | "docx" => Self::Text,
            "rs" | "py" | "js" | "ts" | "jsx" | "tsx" | "html" | "htm" | "css" | "json" | "toml"
            | "yaml" | "yml" | "xml" | "sh" | "ps1" | "c" | "h" | "cpp" | "hpp" | "go" | "java"
            | "kt" | "sql" | "lock" => Self::Code,
            "xls" | "xlsx" | "xlsm" | "xlsb" | "ods" | "csv" => Self::Sheet,
            "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "wma" => Self::Audio,
            "mp4" | "mkv" | "avi" | "mov" | "webm" | "wmv" | "flv" => Self::Video,
            "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" => Self::Archive,
            "exe" | "msi" | "bat" | "cmd" | "com" => Self::Exe,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey {
    Name,
    Modified,
    Created,
    Kind,
    Size,
}

impl SortKey {
    pub const ALL: [Self; 5] = [
        Self::Name,
        Self::Modified,
        Self::Created,
        Self::Kind,
        Self::Size,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Имя",
            Self::Modified => "Дата изменения",
            Self::Created => "Дата создания",
            Self::Kind => "Тип",
            Self::Size => "Размер",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewMode {
    ExtraLargeIcons,
    LargeIcons,
    MediumIcons,
    SmallIcons,
    List,
    Details,
    Tiles,
    Content,
}

impl ViewMode {
    pub const ALL: [Self; 8] = [
        Self::ExtraLargeIcons,
        Self::LargeIcons,
        Self::MediumIcons,
        Self::SmallIcons,
        Self::List,
        Self::Details,
        Self::Tiles,
        Self::Content,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ExtraLargeIcons => "Огромные значки",
            Self::LargeIcons => "Крупные значки",
            Self::MediumIcons => "Обычные значки",
            Self::SmallIcons => "Мелкие значки",
            Self::List => "Список",
            Self::Details => "Таблица",
            Self::Tiles => "Плитка",
            Self::Content => "Содержимое",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GroupKey {
    None,
    Name,
    Modified,
    Created,
    Kind,
    Size,
}

impl GroupKey {
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Name,
        Self::Modified,
        Self::Created,
        Self::Kind,
        Self::Size,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "(Нет)",
            Self::Name => "Имя",
            Self::Modified => "Дата изменения",
            Self::Created => "Дата создания",
            Self::Kind => "Тип",
            Self::Size => "Размер",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum QuickIcon {
    Home,
    Desktop,
    Downloads,
    Documents,
    Pictures,
    Music,
    Videos,
    Computer,
    Folder,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    CdRom,
    Ram,
    Unknown,
}

impl DriveKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fixed => "Локальный диск",
            Self::Removable => "Съёмный диск",
            Self::Network => "Сетевой диск",
            Self::CdRom => "CD-диск",
            Self::Ram => "Виртуальный диск",
            Self::Unknown => "Диск",
        }
    }
}

#[derive(Clone, Debug)]
pub struct DriveInfo {
    pub path: PathBuf,
    pub letter: char,
    pub label: String,
    pub file_system: String,
    pub kind: DriveKind,
    pub total: u64,
    pub free: u64,
    pub unc: Option<String>,
    pub available: bool,
    pub ready: bool,
}

impl DriveInfo {
    pub fn display_name(&self) -> String {
        if self.kind == DriveKind::Network {
            if let Some(unc) = &self.unc {
                let trimmed = unc.trim_start_matches('\\');
                let mut parts = trimmed.splitn(2, '\\');
                let server = parts.next().unwrap_or_default();
                let share = parts.next().unwrap_or_default();
                let share = if share.is_empty() {
                    self.label.as_str()
                } else {
                    share
                };
                if !share.is_empty() && !server.is_empty() {
                    return format!("{share} (\\\\{server})");
                }
            }
            if !self.label.is_empty() {
                return format!("{} ({}:)", self.label, self.letter);
            }
            return format!("Сетевой диск ({}:)", self.letter);
        }
        let base = if !self.label.is_empty() {
            self.label.clone()
        } else {
            self.kind.label().to_string()
        };
        format!("{base} ({}:)", self.letter)
    }

    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.free)
    }

    pub fn usage(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.used() as f64 / self.total as f64) as f32
        }
    }
}


#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NetworkItemKind {
    Share,
    Computer,
    Device,
}

#[derive(Clone, Debug)]
pub struct NetworkItem {
    pub name: String,
    pub detail: String,
    pub location: String,
    pub path: Option<PathBuf>,
    pub kind: NetworkItemKind,
}

#[derive(Clone, Debug)]
pub struct QuickLink {
    pub label: String,
    pub path: PathBuf,
    pub icon: QuickIcon,
}

impl QuickLink {
    pub fn new(label: &str, path: PathBuf, icon: QuickIcon) -> Self {
        Self {
            label: label.into(),
            path,
            icon,
        }
    }
}
