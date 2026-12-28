use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use eframe::egui;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const ONLINE_TIMEOUT: Duration = Duration::from_secs(12);
const DISCOVERY_PORT: u16 = 38474;
const PREFERRED_HTTPS_PORT: u16 = 38473;
/// Особый адресат: файл из очереди может забрать любое подключившееся устройство.
const ANY_DEVICE: &str = "*";

struct DeviceRecord {
    id: String,
    name: String,
    ip: String,
    login: String,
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
    login: String,
    password: String,
    fingerprint: String,
    pc_id: String,
    pc_name: String,
    receive_dir: PathBuf,
    phone_clients: HashMap<String, String>,
    devices: HashMap<String, DeviceRecord>,
    outbox: Vec<OutboxItem>,
    next_outbox_id: u64,
    log: VecDeque<TransferEvent>,
    port: u16,
    local_ip: Option<IpAddr>,
    public_ip: Option<String>,
    public_url: Option<String>,
    upnp_ok: bool,
    upnp_error: Option<String>,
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
    pub login: String,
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
    pub login: String,
    pub password: String,
    pub fingerprint: String,
    pub local_url: String,
    pub public_url: Option<String>,
    pub upnp_ok: bool,
    pub upnp_error: Option<String>,
    pub link_url: String,
}

pub struct PhoneState {
    shared: Arc<Mutex<PhoneShared>>,
    pub open: bool,
    pub view_marker: Option<(u64, PathBuf, bool, bool)>,
    pub login: String,
    pub password: String,
    pub fingerprint: String,
    pub local_url: String,
    pub pc_name: String,
    pub receive_dir: PathBuf,
    pub error: Option<String>,
    pub qr: Option<egui::TextureHandle>,
    qr_link: String,
}

