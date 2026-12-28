use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use eframe::egui::{self, Context};
use serde_json::Value;

use crate::app::App;

pub const REPO_URL: &str = "https://github.com/Yuuki124/provodnik";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const CURRENT_CHANGES: &str = "\
- Обмен с телефоном переведён на защищённый канал: HTTPS/TLS с проверкой отпечатка сертификата, отдельные логин и пароль компьютера и телефона.
- Подключение работает через интернет: Проводник автоматически открывает порт через UPnP и показывает внешний адрес; при необходимости порт можно пробросить вручную.
- QR-код и ссылка-приглашение теперь содержат адрес, логин, пароль и отпечаток сертификата.
- Кнопка «Поиск дубликатов» вынесена в панель команд вместо строки пути; в результатах можно выбрать папку и пересканировать её.
- Кнопка «Просмотр» заменена иконкой в группе действий рядом с копированием и вставкой.
- В списке файлов ПК на телефоне скрыты системные и служебные элементы (desktop.ini, точки повторной обработки и т. п.).";
const RELEASES_API: &str =
    "https://api.github.com/repos/Yuuki124/provodnik/releases?per_page=10";
const DOWNLOAD_PREFIX: &str = "https://github.com/Yuuki124/provodnik/releases/download/";
const CHECK_INTERVAL: Duration = Duration::from_secs(10 * 60 * 60);

#[derive(Clone, Debug)]
pub struct UpdateInfo {
    pub version: String,
    pub tag: String,
    pub title: String,
    pub notes: String,
    pub page_url: String,
    pub published_at: String,
    pub installer_url: Option<String>,
}

pub struct UpdateState {
    pub latest: Option<UpdateInfo>,
    pub error: Option<String>,
    pub checking: bool,
    manual: bool,
    check_rx: Option<Receiver<Result<UpdateInfo, String>>>,
    pub popup: Option<UpdateInfo>,
    pub downloading: Option<String>,
    download_rx: Option<Receiver<Result<PathBuf, String>>>,
    pub download_error: Option<String>,
    last_check: Option<SystemTime>,
}

impl UpdateState {
    pub fn new() -> Self {
        Self {
            latest: None,
            error: None,
            checking: false,
            manual: false,
            check_rx: None,
            popup: None,
            downloading: None,
            download_rx: None,
            download_error: None,
            last_check: load_last_check(),
        }
    }

    fn check_due(&self) -> bool {
        match self.last_check {
            None => true,
            Some(time) => SystemTime::now()
                .duration_since(time)
                .map(|elapsed| elapsed >= CHECK_INTERVAL)
                .unwrap_or(true),
        }
    }
}

pub fn is_newer(current: &str, candidate: &str) -> bool {
    fn parts(version: &str) -> Vec<u64> {
        version
            .trim()
            .trim_start_matches(['v', 'V'])
            .split('.')
            .map(|part| {
                let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
                digits.parse().unwrap_or(0)
            })
            .collect()
    }
    let current = parts(current);
    let candidate = parts(candidate);
    let len = current.len().max(candidate.len());
    for index in 0..len {
        let a = current.get(index).copied().unwrap_or(0);
        let b = candidate.get(index).copied().unwrap_or(0);
        if a != b {
            return b > a;
        }
    }
    false
}

pub fn parse_latest_release(text: &str) -> Result<UpdateInfo, String> {
    let value: Value = serde_json::from_str(text)
        .map_err(|err| format!("Некорректный ответ GitHub: {err}"))?;
    let releases = value
        .as_array()
        .ok_or_else(|| "Некорректный ответ GitHub".to_string())?;
    let release = releases
        .iter()
        .find(|release| {
            !release
                .get("draft")
                .and_then(Value::as_bool)
                .unwrap_or(false)
                && !release
                    .get("prerelease")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
        })
        .ok_or_else(|| "В репозитории пока нет опубликованных релизов".to_string())?;
    let tag = release
        .get("tag_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if tag.is_empty() {
        return Err("В релизе GitHub не указана версия".into());
    }
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    let title = release
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(&tag)
        .to_string();
    let notes = release
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let page_url = release
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|url| !url.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{REPO_URL}/releases/tag/{tag}"));
    let published_at = release
        .get("published_at")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut installer_url = None;
    if let Some(assets) = release.get("assets").and_then(Value::as_array) {
        for asset in assets {
            let name = asset.get("name").and_then(Value::as_str).unwrap_or("");
            let url = asset
                .get("browser_download_url")
                .and_then(Value::as_str)
                .unwrap_or("");
            let lower = name.to_lowercase();
            if lower.starts_with("provodnik-setup-")
                && lower.ends_with(".exe")
                && url.starts_with(DOWNLOAD_PREFIX)
            {
                installer_url = Some(url.to_string());
                break;
            }
        }
    }
    Ok(UpdateInfo {
        version,
        tag,
        title,
        notes,
        page_url,
        published_at,
        installer_url,
    })
}

