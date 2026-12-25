use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tiny_http::{Header, Request, Response, Server, StatusCode};

const ONLINE_TIMEOUT: Duration = Duration::from_secs(12);
const DISCOVERY_PORT: u16 = 38474;
/// Особый адресат: файл из очереди может забрать любое подключившееся устройство.
const ANY_DEVICE: &str = "*";

struct DeviceRecord {
    id: String,
    name: String,
    ip: String,
    last_seen: Instant,
}

#[derive(Clone, Serialize, Deserialize)]
struct OutboxItem {
    id: u64,
    device_id: String,
    path: PathBuf,
    name: String,
    size: u64,
}

#[derive(Serialize, Deserialize)]
struct PersistedOutbox {
    #[serde(default = "default_next_outbox_id")]
    next_id: u64,
    #[serde(default)]
    items: Vec<OutboxItem>,
}

impl Default for PersistedOutbox {
    fn default() -> Self {
        Self {
            next_id: default_next_outbox_id(),
            items: Vec::new(),
        }
    }
}

fn default_next_outbox_id() -> u64 {
    1
}

struct TransferEvent {
    at: Instant,
    text: String,
    error: bool,
}

struct PhoneShared {
    token: String,
    pc_id: String,
    pc_name: String,
    receive_dir: PathBuf,
    devices: HashMap<String, DeviceRecord>,
    outbox: Vec<OutboxItem>,
    next_outbox_id: u64,
    log: VecDeque<TransferEvent>,
}

impl PhoneShared {
    fn push_log(&mut self, text: impl Into<String>, error: bool) {
        self.log.push_back(TransferEvent {
            at: Instant::now(),
            text: text.into(),
            error,
        });
        while self.log.len() > 40 {
            self.log.pop_front();
        }
    }

    fn persist_outbox(&self) {
        let store = PersistedOutbox {
            next_id: self.next_outbox_id,
            items: self.outbox.clone(),
        };
        save_outbox(&store);
    }
}

#[derive(Clone)]
pub struct PhoneDeviceView {
    pub id: String,
    pub name: String,
    pub ip: String,
    pub online: bool,
    pub seen_secs: u64,
}

#[derive(Clone)]
pub struct PhoneOutboxView {
    pub id: u64,
    pub name: String,
    pub size: u64,
    pub target: String,
    pub target_online: bool,
}

#[derive(Clone)]
pub struct PhoneLogView {
    pub ago_secs: u64,
    pub text: String,
    pub error: bool,
}

pub struct PhoneSnapshot {
    pub devices: Vec<PhoneDeviceView>,
    pub pending: usize,
    pub queued: Vec<PhoneOutboxView>,
    pub log: Vec<PhoneLogView>,
}

pub struct PhoneState {
    shared: Arc<Mutex<PhoneShared>>,
    pub open: bool,
    pub view_marker: Option<(u64, PathBuf, bool, bool)>,
    pub url: String,
    pub base_url: String,
    pub token: String,
    pub pc_name: String,
    pub receive_dir: PathBuf,
    pub error: Option<String>,
    pub loopback_only: bool,
    pub qr: Option<egui::TextureHandle>,
}

impl PhoneState {
    pub fn start(receive_dir: PathBuf, ctx: &egui::Context) -> Self {
        let _ = std::fs::create_dir_all(&receive_dir);
        let token = load_or_make_token();
        let pc_id = load_or_make_pc_id();
        let pc_name = pc_name();
        let restored = load_outbox();
        let shared = Arc::new(Mutex::new(PhoneShared {
            token: token.clone(),
            pc_id: pc_id.clone(),
            pc_name: pc_name.clone(),
            receive_dir: receive_dir.clone(),
            devices: HashMap::new(),
            outbox: restored.items,
            next_outbox_id: restored.next_id,
            log: VecDeque::new(),
        }));

        let mut bound = None;
        let mut last_error = String::new();
        for port in 38473u16..=38520 {
            match Server::http(("0.0.0.0", port)) {
                Ok(server) => {
                    bound = Some((server, port));
                    break;
                }
                Err(err) => last_error = err.to_string(),
            }
        }
        let Some((server, port)) = bound else {
            return Self {
                shared,
                open: false,
                view_marker: None,
                url: String::new(),
                base_url: String::new(),
                token,
                pc_name,
                receive_dir,
                error: Some(format!(
                    "Не удалось запустить сервер обмена: {last_error}"
                )),
                loopback_only: true,
                qr: None,
            };
        };
        let local = local_ip();
        let loopback_only = local.is_none();
        let ip = local.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
        let base_url = format!("http://{ip}:{port}/");
        let url = format!("{base_url}?token={token}");
        let qr = make_qr_texture(ctx, &url);
        let server_shared = shared.clone();
        std::thread::spawn(move || {
            for request in server.incoming_requests() {
                let shared = server_shared.clone();
                std::thread::spawn(move || handle_request(request, shared));
            }
        });
        spawn_discovery(port, pc_id);

        Self {
            shared,
            open: false,
            view_marker: None,
            url,
            base_url,
            token,
            pc_name,
            receive_dir,
            error: None,
            loopback_only,
            qr,
        }
    }