impl PhoneState {
    pub fn start(receive_dir: PathBuf, ctx: &egui::Context) -> Self {
        let _ = std::fs::create_dir_all(&receive_dir);
        let (login, password) = load_or_make_credentials();
        let phone_clients = load_phone_clients();
        let pc_id = load_or_make_pc_id();
        let pc_name = pc_name();
        let restored = load_outbox();

        let (cert_der, key_der) = match load_or_make_tls_identity() {
            Ok(pair) => pair,
            Err(err) => {
                return Self::failed(
                    receive_dir,
                    login,
                    password,
                    String::new(),
                    pc_name,
                    format!("Не удалось подготовить защищённое подключение: {err}"),
                );
            }
        };
        let fingerprint = fingerprint_hex(&cert_der);

        let mut bound = None;
        let mut last_error = String::new();
        for port in PREFERRED_HTTPS_PORT..=PREFERRED_HTTPS_PORT + 47 {
            match TcpListener::bind(("0.0.0.0", port)) {
                Ok(listener) => {
                    bound = Some((listener, port));
                    break;
                }
                Err(err) => last_error = err.to_string(),
            }
        }
        let Some((listener, port)) = bound else {
            return Self::failed(
                receive_dir,
                login,
                password,
                fingerprint,
                pc_name,
                format!("Не удалось запустить защищённый сервер обмена: {last_error}"),
            );
        };
        let tls_config = match build_tls_config(cert_der, key_der) {
            Ok(config) => Arc::new(config),
            Err(err) => {
                return Self::failed(
                    receive_dir,
                    login,
                    password,
                    fingerprint,
                    pc_name,
                    format!("Не удалось настроить TLS: {err}"),
                );
            }
        };

        let local = local_ip();
        let local_url = format!(
            "https://{}:{}/",
            local.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST)),
            port
        );
        let shared = Arc::new(Mutex::new(PhoneShared {
            login: login.clone(),
            password: password.clone(),
            fingerprint: fingerprint.clone(),
            pc_id: pc_id.clone(),
            pc_name: pc_name.clone(),
            receive_dir: receive_dir.clone(),
            phone_clients,
            devices: HashMap::new(),
            outbox: restored.items,
            next_outbox_id: restored.next_id,
            log: VecDeque::new(),
            port,
            local_ip: local,
            public_ip: None,
            public_url: None,
            upnp_ok: false,
            upnp_error: None,
        }));

        let server_shared = shared.clone();
        let server_config = tls_config.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let shared = server_shared.clone();
                let config = server_config.clone();
                std::thread::spawn(move || {
                    let Ok(conn) = ServerConnection::new(config) else {
                        return;
                    };
                    let remote_ip = stream
                        .peer_addr()
                        .map(|addr| addr.ip().to_string())
                        .unwrap_or_default();
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(120)));
                    let mut tls = StreamOwned::new(conn, stream);
                    let _ = serve_connection(&mut tls, shared, remote_ip);
                });
            }
        });
        spawn_discovery(port, pc_id, fingerprint.clone());
        spawn_internet_setup(shared.clone(), local, port);

        let link = build_link(&local_url, &login, &password, &fingerprint);
        let qr = make_qr_texture(ctx, &link);
        Self {
            shared,
            open: false,
            view_marker: None,
            login,
            password,
            fingerprint,
            local_url,
            pc_name,
            receive_dir,
            error: None,
            qr,
            qr_link: link,
        }
    }

    fn failed(
        receive_dir: PathBuf,
        login: String,
        password: String,
        fingerprint: String,
        pc_name: String,
        error: String,
    ) -> Self {
        Self {
            shared: Arc::new(Mutex::new(PhoneShared {
                login: login.clone(),
                password: password.clone(),
                fingerprint: fingerprint.clone(),
                pc_id: String::new(),
                pc_name: pc_name.clone(),
                receive_dir: receive_dir.clone(),
                phone_clients: HashMap::new(),
                devices: HashMap::new(),
                outbox: Vec::new(),
                next_outbox_id: 1,
                log: VecDeque::new(),
                port: 0,
                local_ip: None,
                public_ip: None,
                public_url: None,
                upnp_ok: false,
                upnp_error: None,
            })),
            open: false,
            view_marker: None,
            login,
            password,
            fingerprint,
            local_url: String::new(),
            pc_name,
            receive_dir,
            error: Some(error),
            qr: None,
            qr_link: String::new(),
        }
    }

    pub fn link_url(&self) -> String {
        let shared = self.shared.lock().unwrap();
        let base = shared
            .public_url
            .as_deref()
            .unwrap_or(&self.local_url)
            .to_string();
        build_link(&base, &shared.login, &shared.password, &shared.fingerprint)
    }

    pub fn refresh_qr(&mut self, ctx: &egui::Context) {
        let link = self.link_url();
        if link.is_empty() || link == self.qr_link {
            return;
        }
        self.qr = make_qr_texture(ctx, &link);
        self.qr_link = link;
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
                    login: device.login.clone(),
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
        let base = shared
            .public_url
            .clone()
            .unwrap_or_else(|| self.local_url.clone());
        PhoneSnapshot {
            devices,
            pending: shared.outbox.len(),
            queued,
            log,
            login: shared.login.clone(),
            password: shared.password.clone(),
            fingerprint: shared.fingerprint.clone(),
            local_url: self.local_url.clone(),
            public_url: shared.public_url.clone(),
            upnp_ok: shared.upnp_ok,
            upnp_error: shared.upnp_error.clone(),
            link_url: build_link(
                &base,
                &shared.login,
                &shared.password,
                &shared.fingerprint,
            ),
        }
    }

    pub fn online_devices(&self) -> Vec<PhoneDeviceView> {
        self.snapshot()
            .devices
            .into_iter()
            .filter(|device| device.online)
            .collect()
    }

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
                        "В очереди до подключения: {name} ({size_text}) — отправится, когда устройство появится на связи"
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

fn credentials_store() -> Option<PathBuf> {
    state_dir().map(|dir| dir.join("phone_credentials.json"))
}

fn phone_clients_store() -> Option<PathBuf> {
    state_dir().map(|dir| dir.join("phone_clients.json"))
}

fn tls_cert_store() -> Option<PathBuf> {
    state_dir().map(|dir| dir.join("phone_tls_cert.der"))
}

fn tls_key_store() -> Option<PathBuf> {
    state_dir().map(|dir| dir.join("phone_tls_key.der"))
}

fn pc_id_store() -> Option<PathBuf> {
    state_dir().map(|dir| dir.join("pc_id.txt"))
}

#[derive(Serialize, Deserialize)]
struct PersistedCredentials {
    login: String,
    password: String,
}

const TOKEN_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const LOGIN_ALPHABET: &[u8] = b"abcdefghijkmnopqrstuvwxyz23456789";

fn random_bytes(len: usize) -> Vec<u8> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut out = Vec::with_capacity(len);
    let mut round = 0u64;
    while out.len() < len {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let mut seed = Vec::new();
        seed.extend_from_slice(&now.to_le_bytes());
        seed.extend_from_slice(&std::process::id().to_le_bytes());
        seed.extend_from_slice(&COUNTER.fetch_add(1, Ordering::Relaxed).to_le_bytes());
        seed.extend_from_slice(&round.to_le_bytes());
        let hash = blake3::hash(&seed);
        out.extend_from_slice(hash.as_bytes());
        round += 1;
    }
    out.truncate(len);
    out
}