pub fn clean_notes(notes: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for raw in notes.lines() {
        let mut line = raw.trim().replace("**", "").replace('`', "");
        if let Some(rest) = line.strip_prefix("- ") {
            line = format!("• {rest}");
        }
        lines.push(line.trim_end().to_string());
    }
    while lines.first().is_some_and(|line| line.trim().is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        "Описание изменений не указано.".to_string()
    } else {
        lines.join("\n")
    }
}

pub fn brief_summary(notes: &str, max_lines: usize, max_chars: usize) -> String {
    let text = clean_notes(notes);
    let mut result = String::new();
    let mut count = 0;
    for line in text.lines() {
        if count >= max_lines {
            result.push('\n');
            result.push('…');
            break;
        }
        if !result.is_empty() {
            result.push('\n');
        }
        result.push_str(line);
        count += 1;
    }
    if result.chars().count() > max_chars {
        result = result.chars().take(max_chars.saturating_sub(1)).collect();
        result.push('…');
    }
    result
}

pub fn format_date(iso: &str) -> Option<String> {
    let date = iso.get(0..10)?;
    let year = date.get(0..4)?;
    let month = date.get(5..7)?;
    let day = date.get(8..10)?;
    if !year.chars().all(|c| c.is_ascii_digit())
        || !month.chars().all(|c| c.is_ascii_digit())
        || !day.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    Some(format!("{day}.{month}.{year}"))
}

fn http_agent(timeout: Duration) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let config = ureq::config::Config::builder()
        .user_agent(format!("Provodnik/{CURRENT_VERSION}"))
        .timeout_global(Some(timeout))
        .timeout_connect(Some(Duration::from_secs(15)))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build();
    config.new_agent()
}

fn http_error(err: ureq::Error) -> String {
    match err {
        ureq::Error::StatusCode(code) if code == 403 || code == 429 => {
            "GitHub временно ограничил частоту запросов. Попробуйте позже".into()
        }
        ureq::Error::StatusCode(code) => format!("GitHub ответил ошибкой HTTP {code}"),
        ureq::Error::Timeout(_) => "GitHub не ответил вовремя".into(),
        other => format!("Не удалось связаться с GitHub: {other}"),
    }
}

pub fn check_latest_release() -> Result<UpdateInfo, String> {
    let agent = http_agent(Duration::from_secs(15));
    let mut response = agent
        .get(RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(http_error)?;
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|err| format!("Не удалось прочитать ответ GitHub: {err}"))?;
    parse_latest_release(&text)
}

fn download_installer(url: &str, version: &str) -> Result<PathBuf, String> {
    if !url.starts_with(DOWNLOAD_PREFIX) {
        return Err("Ссылка на обновление не относится к репозиторию Проводника".into());
    }
    let file_name = url.rsplit('/').next().unwrap_or("");
    let lower = file_name.to_lowercase();
    if file_name.is_empty()
        || !lower.ends_with(".exe")
        || file_name.contains("..")
        || file_name.contains(['/', '\\'])
    {
        return Err("Некорректное имя файла обновления".into());
    }
    let safe_version: String = version
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    let safe_version = if safe_version.is_empty() {
        "update".to_string()
    } else {
        safe_version
    };
    let agent = http_agent(Duration::from_secs(300));
    let mut response = agent.get(url).call().map_err(http_error)?;
    let dir = std::env::temp_dir()
        .join("provodnik-update")
        .join(safe_version);
    std::fs::create_dir_all(&dir)
        .map_err(|err| format!("Не удалось создать папку для загрузки: {err}"))?;
    let path = dir.join(file_name);
    let mut file = std::fs::File::create(&path)
        .map_err(|err| format!("Не удалось создать файл обновления: {err}"))?;
    let mut reader = response.body_mut().as_reader();
    std::io::copy(&mut reader, &mut file)
        .map_err(|err| format!("Ошибка загрузки обновления: {err}"))?;
    Ok(path)
}

fn state_store() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(|base| PathBuf::from(base).join("provodnik").join("update_state.txt"))
}

fn load_last_check() -> Option<SystemTime> {
    let path = state_store()?;
    let text = std::fs::read_to_string(path).ok()?;
    for line in text.lines() {
        if let Some(value) = line.trim().strip_prefix("last_check=") {
            let seconds: u64 = value.trim().parse().ok()?;
            return Some(UNIX_EPOCH + Duration::from_secs(seconds));
        }
    }
    None
}

fn save_update_state(state: &UpdateState) {
    let Some(path) = state_store() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut text = String::new();
    if let Some(time) = state.last_check {
        if let Ok(elapsed) = time.duration_since(UNIX_EPOCH) {
            text.push_str(&format!("last_check={}\n", elapsed.as_secs()));
        }
    }
    let _ = std::fs::write(path, text);
}