    pub fn snapshot(&self) -> PhoneSnapshot {
        let shared = self.shared.lock().unwrap();
        let mut devices: Vec<PhoneDeviceView> = shared
            .devices
            .values()
            .map(|device| {
                let elapsed = device.last_seen.elapsed();
                PhoneDeviceView {
                    id: device.id.clone(),
                    name: device.name.clone(),
                    ip: device.ip.clone(),
                    online: elapsed <= ONLINE_TIMEOUT,
                    seen_secs: elapsed.as_secs(),
                }
            })
            .collect();
        devices.sort_by_key(|device| (!device.online, device.name.to_lowercase()));
        let log = shared
            .log
            .iter()
            .rev()
            .take(12)
            .map(|event| PhoneLogView {
                ago_secs: event.at.elapsed().as_secs(),
                text: event.text.clone(),
                error: event.error,
            })
            .collect();
        let any_online = shared
            .devices
            .values()
            .any(|device| device.last_seen.elapsed() <= ONLINE_TIMEOUT);
        let queued = shared
            .outbox
            .iter()
            .map(|item| {
                let (target, target_online) = if item.device_id == ANY_DEVICE {
                    ("Любое устройство".to_string(), any_online)
                } else if let Some(device) = shared.devices.get(&item.device_id) {
                    (
                        device.name.clone(),
                        device.last_seen.elapsed() <= ONLINE_TIMEOUT,
                    )
                } else {
                    ("Неизвестное устройство".to_string(), false)
                };
                PhoneOutboxView {
                    id: item.id,
                    name: item.name.clone(),
                    size: item.size,
                    target,
                    target_online,
                }
            })
            .collect();
        PhoneSnapshot {
            devices,
            pending: shared.outbox.len(),
            queued,
            log,
        }
    }

    pub fn online_devices(&self) -> Vec<PhoneDeviceView> {
        self.snapshot()
            .devices
            .into_iter()
            .filter(|device| device.online)
            .collect()
    }

    /// Добавляет файлы в очередь на отправку. Файлы принимаются даже без
    /// подключённого устройства: они сохраняются на диск и отдаются телефону,
    /// как только тот появится в сети.
    pub fn queue_files(
        &self,
        paths: &[PathBuf],
        device_id: Option<&str>,
    ) -> Result<usize, String> {
        let mut shared = self.shared.lock().unwrap();
        let targets: Vec<String> = match device_id {
            Some(id) => vec![id.to_string()],
            None => {
                let mut known: Vec<String> = shared
                    .devices
                    .values()
                    .map(|device| device.id.clone())
                    .collect();
                if known.is_empty() {
                    known.push(ANY_DEVICE.to_string());
                }
                known
            }
        };
        let any_online = targets.iter().any(|target| {
            shared
                .devices
                .get(target)
                .is_some_and(|device| device.last_seen.elapsed() <= ONLINE_TIMEOUT)
        });
        let mut queued = 0usize;
        let mut skipped = 0usize;
        for path in paths {
            let Ok(metadata) = std::fs::metadata(path) else {
                skipped += 1;
                continue;
            };
            if !metadata.is_file() {
                skipped += 1;
                continue;
            }
            let name = path
                .file_name()
                .map(|value| value.to_string_lossy().to_string())
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| "file.bin".into());
            for target in &targets {
                let id = shared.next_outbox_id;
                shared.next_outbox_id += 1;
                shared.outbox.push(OutboxItem {
                    id,
                    device_id: target.clone(),
                    path: path.clone(),
                    name: name.clone(),
                    size: metadata.len(),
                });
                queued += 1;
            }
            let size_text = crate::fs::format_size(metadata.len());
            if any_online {
                shared.push_log(
                    format!("Подготовлено к отправке: {name} ({size_text})"),
                    false,
                );
            } else {
                shared.push_log(
                    format!(
                        "В очереди до подключения: {name} ({size_text}) — отправится, когда устройство появится в сети"
                    ),
                    false,
                );
            }
        }
        if queued == 0 {
            return Err(if skipped > 0 {
                "Выберите файлы: папки пока не поддерживаются".into()
            } else {
                "Нет файлов для отправки".into()
            });
        }
        shared.persist_outbox();
        Ok(queued)
    }

    pub fn remove_outbox_item(&self, id: u64) -> bool {
        let mut shared = self.shared.lock().unwrap();
        let Some(position) = shared.outbox.iter().position(|item| item.id == id) else {
            return false;
        };
        let item = shared.outbox.remove(position);
        shared.push_log(format!("Убрано из очереди: {}", item.name), false);
        shared.persist_outbox();
        true
    }

    pub fn clear_outbox(&self) -> usize {
        let mut shared = self.shared.lock().unwrap();
        let removed = shared.outbox.len();
        shared.outbox.clear();
        if removed > 0 {
            shared.push_log(format!("Очередь отправки очищена ({removed})"), false);
            shared.persist_outbox();
        }
        removed
    }
}