fn random_string(alphabet: &[u8], len: usize) -> String {
    random_bytes(len)
        .into_iter()
        .map(|byte| alphabet[(byte as usize) % alphabet.len()] as char)
        .collect()
}

fn load_or_make_credentials() -> (String, String) {
    if let Some(path) = credentials_store() {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(saved) = serde_json::from_str::<PersistedCredentials>(&text) {
                let login = saved.login.trim().to_string();
                let password = saved.password.trim().to_string();
                if (4..=64).contains(&login.len())
                    && login
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
                    && (8..=128).contains(&password.len())
                    && password.chars().all(|ch| ch.is_ascii_graphic())
                {
                    return (login, password);
                }
            }
        }
    }
    let login = format!("pc-{}", random_string(LOGIN_ALPHABET, 8));
    let password = random_string(TOKEN_ALPHABET, 16);
    if let Some(path) = credentials_store() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let data = PersistedCredentials {
            login: login.clone(),
            password: password.clone(),
        };
        if let Ok(text) = serde_json::to_string_pretty(&data) {
            let _ = std::fs::write(path, text);
        }
    }
    (login, password)
}

fn load_phone_clients() -> HashMap<String, String> {
    let Some(path) = phone_clients_store() else {
        return HashMap::new();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

fn save_phone_clients(clients: &HashMap<String, String>) {
    let Some(path) = phone_clients_store() else {
        return;
    };
    let Some(parent) = path.parent() else {
        return;
    };
    let _ = std::fs::create_dir_all(parent);
    if let Ok(text) = serde_json::to_string_pretty(clients) {
        let temp = path.with_extension("json.tmp");
        if std::fs::write(&temp, text).is_ok() {
            let _ = std::fs::rename(&temp, &path);
        }
    }
}

fn load_or_make_tls_identity() -> Result<(Vec<u8>, Vec<u8>), String> {
    if let (Some(cert_path), Some(key_path)) = (tls_cert_store(), tls_key_store()) {
        if let (Ok(cert), Ok(key)) = (std::fs::read(cert_path), std::fs::read(key_path)) {
            if cert.len() > 64 && key.len() > 32 {
                return Ok((cert, key));
            }
        }
    }
    let key_pair = rcgen::KeyPair::generate().map_err(|err| err.to_string())?;
    let params = rcgen::CertificateParams::new(vec![
        "provodnik.local".to_string(),
        "localhost".to_string(),
    ])
    .map_err(|err| err.to_string())?;
    let cert = params
        .self_signed(&key_pair)
        .map_err(|err| err.to_string())?;
    let cert_der = cert.der().to_vec();
    let key_der = key_pair.serialize_der();
    if let (Some(cert_path), Some(key_path)) = (tls_cert_store(), tls_key_store()) {
        if let Some(parent) = cert_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(cert_path, &cert_der);
        let _ = std::fs::write(key_path, &key_der);
    }
    Ok((cert_der, key_der))
}

fn fingerprint_hex(cert_der: &[u8]) -> String {
    let digest = Sha256::digest(cert_der);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[allow(deprecated)]
fn build_tls_config(cert_der: Vec<u8>, key_der: Vec<u8>) -> Result<ServerConfig, String> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|err| err.to_string())?
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(cert_der)],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_der)),
        )
        .map_err(|err| err.to_string())?;
    Ok(config)
}

fn build_link(base_url: &str, login: &str, password: &str, fingerprint: &str) -> String {
    if base_url.is_empty() {
        return String::new();
    }
    format!(
        "{}?login={}&password={}&fp={}",
        base_url.trim_end_matches('/'),
        percent_encode(login),
        percent_encode(password),
        percent_encode(fingerprint)
    )
}

/// Постоянный идентификатор компьютера. Телефон хранит его в подключении,
/// чтобы узнавать этот ПК после смены адреса.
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
    let pc_id = format!("pc-{}", random_string(LOGIN_ALPHABET, 12));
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