impl App {
    pub fn sync_update_state(&mut self, ctx: &Context) {
        let mut finished: Option<Result<UpdateInfo, String>> = None;
        if let Some(rx) = &self.update.check_rx {
            match rx.try_recv() {
                Ok(result) => finished = Some(result),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    finished = Some(Err("Проверка обновлений прервана".into()))
                }
            }
        }
        if finished.is_some() {
            self.update.check_rx = None;
        }
        if let Some(result) = finished {
            self.update.checking = false;
            self.update.last_check = Some(SystemTime::now());
            let manual = std::mem::take(&mut self.update.manual);
            save_update_state(&self.update);
            match result {
                Ok(info) => {
                    self.update.error = None;
                    if is_newer(CURRENT_VERSION, &info.version) {
                        self.update.popup = Some(info.clone());
                        self.update.latest = Some(info);
                    } else {
                        self.update.latest = Some(info);
                        if manual {
                            self.toast("Установлена последняя версия");
                        }
                    }
                }
                Err(err) => {
                    self.update.error = Some(err.clone());
                    if manual {
                        self.toast_error(format!("Не удалось проверить обновления: {err}"));
                    }
                }
            }
        }

        let mut downloaded: Option<Result<PathBuf, String>> = None;
        if let Some(rx) = &self.update.download_rx {
            match rx.try_recv() {
                Ok(result) => downloaded = Some(result),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    downloaded = Some(Err("Загрузка обновления прервана".into()))
                }
            }
        }
        if downloaded.is_some() {
            self.update.download_rx = None;
        }
        if let Some(result) = downloaded {
            match result {
                Ok(path) => match std::process::Command::new(&path).spawn() {
                    Ok(_) => {
                        self.update.downloading = None;
                        self.update.popup = None;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Err(err) => {
                        self.update.downloading = None;
                        self.update.download_error =
                            Some(format!("Не удалось запустить установщик: {err}"));
                    }
                },
                Err(err) => {
                    self.update.downloading = None;
                    self.update.download_error = Some(err);
                }
            }
        }

        if !self.update.checking
            && self.update.check_rx.is_none()
            && self.update.check_due()
        {
            self.start_update_check(ctx, false);
        }
    }

    pub fn start_update_check(&mut self, ctx: &Context, manual: bool) {
        if self.update.checking {
            return;
        }
        self.update.checking = true;
        self.update.manual = manual;
        self.update.error = None;
        let (tx, rx) = mpsc::channel();
        self.update.check_rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = check_latest_release();
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    pub fn start_update_download(&mut self, ctx: &Context, info: UpdateInfo) {
        if self.update.downloading.is_some() {
            return;
        }
        let Some(url) = info.installer_url.clone() else {
            let _ = opener::open(&info.page_url);
            self.update.popup = None;
            return;
        };
        self.update.downloading = Some(info.version.clone());
        self.update.download_error = None;
        let (tx, rx) = mpsc::channel();
        self.update.download_rx = Some(rx);
        let ctx = ctx.clone();
        let version = info.version.clone();
        std::thread::spawn(move || {
            let result = download_installer(&url, &version);
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(is_newer("0.2.5", "0.2.6"));
        assert!(is_newer("0.2.5", "v0.3.0"));
        assert!(!is_newer("0.2.5", "0.2.5"));
        assert!(!is_newer("0.2.5", "0.2.4"));
        assert!(!is_newer("1.0.0", "1.0"));
    }

    #[test]
    fn parses_release() {
        let json = r#"[
            {"tag_name":"v0.3.0","name":"Provodnik 0.3.0","body":"Что нового:\n- тест","html_url":"https://github.com/Yuuki124/provodnik/releases/tag/v0.3.0","published_at":"2026-12-27T10:00:00Z","draft":false,"prerelease":false,
             "assets":[{"name":"Provodnik-Setup-0.3.0.exe","browser_download_url":"https://github.com/Yuuki124/provodnik/releases/download/v0.3.0/Provodnik-Setup-0.3.0.exe"}]}
        ]"#;
        let info = parse_latest_release(json).unwrap();
        assert_eq!(info.version, "0.3.0");
        assert_eq!(info.published_at, "2026-12-27T10:00:00Z");
        assert!(info.installer_url.is_some());
        assert!(is_newer("0.2.5", &info.version));
        assert_eq!(format_date(&info.published_at).as_deref(), Some("27.12.2026"));
    }

    #[test]
    #[ignore]
    fn live_github_check() {
        let info = check_latest_release().expect("проверка GitHub");
        assert!(!info.version.is_empty());
        assert!(!info.title.is_empty());
        println!("latest={} installer={:?}", info.version, info.installer_url);
    }

    #[test]
    fn skips_draft_and_prerelease() {
        let json = r#"[
            {"tag_name":"v0.4.0","draft":false,"prerelease":true,"assets":[]},
            {"tag_name":"v0.3.1","name":"","body":"","html_url":"x","published_at":"","draft":false,"prerelease":false,"assets":[]}
        ]"#;
        let info = parse_latest_release(json).unwrap();
        assert_eq!(info.version, "0.3.1");
        assert!(info.installer_url.is_none());
        assert!(brief_summary(&info.notes, 4, 100).contains("не указано"));
    }
}