fn state_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|base| PathBuf::from(base).join("provodnik"))
}

fn outbox_store() -> Option<PathBuf> {
    state_dir().map(|dir| dir.join("phone_outbox.json"))
}

fn token_store() -> Option<PathBuf> {
    state_dir().map(|dir| dir.join("phone_token.txt"))
}

/// Код подключения сохраняется между запусками, чтобы уже связанный телефон
/// мог автоматически дослать файлы из очереди после перезапуска Проводника.
fn load_or_make_token() -> String {
    if let Some(path) = token_store() {
        if let Ok(text) = std::fs::read_to_string(&path) {
            let saved = text.trim();
            if (6..=32).contains(&saved.len())
                && saved.chars().all(|ch| ch.is_ascii_alphanumeric())
            {
                return saved.to_string();
            }
        }
    }
    let token = make_token();
    if let Some(path) = token_store() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, &token);
    }
    token
}

fn pc_id_store() -> Option<PathBuf> {
    state_dir().map(|dir| dir.join("pc_id.txt"))
}

/// Постоянный идентификатор компьютера. Телефон хранит его в подключении,
/// чтобы узнавать этот ПК после смены IP-адреса или порта.
fn load_or_make_pc_id() -> String {
    if let Some(path) = pc_id_store() {
        if let Ok(text) = std::fs::read_to_string(&path) {
            let saved = text.trim();
            if (6..=64).contains(&saved.len())
                && saved
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
            {
                return saved.to_string();
            }
        }
    }
    let pc_id = format!("pc-{}", make_token().to_lowercase());
    if let Some(path) = pc_id_store() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, &pc_id);
    }
    pc_id
}

fn load_outbox() -> PersistedOutbox {
    let Some(store) = outbox_store() else {
        return PersistedOutbox::default();
    };
    let Ok(text) = std::fs::read_to_string(&store) else {
        return PersistedOutbox::default();
    };
    let Ok(parsed) = serde_json::from_str::<PersistedOutbox>(&text) else {
        return PersistedOutbox::default();
    };
    let mut restored = PersistedOutbox {
        next_id: parsed.next_id.max(1),
        items: Vec::new(),
    };
    for mut item in parsed.items {
        if item.id >= restored.next_id {
            restored.next_id = item.id + 1;
        }
        // Файл могли удалить или перенести, пока Проводник был закрыт.
        let Ok(metadata) = std::fs::metadata(&item.path) else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        item.size = metadata.len();
        if item.device_id.is_empty() {
            item.device_id = ANY_DEVICE.to_string();
        }
        restored.items.push(item);
    }
    restored
}

fn save_outbox(store: &PersistedOutbox) {
    let Some(path) = outbox_store() else {
        return;
    };
    let Some(parent) = path.parent() else {
        return;
    };
    let _ = std::fs::create_dir_all(parent);
    let Ok(text) = serde_json::to_string_pretty(store) else {
        return;
    };
    let temp = path.with_extension("json.tmp");
    if std::fs::write(&temp, text).is_ok() {
        let _ = std::fs::rename(&temp, &path);
    }
}