fn spawn_internet_setup(shared: Arc<Mutex<PhoneShared>>, local: Option<IpAddr>, port: u16) {
    std::thread::spawn(move || {
        let Some(local_ip) = local else {
            if let Ok(mut shared) = shared.lock() {
                shared.upnp_error = Some(
                    "Не удалось определить адрес компьютера в сети — проверьте подключение к интернету."
                        .into(),
                );
            }
            return;
        };
        let mapped = upnp_map_port(local_ip, port);
        let external = mapped
            .as_ref()
            .ok()
            .cloned()
            .or_else(public_ip_http);
        let public_url = external
            .as_ref()
            .map(|ip| format!("https://{}:{}/", ip.trim(), port));
        if let Ok(mut shared) = shared.lock() {
            shared.public_ip = external.clone();
            shared.public_url = public_url;
            match mapped {
                Ok(_) => {
                    shared.upnp_ok = true;
                    shared.upnp_error = None;
                    if let Some(ip) = &external {
                        shared.push_log(
                            format!("Доступ через интернет открыт: https://{ip}:{port}/"),
                            false,
                        );
                    }
                }
                Err(err) => {
                    shared.upnp_ok = false;
                    shared.upnp_error = Some(format!(
                        "Не удалось автоматически открыть порт на роутере ({err}). При необходимости пробросьте TCP-порт {port} на {local_ip} вручную."
                    ));
                }
            }
        }
    });
}

fn http_agent(timeout: Duration) -> ureq::Agent {
    ureq::config::Config::builder()
        .user_agent("Provodnik-PhoneLink/1.0")
        .timeout_global(Some(timeout))
        .build()
        .new_agent()
}

fn public_ip_http() -> Option<String> {
    let agent = http_agent(Duration::from_secs(6));
    let mut response = agent.get("https://api.ipify.org").call().ok()?;
    let text = response.body_mut().read_to_string().ok()?;
    let ip = text.trim().to_string();
    if ip.is_empty() || ip.len() > 64 {
        None
    } else {
        Some(ip)
    }
}

fn upnp_map_port(local_ip: IpAddr, port: u16) -> Result<String, String> {
    let (service, control_url, location) = upnp_find_control()
        .ok_or_else(|| "UPnP-роутер не найден".to_string())?;
    let control_url = resolve_control_url(&location, &control_url);
    let agent = http_agent(Duration::from_secs(5));

    let soap = |action: &str, args: &str| -> Result<String, String> {
        let body = format!(
            "<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:{action} xmlns:u=\"{service}\">{args}</u:{action}></s:Body></s:Envelope>"
        );
        let mut response = agent
            .post(&control_url)
            .header("Content-Type", "text/xml; charset=\"utf-8\"")
            .header("SOAPAction", &format!("\"{service}#{action}\""))
            .send(body.as_str())
            .map_err(|err| format!("роутер отклонил запрос: {err}"))?;
        response
            .body_mut()
            .read_to_string()
            .map_err(|err| err.to_string())
    };

    let mapping_response = soap(
        "AddPortMapping",
        &format!(
            "<NewRemoteHost></NewRemoteHost><NewExternalPort>{port}</NewExternalPort><NewProtocol>TCP</NewProtocol><NewInternalPort>{port}</NewInternalPort><NewInternalClient>{local_ip}</NewInternalClient><NewEnabled>1</NewEnabled><NewPortMappingDescription>Provodnik</NewPortMappingDescription><NewLeaseDuration>0</NewLeaseDuration>"
        ),
    );
    let ip_xml = soap("GetExternalIPAddress", "")?;
    let external_ip = extract_xml_tag(&ip_xml, "NewExternalIPAddress")
        .unwrap_or_default()
        .trim()
        .to_string();
    mapping_response?;
    if external_ip.is_empty() {
        return Err("роутер не сообщил внешний IP".into());
    }
    Ok(external_ip)
}

fn upnp_find_control() -> Option<(String, String, String)> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket
        .set_read_timeout(Some(Duration::from_millis(450)))
        .ok()?;
    let discover = "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: urn:schemas-upnp-org:device:InternetGatewayDevice:1\r\n\r\n";
    socket
        .send_to(discover.as_bytes(), "239.255.255.250:1900")
        .ok()?;
    let started = Instant::now();
    let mut locations: Vec<String> = Vec::new();
    let mut buffer = [0u8; 4096];
    while started.elapsed() < Duration::from_millis(1800) && locations.len() < 3 {
        let Ok((length, _)) = socket.recv_from(&mut buffer) else {
            continue;
        };
        let text = String::from_utf8_lossy(&buffer[..length]);
        for line in text.lines() {
            if let Some((key, value)) = line.split_once(':') {
                if key.trim().eq_ignore_ascii_case("LOCATION") {
                    let location = value.trim().to_string();
                    if !location.is_empty() && !locations.contains(&location) {
                        locations.push(location);
                    }
                }
            }
        }
    }
    let agent = http_agent(Duration::from_secs(3));
    for location in locations {
        let Ok(mut response) = agent.get(&location).call() else {
            continue;
        };
        let Ok(xml) = response.body_mut().read_to_string() else {
            continue;
        };
        if let Some((service, control)) = parse_upnp_service(&xml) {
            return Some((service, control, location));
        }
    }
    None
}