fn make_token() -> String {
    let mut bytes = Vec::new();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    bytes.extend_from_slice(&now.to_le_bytes());
    bytes.extend_from_slice(&std::process::id().to_le_bytes());
    let hash = blake3::hash(&bytes);
    let alphabet = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut token = String::new();
    for &byte in hash.as_bytes().iter().take(8) {
        token.push(alphabet[(byte as usize) % alphabet.len()] as char);
    }
    token
}

fn local_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    if ip.is_loopback() || ip.is_unspecified() {
        None
    } else {
        Some(ip)
    }
}

/// Отвечает на UDP-broadcast запросы приложения «Проводник» для Android:
/// телефон находит запущенный на ПК Проводник в той же сети Wi-Fi без ввода адреса.
fn spawn_discovery(http_port: u16, pc_id: String) {
    std::thread::spawn(move || {
        let socket = match UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) {
            Ok(socket) => socket,
            Err(_) => return,
        };
        let name = pc_name();
        let mut buffer = [0u8; 512];
        loop {
            let (length, peer) = match socket.recv_from(&mut buffer) {
                Ok(value) => value,
                Err(_) => continue,
            };
            let text = String::from_utf8_lossy(&buffer[..length]);
            let is_discover = serde_json::from_str::<Value>(&text).ok().is_some_and(|value| {
                value.get("app").and_then(Value::as_str) == Some("provodnik")
                    && value.get("type").and_then(Value::as_str) == Some("discover")
            });
            if !is_discover {
                continue;
            }
        let reply = json!({
            "app": "provodnik",
            "type": "offer",
            "v": 1,
            "pc_id": pc_id.clone(),
            "pc_name": name,
            "http_port": http_port,
        })
            .to_string();
            let _ = socket.send_to(reply.as_bytes(), peer);
        }
    });
}

fn pc_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "Компьютер".into())
}

fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .unwrap_or_else(|| PathBuf::from("C:\\"))
}

fn root_list(receive_dir: &Path) -> Vec<Value> {
    let mut roots = Vec::new();
    let home = home_dir();
    roots.push(json!({"name": "Домашняя", "path": home.display().to_string()}));
    if receive_dir.is_dir() {
        let path = receive_dir.display().to_string();
        if !roots.iter().any(|root| root["path"].as_str() == Some(path.as_str())) {
            roots.push(json!({"name": "Загрузки Provodnik", "path": path}));
        }
    }
    for letter in b'C'..=b'Z' {
        let path = format!("{}:\\", letter as char);
        if Path::new(&path).exists() {
            roots.push(json!({"name": format!("Диск {}:", letter as char), "path": path}));
        }
    }
    roots
}

fn make_qr_texture(ctx: &egui::Context, data: &str) -> Option<egui::TextureHandle> {
    let code = qrcode::QrCode::new(data.as_bytes()).ok()?;
    let modules = code.width();
    let colors = code.to_colors();
    let scale = 6usize;
    let border = 2usize;
    let size = (modules + border * 2) * scale;
    let mut rgba = vec![255u8; size * size * 4];
    for y in 0..modules {
        for x in 0..modules {
            if colors[y * modules + x] == qrcode::Color::Dark {
                let px0 = (x + border) * scale;
                let py0 = (y + border) * scale;
                for dy in 0..scale {
                    for dx in 0..scale {
                        let index = ((py0 + dy) * size + px0 + dx) * 4;
                        rgba[index] = 0;
                        rgba[index + 1] = 0;
                        rgba[index + 2] = 0;
                        rgba[index + 3] = 255;
                    }
                }
            }
        }
    }
    let image = egui::ColorImage::from_rgba_unmultiplied([size, size], &rgba);
    Some(ctx.load_texture("phone-link-qr", image, egui::TextureOptions::NEAREST))
}