fn parse_upnp_service(xml: &str) -> Option<(String, String)> {
    for kind in ["WANIPConnection", "WANPPPConnection"] {
        let Some(index) = xml.find(kind) else {
            continue;
        };
        let service_start = xml[..index].rfind("<serviceType>")?;
        let service_end = xml[service_start..index].find("</serviceType>")? + service_start;
        let service = xml[service_start + "<serviceType>".len()..service_end]
            .trim()
            .to_string();
        let block_end = xml[index..]
            .find("</service>")
            .map(|value| index + value)
            .unwrap_or(xml.len());
        let control_start = xml[index..block_end].find("<controlURL>")? + index;
        let control_end = xml[control_start..].find("</controlURL>")? + control_start;
        let control = xml[control_start + "<controlURL>".len()..control_end]
            .trim()
            .to_string();
        if !service.is_empty() && !control.is_empty() {
            return Some((service, control));
        }
    }
    None
}

fn resolve_control_url(location: &str, control: &str) -> String {
    if control.starts_with("http://") || control.starts_with("https://") {
        return control.to_string();
    }
    let origin = location
        .split_once("://")
        .and_then(|(scheme, rest)| {
            rest.split_once('/')
                .map(|(host, _)| format!("{scheme}://{host}"))
        })
        .or_else(|| {
            location
                .split_once("://")
                .map(|(scheme, host)| format!("{scheme}://{host}"))
        })
        .unwrap_or_default();
    if control.starts_with('/') {
        format!("{origin}{control}")
    } else {
        format!("{origin}/{control}")
    }
}

fn extract_xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(xml[start..end].to_string())
}

/// Отвечает на UDP-broadcast запросы приложения «Проводник» для Android:
/// телефон находит запущенный на ПК Проводник в локальной сети.
fn spawn_discovery(port: u16, pc_id: String, fingerprint: String) {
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
                "v": 2,
                "scheme": "https",
                "pc_id": pc_id.clone(),
                "pc_name": name,
                "http_port": port,
                "https_port": port,
                "fp": fingerprint.clone(),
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

struct HttpRequest {
    method: String,
    target: String,
    headers: HashMap<String, String>,
    content_length: Option<u64>,
}

impl HttpRequest {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

fn read_http_request<S: Read>(stream: &mut S) -> io::Result<Option<HttpRequest>> {
    let mut head = Vec::with_capacity(1024);
    let mut byte = [0u8; 1];
    loop {
        match stream.read(&mut byte) {
            Ok(0) => {
                if head.is_empty() {
                    return Ok(None);
                }
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "неполный HTTP-заголовок",
                ));
            }
            Ok(_) => {
                head.push(byte[0]);
                if head.len() > 64 * 1024 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "слишком большой HTTP-заголовок",
                    ));
                }
                if head.ends_with(b"\r\n\r\n") {
                    break;
                }
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
    }
    let text = String::from_utf8_lossy(&head);
    let mut lines = text.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_ascii_uppercase();
    let target = parts.next().unwrap_or("").to_string();
    if method.is_empty() || target.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "некорректный HTTP-запрос",
        ));
    }
    let mut headers = HashMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some((key, value)) = line.split_once(':') {
            headers.insert(key.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    let content_length = headers
        .get("content-length")
        .and_then(|value| value.parse::<u64>().ok());
    Ok(Some(HttpRequest {
        method,
        target,
        headers,
        content_length,
    }))
}

fn serve_connection<S: Read + Write>(
    stream: &mut S,
    shared: Arc<Mutex<PhoneShared>>,
    remote_ip: String,
) -> io::Result<()> {
    let Some(request) = read_http_request(stream)? else {
        return Ok(());
    };
    let (path, params) = parse_url(&request.target);
    if let Err(message) = authenticate(&request, &shared) {
        return respond_json(
            stream,
            401,
            json!({"ok": false, "error": message}),
        );
    }
    let phone_login = request
        .header("x-phone-login")
        .unwrap_or("")
        .trim()
        .to_string();
    match (request.method.as_str(), path.as_str()) {
        ("GET", "/api/hello") => {
            handle_hello(stream, shared, &params, remote_ip, &phone_login)
        }
        ("GET", "/api/list") => handle_list(stream, shared, &params),
        ("GET", "/api/download") => handle_download(stream, shared, &params),
        ("PUT", "/api/upload") | ("POST", "/api/upload") => {
            handle_upload(stream, shared, &params, request.content_length)
        }
        ("GET", "/api/inbox") => handle_inbox(stream, shared, &params),
        ("GET", "/api/outbox/file") => handle_outbox_file(stream, shared, &params),
        _ => respond_json(stream, 404, json!({"ok": false, "error": "Неизвестный запрос"})),
    }
}

fn constant_eq(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    let mut diff = a.len() ^ b.len();
    let max = a.len().max(b.len());
    for index in 0..max {
        let left = *a.get(index).unwrap_or(&0);
        let right = *b.get(index).unwrap_or(&0);
        diff |= (left ^ right) as usize;
    }
    diff == 0
}

fn authenticate(request: &HttpRequest, shared: &Arc<Mutex<PhoneShared>>) -> Result<(), String> {
    let header = request.header("authorization").unwrap_or("");
    let raw = header
        .strip_prefix("Basic ")
        .or_else(|| header.strip_prefix("basic "))
        .and_then(|value| {
            base64::engine::general_purpose::STANDARD
                .decode(value.trim())
                .ok()
        })
        .and_then(|bytes| String::from_utf8(bytes).ok());
    let Some((login, password)) = raw.as_deref().and_then(|value| value.split_once(':')) else {
        return Err("Требуется логин и пароль компьютера".into());
    };
    let phone_login = request.header("x-phone-login").unwrap_or("").trim();
    let phone_password = request.header("x-phone-password").unwrap_or("");
    if phone_login.is_empty()
        || phone_login.len() > 80
        || !phone_login
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return Err("Не указан логин телефона".into());
    }
    if phone_password.is_empty() || phone_password.len() > 256 {
        return Err("Не указан пароль телефона".into());
    }
    let phone_hash = blake3::hash(phone_password.as_bytes()).to_hex().to_string();
    let mut guard = shared.lock().unwrap();
    if !constant_eq(login, &guard.login) || !constant_eq(password, &guard.password) {
        return Err("Неверный логин или пароль компьютера".into());
    }
    match guard.phone_clients.get(phone_login) {
        Some(expected) if constant_eq(expected, &phone_hash) => Ok(()),
        Some(_) => Err("Неверный логин или пароль телефона".into()),
        None => {
            guard
                .phone_clients
                .insert(phone_login.to_string(), phone_hash);
            let clients = guard.phone_clients.clone();
            drop(guard);
            save_phone_clients(&clients);
            Ok(())
        }
    }
}