fn handle_request(request: Request, shared: Arc<Mutex<PhoneShared>>) {
    let method = request.method().as_str().to_string();
    let (path, params) = parse_url(request.url());

    let token_ok = {
        let shared = shared.lock().unwrap();
        params
            .get("token")
            .is_some_and(|token| token == &shared.token)
    };
    if !token_ok {
        respond_json(
            request,
            403,
            json!({"ok": false, "error": "Неверный код подключения"}),
        );
        return;
    }

    let remote_ip = request
        .remote_addr()
        .map(|addr| addr.ip().to_string())
        .unwrap_or_default();

    match (method.as_str(), path.as_str()) {
        ("GET", "/api/hello") => handle_hello(request, shared, &params, remote_ip),
        ("GET", "/api/list") => handle_list(request, shared, &params),
        ("GET", "/api/download") => handle_download(request, shared, &params),
        ("PUT", "/api/upload") | ("POST", "/api/upload") => {
            handle_upload(request, shared, &params)
        }
        ("GET", "/api/inbox") => handle_inbox(request, shared, &params),
        ("GET", "/api/outbox/file") => handle_outbox_file(request, shared, &params),
        _ => respond_json(
            request,
            404,
            json!({"ok": false, "error": "Неизвестный запрос"}),
        ),
    }
}

fn handle_hello(
    request: Request,
    shared: Arc<Mutex<PhoneShared>>,
    params: &HashMap<String, String>,
    remote_ip: String,
) {
    let id = params
        .get("id")
        .map(|value| value.trim().to_string())
        .unwrap_or_default();
    if id.is_empty() || id.len() > 128 {
        respond_json(
            request,
            400,
            json!({"ok": false, "error": "Не указан идентификатор устройства"}),
        );
        return;
    }
    let name: String = params
        .get("name")
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .unwrap_or("Телефон")
        .chars()
        .take(64)
        .collect();
    let payload = {
        let mut shared = shared.lock().unwrap();
        let was_online = shared
            .devices
            .get(&id)
            .is_some_and(|device| device.last_seen.elapsed() <= ONLINE_TIMEOUT);
        let ip = if remote_ip.is_empty() {
            "—".to_string()
        } else {
            remote_ip
        };
        let pending_for_device = shared
            .outbox
            .iter()
            .filter(|item| item.device_id == id || item.device_id == ANY_DEVICE)
            .count();
        shared.devices.insert(
            id.clone(),
            DeviceRecord {
                id,
                name: name.clone(),
                ip: ip.clone(),
                last_seen: Instant::now(),
            },
        );
        if !was_online {
            if pending_for_device > 0 {
                shared.push_log(
                    format!(
                        "Устройство в сети: {name} ({ip}) — ожидает файлов: {pending_for_device}"
                    ),
                    false,
                );
            } else {
                shared.push_log(format!("Телефон подключён: {name} ({ip})"), false);
            }
        }
        let roots = root_list(&shared.receive_dir);
        json!({
            "ok": true,
            "pc_id": shared.pc_id.clone(),
            "pc_name": shared.pc_name.clone(),
            "receive_dir": shared.receive_dir.display().to_string(),
            "home": home_dir().display().to_string(),
            "roots": roots,
        })
    };
    respond_json(request, 200, payload);
}

fn handle_list(
    request: Request,
    shared: Arc<Mutex<PhoneShared>>,
    params: &HashMap<String, String>,
) {
    let default_dir = {
        let shared = shared.lock().unwrap();
        shared.receive_dir.clone()
    };
    let raw = params
        .get("path")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| default_dir.display().to_string());
    let dir = PathBuf::from(&raw);
    if !dir.is_dir() {
        respond_json(
            request,
            404,
            json!({"ok": false, "error": "Папка не найдена"}),
        );
        return;
    }
    let parent = dir
        .parent()
        .map(|parent| parent.display().to_string())
        .filter(|value| !value.is_empty());
    let mut rows: Vec<(bool, String, String, u64)> = Vec::new();
    match std::fs::read_dir(&dir) {
        Ok(entries) => {
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                let Ok(metadata) = entry.metadata() else {
                    continue;
                };
                let is_dir = metadata.is_dir();
                let size = if is_dir { 0 } else { metadata.len() };
                rows.push((is_dir, name, path.display().to_string(), size));
            }
        }
        Err(err) => {
            respond_json(
                request,
                500,
                json!({"ok": false, "error": format!("Не удалось прочитать папку: {err}")}),
            );
            return;
        }
    }
    rows.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
    });
    let entries: Vec<Value> = rows
        .into_iter()
        .map(|(is_dir, name, path, size)| {
            json!({
                "name": name,
                "path": path,
                "is_dir": is_dir,
                "size": size,
            })
        })
        .collect();
    respond_json(
        request,
        200,
        json!({
            "ok": true,
            "path": dir.display().to_string(),
            "parent": parent,
            "entries": entries,
        }),
    );
}

fn handle_download(
    request: Request,
    shared: Arc<Mutex<PhoneShared>>,
    params: &HashMap<String, String>,
) {
    let Some(raw) = params.get("path").filter(|value| !value.trim().is_empty()) else {
        respond_json(request, 400, json!({"ok": false, "error": "Не указан файл"}));
        return;
    };
    let path = PathBuf::from(raw);
    if !path.is_file() {
        respond_json(request, 404, json!({"ok": false, "error": "Файл не найден"}));
        return;
    }
    let name = file_name_of(&path);
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(err) => {
            respond_json(
                request,
                500,
                json!({"ok": false, "error": format!("Не удалось открыть файл: {err}")}),
            );
            return;
        }
    };
    if let Ok(mut shared) = shared.lock() {
        shared.push_log(format!("Скачано на телефон: {name}"), false);
    }
    respond_file(request, file, &name);
}

fn handle_upload(
    mut request: Request,
    shared: Arc<Mutex<PhoneShared>>,
    params: &HashMap<String, String>,
) {
    let default_dir = {
        let shared = shared.lock().unwrap();
        shared.receive_dir.clone()
    };
    let raw_dir = params
        .get("dir")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| default_dir.display().to_string());
    let dir = PathBuf::from(raw_dir);
    if !dir.is_dir() {
        respond_json(
            request,
            404,
            json!({"ok": false, "error": "Папка для загрузки не найдена"}),
        );
        return;
    }
    let raw_name = params.get("name").map(String::as_str).unwrap_or("file.bin");
    let name = safe_file_name(raw_name);
    let target = crate::fs::unique_child(&dir, &name);
    let expected_length = request.body_length();
    let mut file = match File::create(&target) {
        Ok(file) => file,
        Err(err) => {
            respond_json(
                request,
                500,
                json!({"ok": false, "error": format!("Не удалось создать файл: {err}")}),
            );
            return;
        }
    };
    let copy_result = {
        let mut reader = request.as_reader();
        std::io::copy(&mut reader, &mut file)
    };
    drop(file);
    let size = match copy_result {
        Ok(size) if expected_length.is_some_and(|expected| size != expected as u64) => {
            let _ = std::fs::remove_file(&target);
            respond_json(
                request,
                500,
                json!({"ok": false, "error": "Загрузка прервана: файл получен не полностью"}),
            );
            return;
        }
        Ok(size) => size,
        Err(err) => {
            let _ = std::fs::remove_file(&target);
            respond_json(
                request,
                500,
                json!({"ok": false, "error": format!("Не удалось сохранить файл: {err}")}),
            );
            return;
        }
    };
    let final_name = file_name_of(&target);
    if let Ok(mut shared) = shared.lock() {
        shared.push_log(
            format!(
                "Загружено с телефона: {final_name} ({})",
                crate::fs::format_size(size)
            ),
            false,
        );
    }
    respond_json(
        request,
        200,
        json!({
            "ok": true,
            "name": final_name,
            "path": target.display().to_string(),
            "size": size,
        }),
    );
}

fn handle_inbox(
    request: Request,
    shared: Arc<Mutex<PhoneShared>>,
    params: &HashMap<String, String>,
) {
    let device = params
        .get("device")
        .map(|value| value.trim().to_string())
        .unwrap_or_default();
    if device.is_empty() {
        respond_json(
            request,
            400,
            json!({"ok": false, "error": "Не указано устройство"}),
        );
        return;
    }
    let shared = shared.lock().unwrap();
    let mut items: Vec<&OutboxItem> = shared
        .outbox
        .iter()
        .filter(|item| item.device_id == device || item.device_id == ANY_DEVICE)
        .collect();
    items.sort_by_key(|item| item.id);
    let payload_items: Vec<Value> = items
        .into_iter()
        .map(|item| json!({"id": item.id, "name": item.name, "size": item.size}))
        .collect();
    drop(shared);
    respond_json(request, 200, json!({"ok": true, "items": payload_items}));
}