fn handle_hello<S: Write>(
    stream: &mut S,
    shared: Arc<Mutex<PhoneShared>>,
    params: &HashMap<String, String>,
    remote_ip: String,
    phone_login: &str,
) -> io::Result<()> {
    let id = params
        .get("id")
        .map(|value| value.trim().to_string())
        .unwrap_or_default();
    if id.is_empty() || id.len() > 128 {
        return respond_json(
            stream,
            400,
            json!({"ok": false, "error": "Не указан идентификатор устройства"}),
        );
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
                login: phone_login.to_string(),
                last_seen: Instant::now(),
            },
        );
        if !was_online {
            if pending_for_device > 0 {
                shared.push_log(
                    format!(
                        "Устройство на связи: {name} ({ip}) — ожидает файлов: {pending_for_device}"
                    ),
                    false,
                );
            } else {
                shared.push_log(
                    format!("Телефон подключён: {name} ({ip}, логин {phone_login})"),
                    false,
                );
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
    respond_json(stream, 200, payload)
}

fn handle_list<S: Write>(
    stream: &mut S,
    shared: Arc<Mutex<PhoneShared>>,
    params: &HashMap<String, String>,
) -> io::Result<()> {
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
        return respond_json(
            stream,
            404,
            json!({"ok": false, "error": "Папка не найдена"}),
        );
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
                if should_skip_phone_entry(&name, &metadata) {
                    continue;
                }
                let is_dir = metadata.is_dir();
                let size = if is_dir { 0 } else { metadata.len() };
                rows.push((is_dir, name, path.display().to_string(), size));
            }
        }
        Err(err) => {
            return respond_json(
                stream,
                500,
                json!({"ok": false, "error": format!("Не удалось прочитать папку: {err}")}),
            );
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
        stream,
        200,
        json!({
            "ok": true,
            "path": dir.display().to_string(),
            "parent": parent,
            "entries": entries,
        }),
    )
}

/// Скрывает от телефона системные/скрытые элементы и точки повторной обработки
/// (например, desktop.ini, All Users, Default User), которые Проводник Windows
/// не открывает как обычные файлы.
fn should_skip_phone_entry(name: &str, metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
        const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes()
            & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_REPARSE_POINT)
            != 0
        {
            return true;
        }
    }
    let _ = metadata;
    matches!(
        name.to_ascii_lowercase().as_str(),
        "desktop.ini" | "thumbs.db" | "$recycle.bin" | "system volume information"
    )
}

fn handle_download<S: Write>(
    stream: &mut S,
    shared: Arc<Mutex<PhoneShared>>,
    params: &HashMap<String, String>,
) -> io::Result<()> {
    let Some(raw) = params.get("path").filter(|value| !value.trim().is_empty()) else {
        return respond_json(stream, 400, json!({"ok": false, "error": "Не указан файл"}));
    };
    let path = PathBuf::from(raw);
    if path.is_dir() {
        return respond_json(
            stream,
            400,
            json!({"ok": false, "error": "Это папка, а не файл"}),
        );
    }
    if !path.is_file() {
        return respond_json(stream, 404, json!({"ok": false, "error": "Файл не найден"}));
    }
    let name = file_name_of(&path);
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(err) => {
            return respond_json(
                stream,
                500,
                json!({"ok": false, "error": format!("Не удалось открыть файл: {err}")}),
            );
        }
    };
    if let Ok(mut shared) = shared.lock() {
        shared.push_log(format!("Скачано на телефон: {name}"), false);
    }
    respond_file(stream, file, &name)
}

fn handle_upload<S: Read + Write>(
    stream: &mut S,
    shared: Arc<Mutex<PhoneShared>>,
    params: &HashMap<String, String>,
    content_length: Option<u64>,
) -> io::Result<()> {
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
        return respond_json(
            stream,
            404,
            json!({"ok": false, "error": "Папка для загрузки не найдена"}),
        );
    }
    let raw_name = params.get("name").map(String::as_str).unwrap_or("file.bin");
    let name = safe_file_name(raw_name);
    let target = crate::fs::unique_child(&dir, &name);
    let mut file = match File::create(&target) {
        Ok(file) => file,
        Err(err) => {
            return respond_json(
                stream,
                500,
                json!({"ok": false, "error": format!("Не удалось создать файл: {err}")}),
            );
        }
    };
    let expected = content_length.unwrap_or(0);
    let copy_result = {
        let mut reader = stream.take(expected);
        io::copy(&mut reader, &mut file)
    };
    drop(file);
    let size = match copy_result {
        Ok(size) if content_length.is_some_and(|expected| size != expected) => {
            let _ = std::fs::remove_file(&target);
            return respond_json(
                stream,
                500,
                json!({"ok": false, "error": "Загрузка прервана: файл получен не полностью"}),
            );
        }
        Ok(size) => size,
        Err(err) => {
            let _ = std::fs::remove_file(&target);
            return respond_json(
                stream,
                500,
                json!({"ok": false, "error": format!("Не удалось сохранить файл: {err}")}),
            );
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
        stream,
        200,
        json!({
            "ok": true,
            "name": final_name,
            "path": target.display().to_string(),
            "size": size,
        }),
    )
}

fn handle_inbox<S: Write>(
    stream: &mut S,
    shared: Arc<Mutex<PhoneShared>>,
    params: &HashMap<String, String>,
) -> io::Result<()> {
    let device = params
        .get("device")
        .map(|value| value.trim().to_string())
        .unwrap_or_default();
    if device.is_empty() {
        return respond_json(
            stream,
            400,
            json!({"ok": false, "error": "Не указано устройство"}),
        );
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
    respond_json(stream, 200, json!({"ok": true, "items": payload_items}))
}

fn handle_outbox_file<S: Write>(
    stream: &mut S,
    shared: Arc<Mutex<PhoneShared>>,
    params: &HashMap<String, String>,
) -> io::Result<()> {
    let Some(id) = params.get("id").and_then(|value| value.parse::<u64>().ok()) else {
        return respond_json(stream, 400, json!({"ok": false, "error": "Не указан файл"}));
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
        return respond_json(
            stream,
            404,
            json!({"ok": false, "error": "Файл уже скачан или не найден"}),
        );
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
            return respond_json(
                stream,
                404,
                json!({"ok": false, "error": format!("Файл недоступен: {err}")}),
            );
        }
    };
    if let Ok(mut shared) = shared.lock() {
        shared.outbox.retain(|queued| queued.id != item.id);
        shared.push_log(format!("Отправлено на телефон: {}", item.name), false);
        shared.persist_outbox();
    }
    respond_file(stream, file, &item.name)
}

fn status_reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "Error",
    }
}