fn handle_outbox_file(
    request: Request,
    shared: Arc<Mutex<PhoneShared>>,
    params: &HashMap<String, String>,
) {
    let Some(id) = params.get("id").and_then(|value| value.parse::<u64>().ok()) else {
        respond_json(request, 400, json!({"ok": false, "error": "Не указан файл"}));
        return;
    };
    let device = params
        .get("device")
        .map(|value| value.trim().to_string())
        .unwrap_or_default();
    let item = {
        let shared = shared.lock().unwrap();
        shared
            .outbox
            .iter()
            .find(|item| {
                item.id == id && (item.device_id == device || item.device_id == ANY_DEVICE)
            })
            .cloned()
    };
    let Some(item) = item else {
        respond_json(
            request,
            404,
            json!({"ok": false, "error": "Файл уже скачан или не найден"}),
        );
        return;
    };
    let file = match File::open(&item.path) {
        Ok(file) => file,
        Err(err) => {
            if let Ok(mut shared) = shared.lock() {
                shared.outbox.retain(|queued| queued.id != item.id);
                shared.push_log(
                    format!("Не удалось отправить {}: {err}", item.name),
                    true,
                );
                shared.persist_outbox();
            }
            respond_json(
                request,
                404,
                json!({"ok": false, "error": format!("Файл недоступен: {err}")}),
            );
            return;
        }
    };
    if let Ok(mut shared) = shared.lock() {
        shared.outbox.retain(|queued| queued.id != item.id);
        shared.push_log(format!("Отправлено на телефон: {}", item.name), false);
        shared.persist_outbox();
    }
    respond_file(request, file, &item.name);
}

fn respond_json(request: Request, status: u16, value: Value) {
    let body = value.to_string();
    let header = Header::from_bytes(&b"Content-Type"[..], &b"application/json; charset=utf-8"[..])
        .unwrap();
    let response = Response::from_string(body)
        .with_status_code(StatusCode(status))
        .with_header(header)
        .with_header(Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap());
    let _ = request.respond(response);
}

fn respond_file(request: Request, file: File, name: &str) {
    let disposition = content_disposition(name);
    let response = Response::from_file(file)
        .with_header(
            Header::from_bytes(&b"Content-Type"[..], &b"application/octet-stream"[..]).unwrap(),
        )
        .with_header(
            Header::from_bytes(&b"Content-Disposition"[..], disposition.as_bytes()).unwrap(),
        )
        .with_header(Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap());
    let _ = request.respond(response);
}