fn respond_json<S: Write>(stream: &mut S, status: u16, value: Value) -> io::Result<()> {
    let body = value.to_string();
    let head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        status_reason(status),
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

fn respond_file<S: Write>(stream: &mut S, mut file: File, name: &str) -> io::Result<()> {
    let size = file.metadata().map(|meta| meta.len()).unwrap_or(0);
    let disposition = content_disposition(name);
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {size}\r\nContent-Disposition: {disposition}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(head.as_bytes())?;
    io::copy(&mut file, stream)?;
    stream.flush()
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

    fn auth_headers(login: &str, password: &str, phone_login: &str, phone_password: &str) -> String {
        let basic = base64::engine::general_purpose::STANDARD.encode(format!("{login}:{password}"));
        format!(
            "Authorization: Basic {basic}\r\nX-Phone-Login: {phone_login}\r\nX-Phone-Password: {phone_password}\r\n"
        )
    }

    fn tls_request(port: u16, raw: &[u8]) -> String {
        let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let connector = native_tls::TlsConnector::builder()
            .danger_accept_invalid_certs(true)
            .danger_accept_invalid_hostnames(true)
            .build()
            .unwrap();
        let mut tls = connector.connect("localhost", stream).unwrap();
        tls.write_all(raw).unwrap();
        tls.flush().unwrap();
        let mut response = Vec::new();
        let _ = tls.read_to_end(&mut response);
        String::from_utf8_lossy(&response).into_owned()
    }

    fn tls_get(port: u16, path: &str, headers: &str) -> (u16, String) {
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: localhost\r\n{headers}Connection: close\r\n\r\n"
        );
        let response = tls_request(port, request.as_bytes());
        let status = response
            .split_whitespace()
            .nth(1)
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        (status, response)
    }

    fn port_of(url: &str) -> u16 {
        let rest = url;
        let authority = rest
            .split_once("://")
            .map(|(_, tail)| tail)
            .unwrap_or(rest)
            .split('/')
            .next()
            .unwrap_or(rest);
        authority
            .rsplit(':')
            .next()
            .and_then(|value| value.parse().ok())
            .unwrap()
    }

    #[test]
    fn secure_link_auth_and_offline_queue() {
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
        assert!(state.error.is_none(), "error: {:?}", state.error);
        assert!(state.local_url.starts_with("https://"));
        assert!(!state.fingerprint.is_empty());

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
        let login = state.login.clone();
        let password = state.password.clone();
        let link = state.link_url();
        assert!(link.contains("login="));
        assert!(link.contains("fp="));
        let port = port_of(&state.local_url);
        drop(state);

        let state = PhoneState::start(receive_dir.clone(), &ctx);
        assert_eq!(state.login, login);
        assert_eq!(state.password, password);
        assert_eq!(
            std::fs::read_to_string(&pc_id_file).unwrap().trim(),
            pc_id_first
        );
        let port = port_of(&state.local_url);
        let headers = auth_headers(&login, &password, "phone-test", "phone-secret");

        let (status, hello_body) =
            tls_get(port, "/api/hello?id=dev-1&name=Phone", &headers);
        assert_eq!(status, 200, "hello body: {hello_body}");
        assert!(
            hello_body.contains(&format!("\"pc_id\":\"{pc_id_first}\"")),
            "hello body: {hello_body}"
        );

        let (status, body) = tls_get(port, "/api/inbox?device=dev-1", &headers);
        assert_eq!(status, 200);
        assert!(body.contains("отчёт.txt"), "inbox body: {body}");
        let id = state.snapshot().queued[0].id;

        let (status, body) = tls_get(
            port,
            &format!("/api/outbox/file?id={id}&device=dev-1"),
            &headers,
        );
        assert_eq!(status, 200);
        assert!(body.contains("hello offline"));
        assert_eq!(state.snapshot().pending, 0);

        let bad_headers = auth_headers(&login, "wrong", "phone-test", "phone-secret");
        let (status, _) = tls_get(port, "/api/hello?id=dev-1&name=Phone", &bad_headers);
        assert_eq!(status, 401);
        let bad_phone = auth_headers(&login, &password, "phone-test", "wrong");
        let (status, _) = tls_get(port, "/api/hello?id=dev-1&name=Phone", &bad_phone);
        assert_eq!(status, 401);

        let upload_path = "/api/upload?name=from-phone.txt";
        let payload = b"uploaded";
        let upload = format!(
            "PUT {upload_path} HTTP/1.1\r\nHost: localhost\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
            payload.len()
        );
        let mut raw = upload.into_bytes();
        raw.extend_from_slice(payload);
        let response = tls_request(port, &raw);
        assert!(response.starts_with("HTTP/1.1 200"), "upload response: {response}");
        assert!(receive_dir.join("from-phone.txt").is_file());

        match previous_appdata {
            Some(value) => std::env::set_var("APPDATA", value),
            None => std::env::remove_var("APPDATA"),
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