fn parse_url(url: &str) -> (String, HashMap<String, String>) {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let mut params = HashMap::new();
    for part in query.split('&') {
        if part.is_empty() {
            continue;
        }
        let (key, value) = part.split_once('=').unwrap_or((part, ""));
        params.insert(percent_decode(key), percent_decode(value));
    }
    (path.to_string(), params)
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex_value(bytes[index + 1]), hex_value(bytes[index + 2])) {
                out.push((high << 4) | low);
                index += 3;
                continue;
            }
        }
        if bytes[index] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[index]);
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_encode(input: &str) -> String {
    let mut out = String::new();
    for &byte in input.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn content_disposition(name: &str) -> String {
    let ascii: String = name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let ascii = ascii.trim_matches(['_', '.']);
    let ascii = if ascii.is_empty() { "file" } else { ascii };
    format!(
        "attachment; filename=\"{}\"; filename*=UTF-8''{}",
        ascii,
        percent_encode(name)
    )
}

fn safe_file_name(name: &str) -> String {
    let base = name
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(name)
        .trim();
    let cleaned: String = base
        .chars()
        .map(|ch| {
            if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
            {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches('.').trim().to_string();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "file.bin".into()
    } else {
        cleaned
    }
}

fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|value| value.to_string_lossy().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "file.bin".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    fn http_get(port: u16, path: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut response = String::new();
        let _ = stream.read_to_string(&mut response);
        let status = response
            .split_whitespace()
            .nth(1)
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        (status, response)
    }

    fn port_of(base_url: &str) -> u16 {
        let rest = base_url.trim_start_matches("http://");
        let host_port = rest.split('/').next().unwrap_or(rest);
        host_port
            .rsplit(':')
            .next()
            .and_then(|value| value.parse().ok())
            .unwrap()
    }

    #[test]
    fn offline_queue_persists_and_delivers_on_reconnect() {
        let root = std::env::temp_dir().join(format!("provodnik-qtest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let appdata = root.join("appdata");
        let receive_dir = root.join("receive");
        let src_dir = root.join("src");
        std::fs::create_dir_all(&receive_dir).unwrap();
        std::fs::create_dir_all(&src_dir).unwrap();
        let previous_appdata = std::env::var_os("APPDATA");
        std::env::set_var("APPDATA", &appdata);

        let src = src_dir.join("отчёт.txt");
        std::fs::write(&src, b"hello offline").unwrap();

        let ctx = egui::Context::default();
        let state = PhoneState::start(receive_dir.clone(), &ctx);
        assert!(state.error.is_none());

        // Файл ставится в очередь, хотя ни одного устройства в сети нет.
        let queued = state.queue_files(&[src.clone()], None).unwrap();
        assert_eq!(queued, 1);
        let snapshot = state.snapshot();
        assert_eq!(snapshot.pending, 1);
        assert_eq!(snapshot.queued[0].target, "Любое устройство");
        assert!(appdata.join("provodnik").join("phone_outbox.json").is_file());
        let pc_id_file = appdata.join("provodnik").join("pc_id.txt");
        assert!(pc_id_file.is_file());
        let pc_id_first = std::fs::read_to_string(&pc_id_file).unwrap().trim().to_string();
        assert!(!pc_id_first.is_empty());
        let token = state.token.clone();
        drop(state);

        // Перезапуск Проводника: очередь, код и pc_id восстановлены с диска.
        let state = PhoneState::start(receive_dir.clone(), &ctx);
        assert_eq!(state.token, token);
        assert_eq!(
            std::fs::read_to_string(&pc_id_file).unwrap().trim(),
            pc_id_first
        );
        assert_eq!(state.snapshot().pending, 1);
        let port = port_of(&state.base_url);

        // Устройство появилось в сети и видит файл во входящих.
        let (status, hello_body) =
            http_get(port, &format!("/api/hello?token={token}&id=dev-1&name=Phone"));
        assert_eq!(status, 200);
        assert!(
            hello_body.contains(&format!("\"pc_id\":\"{pc_id_first}\"")),
            "hello body: {hello_body}"
        );
        let (status, body) = http_get(
            port,
            &format!("/api/inbox?token={token}&device=dev-1"),
        );
        assert_eq!(status, 200);
        assert!(body.contains("отчёт.txt"), "inbox body: {body}");
        let id = state.snapshot().queued[0].id;

        // Скачивание отдаёт содержимое и убирает файл из очереди (в том числе на диске).
        let (status, body) = http_get(
            port,
            &format!("/api/outbox/file?token={token}&id={id}&device=dev-1"),
        );
        assert_eq!(status, 200);
        assert!(body.contains("hello offline"));
        assert_eq!(state.snapshot().pending, 0);
        let saved = std::fs::read_to_string(appdata.join("provodnik").join("phone_outbox.json")).unwrap();
        assert!(!saved.contains("отчёт.txt"));

        // Файл, адресованный конкретному устройству, ждёт именно его.
        let src2 = src_dir.join("second.bin");
        std::fs::write(&src2, b"second").unwrap();
        state.queue_files(&[src2], Some("slow-phone")).unwrap();
        assert_eq!(state.snapshot().pending, 1);
        let (status, body) = http_get(
            port,
            &format!("/api/inbox?token={token}&device=dev-1"),
        );
        assert_eq!(status, 200);
        assert!(!body.contains("second.bin"));
        let (status, body) = http_get(
            port,
            &format!("/api/inbox?token={token}&device=slow-phone"),
        );
        assert_eq!(status, 200);
        assert!(body.contains("second.bin"));

        // Загрузка с телефона на ПК по-прежнему работает.
        let upload_path = format!("/api/upload?token={token}&name=from-phone.txt");
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let payload = b"uploaded";
        write!(
            stream,
            "PUT {upload_path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
            payload.len()
        )
        .unwrap();
        stream.write_all(payload).unwrap();
        let mut response = String::new();
        let _ = stream.read_to_string(&mut response);
        assert!(response.starts_with("HTTP/1.1 200"), "upload response: {response}");
        assert!(receive_dir.join("from-phone.txt").is_file());

        // Обрыв загрузки не должен оставлять недописанный файл на диске.
        let partial_path = format!("/api/upload?token={token}&name=partial.bin");
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(
            stream,
            "PUT {partial_path} HTTP/1.1\r\nHost: localhost\r\nContent-Length: 100000\r\n\r\n"
        )
        .unwrap();
        stream.write_all(&[b'x'; 100]).unwrap();
        drop(stream);
        std::thread::sleep(Duration::from_millis(500));
        assert!(
            !receive_dir.join("partial.bin").exists(),
            "обрыв загрузки оставил недописанный файл"
        );

        match previous_appdata {
            Some(value) => std::env::set_var("APPDATA", value),
            None => std::env::remove_var("APPDATA"),
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
