//! Automatic design sync with Google Drive via OAuth 2.0 (PKCE + loopback redirect).

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use eframe::egui::Context;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const DRIVE_FILES_URL: &str = "https://www.googleapis.com/drive/v3/files";
const DRIVE_UPLOAD_URL: &str = "https://www.googleapis.com/upload/drive/v3/files";
const DRIVE_ABOUT_URL: &str =
    "https://www.googleapis.com/drive/v3/about?fields=user(emailAddress,displayName)";
const CLOUD_CONSOLE_URL: &str = "https://console.cloud.google.com/apis/credentials";
/// Only files created or opened by DraftNook.
const DRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive.file";
const DEFAULT_FOLDER: &str = "Draftnook";
const OAUTH_TIMEOUT: Duration = Duration::from_secs(300);
const REFRESH_MARGIN_SECS: u64 = 60;
const MAX_OAUTH_JSON_BYTES: u64 = 1024 * 1024;
const MAX_SUFFIX_ATTEMPTS: usize = 1_000;

const BUILTIN_CLIENT_ID: Option<&str> = option_env!("DRAFTNOOK_GDRIVE_CLIENT_ID");
const BUILTIN_CLIENT_SECRET: Option<&str> = option_env!("DRAFTNOOK_GDRIVE_CLIENT_SECRET");

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DriveConfig {
    pub client_id: String,
    pub client_secret: String,
    pub auto_sync: bool,
    pub folder_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<StoredAccount>,
    /// Maps local file paths to their Google Drive file IDs.
    pub synced_files: BTreeMap<String, String>,
}

impl Default for DriveConfig {
    fn default() -> Self {
        Self {
            client_id: env_or_builtin("DRAFTNOOK_GDRIVE_CLIENT_ID", BUILTIN_CLIENT_ID),
            client_secret: env_or_builtin("DRAFTNOOK_GDRIVE_CLIENT_SECRET", BUILTIN_CLIENT_SECRET),
            auto_sync: true,
            folder_name: DEFAULT_FOLDER.to_owned(),
            account: None,
            synced_files: BTreeMap::new(),
        }
    }
}

fn env_or_builtin(name: &str, builtin: Option<&str>) -> String {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            builtin
                .filter(|value| !value.trim().is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredAccount {
    pub email: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<String>,
}

impl DriveConfig {
    pub fn load(path: &Path) -> Result<Self, String> {
        let mut config = match fs::read(path) {
            Ok(bytes) => serde_json::from_slice::<Self>(&bytes)
                .map_err(|error| format!("Google Drive config is unreadable: {error}"))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(error) => return Err(format!("Google Drive config could not be read: {error}")),
        };
        if config.client_id.trim().is_empty() {
            config.client_id = env_or_builtin("DRAFTNOOK_GDRIVE_CLIENT_ID", BUILTIN_CLIENT_ID);
        }
        if config.client_secret.trim().is_empty() {
            config.client_secret =
                env_or_builtin("DRAFTNOOK_GDRIVE_CLIENT_SECRET", BUILTIN_CLIENT_SECRET);
        }
        if config.folder_name.trim().is_empty()
            || (config
                .account
                .as_ref()
                .is_none_or(|account| account.folder_id.is_none())
                && config.folder_name == "DraftNook")
        {
            config.folder_name = DEFAULT_FOLDER.to_owned();
        }
        Ok(config)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("Could not create folder: {error}"))?;
        }
        let json = serde_json::to_vec_pretty(self)
            .map_err(|error| format!("Could not serialize Google Drive config: {error}"))?;
        let temp = path.with_extension("json.tmp");
        write_private(&temp, &json)?;
        fs::rename(&temp, path)
            .map_err(|error| format!("Could not save Google Drive config: {error}"))
    }

    pub fn has_oauth_app(&self) -> bool {
        !self.client_id.trim().is_empty()
    }

    /// Reads a Google Cloud Console OAuth Desktop app JSON (`client_secret_*.json`).
    pub fn import_oauth_json(&mut self, path: &Path) -> Result<(), String> {
        let file = fs::File::open(path)
            .map_err(|error| format!("Could not open {}: {error}", path.display()))?;
        let mut bytes = Vec::new();
        file.take(MAX_OAUTH_JSON_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
        if bytes.len() as u64 > MAX_OAUTH_JSON_BYTES {
            return Err("OAuth credentials JSON file is too large.".to_owned());
        }
        let (client_id, client_secret) = parse_oauth_json(&bytes)?;
        self.client_id = client_id;
        self.client_secret = client_secret;
        Ok(())
    }
}

pub fn parse_oauth_json(bytes: &[u8]) -> Result<(String, String), String> {
    let root: Value = serde_json::from_slice(bytes)
        .map_err(|error| format!("Invalid Google OAuth JSON file: {error}"))?;
    let section = root
        .get("installed")
        .or_else(|| root.get("web"))
        .unwrap_or(&root);
    let client_id = section
        .get("client_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            "That JSON file does not contain a Google OAuth Desktop app client_id.".to_owned()
        })?
        .to_owned();
    let client_secret = section
        .get("client_secret")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default()
        .to_owned();
    Ok((client_id, client_secret))
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::os::unix::fs::OpenOptionsExt;

    let mut file = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(|error| format!("Could not write Google Drive config: {error}"))?;
    file.write_all(bytes)
        .map_err(|error| format!("Could not write Google Drive config: {error}"))
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(path, bytes).map_err(|error| format!("Could not write Google Drive config: {error}"))
}

#[derive(Debug, Clone, PartialEq)]
pub enum SyncStatus {
    Disconnected,
    Connecting,
    Idle,
    Syncing(String),
    Synced { file: String, at: SystemTime },
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveFile {
    pub id: String,
    pub name: String,
    pub modified: Option<SystemTime>,
    pub size: u64,
}

impl DriveFile {
    /// Display name without the `.dnk` extension.
    pub fn stem(&self) -> &str {
        match self.name.rsplit_once('.') {
            Some((stem, ext)) if ext.eq_ignore_ascii_case("dnk") && !stem.is_empty() => stem,
            _ => &self.name,
        }
    }
}

#[derive(Debug, Default)]
pub struct PollResult {
    pub just_connected: bool,
    pub synced: bool,
    pub downloaded: Option<PathBuf>,
    pub error: Option<String>,
}

enum Event {
    AuthFinished(Result<StoredAccount, String>),
    FolderPrepared(Result<FolderUpdate, String>),
    FilesListed(Result<FilesUpdate, String>),
    DownloadFinished {
        file_id: String,
        result: Result<DownloadUpdate, String>,
    },
    SyncFinished {
        file: String,
        result: Result<SyncUpdate, String>,
    },
}

struct FolderUpdate {
    folder_id: String,
    folder_name: String,
    account: StoredAccount,
}

struct FilesUpdate {
    files: Vec<DriveFile>,
    folder_id: String,
    folder_name: String,
    account: StoredAccount,
}

struct DownloadUpdate {
    local_path: PathBuf,
    local_key: String,
    drive_file_id: String,
    folder_id: String,
    folder_name: String,
    account: StoredAccount,
}

struct SyncUpdate {
    local_key: String,
    drive_file_id: String,
    folder_id: String,
    folder_name: String,
    account: StoredAccount,
}

enum SyncJob {
    EnsureFolder {
        config: DriveConfig,
    },
    ListFiles {
        config: DriveConfig,
    },
    Download {
        file: DriveFile,
        dest_dir: PathBuf,
        config: DriveConfig,
    },
    Upload {
        path: PathBuf,
        config: DriveConfig,
    },
}

/// Manages Google Drive OAuth sign-in and background file uploads without blocking the UI.
pub struct GoogleDrive {
    config_path: Option<PathBuf>,
    pub config: DriveConfig,
    status: SyncStatus,
    auth_cancel: Option<Arc<AtomicBool>>,
    sync_tx: Sender<SyncJob>,
    events_rx: Receiver<Event>,
    events_tx: Sender<Event>,
    pending_syncs: usize,
    files: Vec<DriveFile>,
    is_listing: bool,
    downloading_id: Option<String>,
}

impl GoogleDrive {
    pub fn new(ctx: &Context, config_path: Option<PathBuf>) -> Self {
        let config = config_path
            .as_deref()
            .and_then(|path| DriveConfig::load(path).ok())
            .unwrap_or_default();
        let status = if config.account.is_some() {
            SyncStatus::Idle
        } else {
            SyncStatus::Disconnected
        };
        let (events_tx, events_rx) = channel();
        let (sync_tx, sync_rx) = channel::<SyncJob>();
        spawn_sync_worker(ctx.clone(), sync_rx, events_tx.clone());
        let mut drive = Self {
            config_path,
            config,
            status,
            auth_cancel: None,
            sync_tx,
            events_rx,
            events_tx,
            pending_syncs: 0,
            files: vec![],
            is_listing: false,
            downloading_id: None,
        };
        if drive.is_connected() {
            drive.refresh_files();
        }
        drive
    }

    pub fn is_connected(&self) -> bool {
        self.config.account.is_some()
    }

    pub fn is_connecting(&self) -> bool {
        matches!(self.status, SyncStatus::Connecting)
    }

    pub fn has_oauth_app(&self) -> bool {
        self.config.has_oauth_app()
    }

    pub fn account_email(&self) -> Option<&str> {
        self.config.account.as_ref().map(|a| a.email.as_str())
    }

    pub fn status(&self) -> &SyncStatus {
        &self.status
    }

    /// `.dnk` files found inside the scoped `Draftnook` folder in Google Drive.
    pub fn files(&self) -> &[DriveFile] {
        &self.files
    }

    pub fn is_listing(&self) -> bool {
        self.is_listing
    }

    pub fn downloading_id(&self) -> Option<&str> {
        self.downloading_id.as_deref()
    }

    pub fn save_config(&mut self) {
        if let Some(path) = &self.config_path
            && let Err(error) = self.config.save(path)
        {
            self.status = SyncStatus::Error(error);
        }
    }

    pub fn open_cloud_console(&mut self) {
        if let Err(error) = open_browser(CLOUD_CONSOLE_URL) {
            self.status = SyncStatus::Error(error);
        }
    }

    /// Imports a Google Cloud Desktop OAuth JSON file and immediately starts browser sign-in.
    pub fn import_oauth_json_and_connect(&mut self, ctx: &Context, path: &Path) {
        match self.config.import_oauth_json(path) {
            Ok(()) => {
                self.save_config();
                self.connect(ctx);
            }
            Err(error) => {
                self.status = SyncStatus::Error(error);
            }
        }
    }

    /// Starts the browser OAuth 2.0 PKCE flow on a background thread.
    pub fn connect(&mut self, ctx: &Context) {
        let client_id = self.config.client_id.trim().to_owned();
        if client_id.is_empty() {
            self.status = SyncStatus::Error(
                "Import your Google Cloud Desktop OAuth credentials JSON file first.".to_owned(),
            );
            return;
        }
        let client_secret = self.config.client_secret.trim().to_owned();
        self.save_config();
        self.cancel_connect();
        let cancel = Arc::new(AtomicBool::new(false));
        self.auth_cancel = Some(Arc::clone(&cancel));
        self.status = SyncStatus::Connecting;
        let tx = self.events_tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = run_oauth_flow(&client_id, &client_secret, &cancel);
            let _ = tx.send(Event::AuthFinished(result));
            ctx.request_repaint();
        });
    }

    pub fn cancel_connect(&mut self) {
        if let Some(cancel) = self.auth_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
            if matches!(self.status, SyncStatus::Connecting) {
                self.status = if self.is_connected() {
                    SyncStatus::Idle
                } else {
                    SyncStatus::Disconnected
                };
            }
        }
    }

    pub fn disconnect(&mut self) {
        self.cancel_connect();
        self.config.account = None;
        self.config.folder_name = DEFAULT_FOLDER.to_owned();
        self.files.clear();
        self.is_listing = false;
        self.downloading_id = None;
        self.status = SyncStatus::Disconnected;
        self.save_config();
    }

    /// Finds or creates the scoped `"Draftnook"` folder in Google Drive in the background.
    pub fn ensure_folder_now(&mut self) {
        if !self.is_connected() {
            return;
        }
        let job = SyncJob::EnsureFolder {
            config: self.config.clone(),
        };
        if self.sync_tx.send(job).is_ok() {
            self.pending_syncs += 1;
            self.status = SyncStatus::Syncing(self.config.folder_name.clone());
        }
    }

    /// Refreshes the list of `.dnk` files inside the scoped `"Draftnook"` Drive folder.
    pub fn refresh_files(&mut self) {
        if !self.is_connected() {
            return;
        }
        let job = SyncJob::ListFiles {
            config: self.config.clone(),
        };
        if self.sync_tx.send(job).is_ok() {
            self.is_listing = true;
        }
    }

    /// Downloads a `.dnk` file from the scoped `"Draftnook"` Drive folder into `dest_dir`
    /// so it can be opened in DraftNook and synced back on save.
    pub fn open_file(&mut self, file: DriveFile, dest_dir: PathBuf) {
        if !self.is_connected() {
            self.status = SyncStatus::Error("Connect Google Drive first.".to_owned());
            return;
        }
        let file_id = file.id.clone();
        let display_name = file.name.clone();
        let job = SyncJob::Download {
            file,
            dest_dir,
            config: self.config.clone(),
        };
        if self.sync_tx.send(job).is_ok() {
            self.downloading_id = Some(file_id);
            self.status = SyncStatus::Syncing(display_name);
        }
    }

    /// Enqueues an upload if connected and auto-sync is enabled.
    pub fn sync_if_enabled(&mut self, path: PathBuf) {
        if self.is_connected() && self.config.auto_sync {
            self.sync_now(path);
        }
    }

    /// Uploads the saved `.dnk` file to Google Drive in the background.
    pub fn sync_now(&mut self, path: PathBuf) {
        if !self.is_connected() {
            self.status = SyncStatus::Error("Connect Google Drive first.".to_owned());
            return;
        }
        let name = file_name(&path);
        let job = SyncJob::Upload {
            path,
            config: self.config.clone(),
        };
        if self.sync_tx.send(job).is_ok() {
            self.pending_syncs += 1;
            self.status = SyncStatus::Syncing(name);
        }
    }

    /// Processes finished OAuth and sync events.
    pub fn poll(&mut self) -> PollResult {
        let mut out = PollResult::default();
        while let Ok(event) = self.events_rx.try_recv() {
            match event {
                Event::AuthFinished(Ok(account)) => {
                    self.auth_cancel = None;
                    self.config.account = Some(account);
                    self.config.folder_name = DEFAULT_FOLDER.to_owned();
                    self.files.clear();
                    self.status = SyncStatus::Idle;
                    self.save_config();
                    self.refresh_files();
                    out.just_connected = true;
                }
                Event::AuthFinished(Err(error)) => {
                    self.auth_cancel = None;
                    if !error.is_empty() {
                        self.status = SyncStatus::Error(error.clone());
                        out.error = Some(error);
                    }
                }
                Event::FolderPrepared(result) => {
                    self.pending_syncs = self.pending_syncs.saturating_sub(1);
                    match result {
                        Ok(update) => {
                            let mut account = update.account;
                            account.folder_id = Some(update.folder_id);
                            self.config.account = Some(account);
                            self.config.folder_name = update.folder_name;
                            self.save_config();
                            if self.pending_syncs == 0 {
                                self.status = SyncStatus::Idle;
                            }
                            if self.files.is_empty() && !self.is_listing {
                                self.refresh_files();
                            }
                            out.synced = true;
                        }
                        Err(error) => {
                            self.status = SyncStatus::Error(error.clone());
                            out.error = Some(error);
                        }
                    }
                }
                Event::FilesListed(result) => {
                    self.is_listing = false;
                    match result {
                        Ok(update) => {
                            let mut account = update.account;
                            account.folder_id = Some(update.folder_id);
                            self.config.account = Some(account);
                            self.config.folder_name = update.folder_name;
                            self.files = update.files;
                            self.save_config();
                            if matches!(self.status, SyncStatus::Error(_)) {
                                self.status = SyncStatus::Idle;
                            }
                        }
                        Err(error) => {
                            self.status = SyncStatus::Error(error.clone());
                            out.error = Some(error);
                        }
                    }
                }
                Event::DownloadFinished { file_id, result } => {
                    if self.downloading_id.as_deref() == Some(file_id.as_str()) {
                        self.downloading_id = None;
                    }
                    match result {
                        Ok(update) => {
                            let mut account = update.account;
                            account.folder_id = Some(update.folder_id);
                            self.config.account = Some(account);
                            self.config.folder_name = update.folder_name;
                            self.config
                                .synced_files
                                .insert(update.local_key, update.drive_file_id);
                            self.save_config();
                            if self.pending_syncs == 0 {
                                self.status = SyncStatus::Idle;
                            }
                            out.downloaded = Some(update.local_path);
                        }
                        Err(error) => {
                            self.status = SyncStatus::Error(error.clone());
                            out.error = Some(error);
                        }
                    }
                }
                Event::SyncFinished { file, result } => {
                    self.pending_syncs = self.pending_syncs.saturating_sub(1);
                    match result {
                        Ok(update) => {
                            let mut account = update.account;
                            account.folder_id = Some(update.folder_id);
                            self.config.account = Some(account);
                            self.config.folder_name = update.folder_name;
                            self.config
                                .synced_files
                                .insert(update.local_key, update.drive_file_id);
                            self.save_config();
                            if self.pending_syncs == 0 {
                                self.status = SyncStatus::Synced {
                                    file,
                                    at: SystemTime::now(),
                                };
                            }
                            self.refresh_files();
                            out.synced = true;
                        }
                        Err(error) => {
                            self.status = SyncStatus::Error(error.clone());
                            out.error = Some(error);
                        }
                    }
                }
            }
        }
        out
    }
}

fn spawn_sync_worker(ctx: Context, rx: Receiver<SyncJob>, tx: Sender<Event>) {
    thread::spawn(move || {
        while let Ok(mut job) = rx.recv() {
            // Coalesce queued saves for the same file or duplicate list refreshes.
            while let Ok(newer) = rx.try_recv() {
                match (&job, &newer) {
                    (SyncJob::Upload { path: a, .. }, SyncJob::Upload { path: b, .. })
                        if a == b =>
                    {
                        job = newer;
                    }
                    (SyncJob::ListFiles { .. }, SyncJob::ListFiles { .. }) => {
                        job = newer;
                    }
                    _ => {
                        if !run_sync_job(job, &tx, &ctx) {
                            return;
                        }
                        job = newer;
                    }
                }
            }
            if !run_sync_job(job, &tx, &ctx) {
                return;
            }
        }
    });
}

fn run_sync_job(job: SyncJob, tx: &Sender<Event>, ctx: &Context) -> bool {
    let event = match job {
        SyncJob::EnsureFolder { config } => Event::FolderPrepared(prepare_folder(&config)),
        SyncJob::ListFiles { config } => Event::FilesListed(list_dnk_files(&config)),
        SyncJob::Download {
            file,
            dest_dir,
            config,
        } => {
            let file_id = file.id.clone();
            let result = download_design(&file, &dest_dir, &config);
            Event::DownloadFinished { file_id, result }
        }
        SyncJob::Upload { path, config } => {
            let file = file_name(&path);
            let result = upload_design(&path, &config);
            Event::SyncFinished { file, result }
        }
    };
    if tx.send(event).is_err() {
        return false;
    }
    ctx.request_repaint();
    true
}

fn run_oauth_flow(
    client_id: &str,
    client_secret: &str,
    cancel: &AtomicBool,
) -> Result<StoredAccount, String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .map_err(|error| format!("Could not start local OAuth callback listener: {error}"))?;
    let port = listener
        .local_addr()
        .map_err(|error| format!("Could not read local callback port: {error}"))?
        .port();
    listener
        .set_nonblocking(true)
        .map_err(|error| format!("Could not configure OAuth listener: {error}"))?;

    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let state = random_urlsafe(32)?;
    let verifier = random_urlsafe(32)?;
    let challenge = pkce_challenge(&verifier);
    let url = authorize_url(client_id, &redirect_uri, &challenge, &state);
    open_browser(&url)?;

    let code = wait_for_callback(&listener, &state, cancel)?;
    let tokens = exchange_code_at(
        TOKEN_URL,
        client_id,
        client_secret,
        &code,
        &redirect_uri,
        &verifier,
    )?;
    let email =
        fetch_user_email(&tokens.access_token).unwrap_or_else(|_| "Google Drive".to_owned());
    Ok(StoredAccount {
        email,
        access_token: tokens.access_token,
        refresh_token: tokens.refresh_token,
        expires_at: tokens.expires_at,
        folder_id: None,
    })
}

fn wait_for_callback(
    listener: &TcpListener,
    expected_state: &str,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let deadline = SystemTime::now() + OAUTH_TIMEOUT;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        if SystemTime::now() >= deadline {
            return Err("Google sign-in timed out. Try connecting again.".to_owned());
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                // On macOS, a stream accepted from a non-blocking listener is non-blocking
                // too. Then the read below fails before the browser has sent its request, and
                // the request is mistaken for a preconnect and dropped.
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut buffer = [0u8; 8192];
                let read = stream.read(&mut buffer).unwrap_or(0);
                if read == 0 {
                    // Ignore speculative browser preconnects with no HTTP request.
                    continue;
                }
                let request = String::from_utf8_lossy(&buffer[..read]);
                if !is_callback_path(&request) {
                    let _ = write_http_response(&mut stream, "404 Not Found", "Not found");
                    continue;
                }
                match parse_callback(&request, expected_state) {
                    Ok(code) => {
                        let html = "<!doctype html><html><body style=\"font-family:system-ui;background:#111;color:#eee;display:grid;place-items:center;height:100vh;margin:0\"><div><h2>Connected to Google Drive</h2><p>You can close this tab and return to DraftNook.</p></div></body></html>";
                        let _ = write_http_response(&mut stream, "200 OK", html);
                        return Ok(code);
                    }
                    Err(reason) => {
                        let html = format!(
                            "<!doctype html><html><body style=\"font-family:system-ui;background:#111;color:#eee;display:grid;place-items:center;height:100vh;margin:0\"><div><h2>Google Drive sign-in failed</h2><p>{reason}</p></div></body></html>"
                        );
                        let _ = write_http_response(&mut stream, "400 Bad Request", &html);
                        return Err(reason);
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(100));
            }
            Err(error) => {
                return Err(format!("OAuth callback listener failed: {error}"));
            }
        }
    }
}

fn is_callback_path(request: &str) -> bool {
    let target = request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or_default();
    let path = target.split_once('?').map_or(target, |(path, _)| path);
    path == "/callback"
}

fn write_http_response(stream: &mut impl Write, status: &str, body: &str) -> std::io::Result<()> {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes())?;
    stream.flush()
}

struct TokenPair {
    access_token: String,
    refresh_token: String,
    expires_at: u64,
}

fn http_agent() -> ureq::Agent {
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build(),
    )
}

fn read_json_or_error(
    mut response: ureq::http::Response<ureq::Body>,
    context: &str,
) -> Result<Value, String> {
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|error| format!("{context}: could not read response ({error})"))?;
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        let detail = body["error"]["message"]
            .as_str()
            .or_else(|| body["error_description"].as_str())
            .or_else(|| body["error"].as_str())
            .filter(|value| !value.is_empty());
        return Err(match detail {
            Some(detail) => format!("{context}: {detail}"),
            None => format!("{context}: HTTP {status}"),
        });
    }
    Ok(body)
}

fn post_token_form(url: &str, form: Vec<(&str, &str)>, context: &str) -> Result<Value, String> {
    let response = http_agent()
        .post(url)
        .send_form(form)
        .map_err(|error| format!("{context}: {error}"))?;
    read_json_or_error(response, context)
}

fn exchange_code_at(
    token_url: &str,
    client_id: &str,
    client_secret: &str,
    code: &str,
    redirect_uri: &str,
    verifier: &str,
) -> Result<TokenPair, String> {
    let mut form = vec![
        ("grant_type", "authorization_code"),
        ("code", code),
        ("client_id", client_id),
        ("redirect_uri", redirect_uri),
        ("code_verifier", verifier),
    ];
    if !client_secret.is_empty() {
        form.push(("client_secret", client_secret));
    }
    let body = post_token_form(token_url, form, "Google token exchange failed")?;
    let access_token = body["access_token"]
        .as_str()
        .ok_or("Google did not return an access token.")?
        .to_owned();
    let refresh_token = body["refresh_token"]
        .as_str()
        .ok_or("Google did not return a refresh token. Disconnect and reconnect to grant offline access.")?
        .to_owned();
    let expires_in = body["expires_in"].as_u64().unwrap_or(3600);
    Ok(TokenPair {
        access_token,
        refresh_token,
        expires_at: now_secs().saturating_add(expires_in),
    })
}

fn refresh_access_token_at(
    token_url: &str,
    client_id: &str,
    client_secret: &str,
    account: &mut StoredAccount,
) -> Result<(), String> {
    let mut form = vec![
        ("grant_type", "refresh_token"),
        ("client_id", client_id),
        ("refresh_token", account.refresh_token.as_str()),
    ];
    if !client_secret.is_empty() {
        form.push(("client_secret", client_secret));
    }
    let body = post_token_form(token_url, form, "Google token refresh failed")?;
    account.access_token = body["access_token"]
        .as_str()
        .ok_or("Google refresh response did not contain an access token.")?
        .to_owned();
    if let Some(refresh) = body["refresh_token"].as_str() {
        account.refresh_token = refresh.to_owned();
    }
    let expires_in = body["expires_in"].as_u64().unwrap_or(3600);
    account.expires_at = now_secs().saturating_add(expires_in);
    Ok(())
}

fn fetch_user_email(access_token: &str) -> Result<String, String> {
    let body: Value = ureq::get(DRIVE_ABOUT_URL)
        .header("Authorization", &format!("Bearer {access_token}"))
        .call()
        .map_err(|error| format!("Could not read Google account info: {error}"))?
        .body_mut()
        .read_json()
        .map_err(|error| format!("Invalid Google account response: {error}"))?;
    body["user"]["emailAddress"]
        .as_str()
        .or_else(|| body["user"]["displayName"].as_str())
        .map(str::to_owned)
        .ok_or_else(|| "Google account email missing.".to_owned())
}

fn active_account(config: &DriveConfig) -> Result<StoredAccount, String> {
    let mut account = config
        .account
        .clone()
        .ok_or("Google Drive is not connected.")?;
    if now_secs().saturating_add(REFRESH_MARGIN_SECS) >= account.expires_at {
        refresh_access_token_at(
            TOKEN_URL,
            config.client_id.trim(),
            config.client_secret.trim(),
            &mut account,
        )?;
    }
    Ok(account)
}

fn prepare_folder(config: &DriveConfig) -> Result<FolderUpdate, String> {
    let account = active_account(config)?;
    let (folder_id, folder_name) = resolve_scoped_folder_at(
        DRIVE_FILES_URL,
        &account.access_token,
        account.folder_id.as_deref(),
        &config.folder_name,
    )?;
    Ok(FolderUpdate {
        folder_id,
        folder_name,
        account,
    })
}

fn list_dnk_files(config: &DriveConfig) -> Result<FilesUpdate, String> {
    let account = active_account(config)?;
    let (folder_id, folder_name) = resolve_scoped_folder_at(
        DRIVE_FILES_URL,
        &account.access_token,
        account.folder_id.as_deref(),
        &config.folder_name,
    )?;
    let files = list_dnk_files_at(DRIVE_FILES_URL, &account.access_token, &folder_id)?;
    Ok(FilesUpdate {
        files,
        folder_id,
        folder_name,
        account,
    })
}

fn download_design(
    file: &DriveFile,
    dest_dir: &Path,
    config: &DriveConfig,
) -> Result<DownloadUpdate, String> {
    let account = active_account(config)?;
    let (folder_id, folder_name) = resolve_scoped_folder_at(
        DRIVE_FILES_URL,
        &account.access_token,
        account.folder_id.as_deref(),
        &config.folder_name,
    )?;
    let local_path = download_design_at(
        DRIVE_FILES_URL,
        &account.access_token,
        &folder_id,
        file,
        dest_dir,
        &config.synced_files,
    )?;
    let local_key = local_path.to_string_lossy().into_owned();
    Ok(DownloadUpdate {
        local_path,
        local_key,
        drive_file_id: file.id.clone(),
        folder_id,
        folder_name,
        account,
    })
}

fn upload_design(path: &Path, config: &DriveConfig) -> Result<SyncUpdate, String> {
    let account = active_account(config)?;
    let bytes =
        fs::read(path).map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    let (folder_id, folder_name) = resolve_scoped_folder_at(
        DRIVE_FILES_URL,
        &account.access_token,
        account.folder_id.as_deref(),
        &config.folder_name,
    )?;
    let name = file_name(path);
    let local_key = path.to_string_lossy().into_owned();
    let existing = config.synced_files.get(&local_key).cloned();

    let drive_file_id = match existing {
        Some(id) => match update_drive_file(&account.access_token, &id, &bytes) {
            Ok(()) => id,
            Err(UpdateError::NotFound) => {
                let unique = unique_file_name_in_folder(&account.access_token, &folder_id, &name)?;
                create_drive_file(&account.access_token, &folder_id, &unique, &bytes)?
            }
            Err(UpdateError::Other(error)) => return Err(error),
        },
        None => {
            let unique = unique_file_name_in_folder(&account.access_token, &folder_id, &name)?;
            create_drive_file(&account.access_token, &folder_id, &unique, &bytes)?
        }
    };
    Ok(SyncUpdate {
        local_key,
        drive_file_id,
        folder_id,
        folder_name,
        account,
    })
}

/// Resolves the single scoped `Draftnook` folder in Google Drive root:
/// 1. Reuses the cached `folder_id` if it still exists and is not trashed.
/// 2. Otherwise searches Google Drive root for an existing `Draftnook` folder to reuse.
/// 3. Otherwise creates the `Draftnook` folder in root.
fn resolve_scoped_folder_at(
    files_url: &str,
    token: &str,
    cached_id: Option<&str>,
    folder_name: &str,
) -> Result<(String, String), String> {
    let target = if folder_name.trim().is_empty() {
        DEFAULT_FOLDER
    } else {
        folder_name.trim()
    };
    if let Some(id) = cached_id
        && drive_file_exists_at(files_url, token, id)
    {
        return Ok((id.to_owned(), target.to_owned()));
    }
    if let Some(found) = find_scoped_folder_at(files_url, token, target)? {
        return Ok(found);
    }
    create_unique_folder_at(files_url, token, target)
}

fn find_scoped_folder_at(
    files_url: &str,
    token: &str,
    folder_name: &str,
) -> Result<Option<(String, String)>, String> {
    let escaped = folder_name.replace('\\', "\\\\").replace('\'', "\\'");
    let query = format!(
        "'root' in parents and name = '{escaped}' and mimeType = 'application/vnd.google-apps.folder' and trashed = false"
    );
    let url = format!(
        "{files_url}?q={}&fields=files(id,name)&orderBy=createdTime%20asc&pageSize=1",
        url_encode(&query)
    );
    let response = http_agent()
        .get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|error| format!("Could not search Google Drive folders: {error}"))?;
    let body = read_json_or_error(response, "Could not search Google Drive folders")?;
    let found = body["files"]
        .as_array()
        .and_then(|files| files.first())
        .and_then(|item| {
            let id = item["id"].as_str()?.to_owned();
            let name = item["name"].as_str().unwrap_or(folder_name).to_owned();
            Some((id, name))
        });
    Ok(found)
}

fn is_scoped_dnk_name(name: &str) -> bool {
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return false;
    }
    matches!(
        name.rsplit_once('.'),
        Some((stem, ext)) if !stem.trim().is_empty() && ext.eq_ignore_ascii_case("dnk")
    )
}

/// Lists only `.dnk` design files directly inside the scoped `folder_id` in Google Drive.
fn list_dnk_files_at(
    files_url: &str,
    token: &str,
    folder_id: &str,
) -> Result<Vec<DriveFile>, String> {
    let escaped_parent = folder_id.replace('\\', "\\\\").replace('\'', "\\'");
    let query = format!(
        "'{escaped_parent}' in parents and trashed = false and mimeType != 'application/vnd.google-apps.folder'"
    );
    let mut files = vec![];
    let mut page_token: Option<String> = None;
    for _ in 0..20 {
        let mut url = format!(
            "{files_url}?q={}&fields=nextPageToken,files(id,name,modifiedTime,size)&orderBy=modifiedTime%20desc&pageSize=100",
            url_encode(&query)
        );
        if let Some(token_param) = &page_token {
            url.push_str("&pageToken=");
            url.push_str(&url_encode(token_param));
        }
        let response = http_agent()
            .get(&url)
            .header("Authorization", &format!("Bearer {token}"))
            .call()
            .map_err(|error| format!("Could not list Google Drive designs: {error}"))?;
        let body = read_json_or_error(response, "Could not list Google Drive designs")?;
        if let Some(entries) = body["files"].as_array() {
            for entry in entries {
                let (Some(id), Some(name)) = (entry["id"].as_str(), entry["name"].as_str()) else {
                    continue;
                };
                if !is_scoped_dnk_name(name) {
                    continue;
                }
                let modified = entry["modifiedTime"].as_str().and_then(parse_rfc3339);
                let size = entry["size"]
                    .as_str()
                    .and_then(|s| s.parse::<u64>().ok())
                    .or_else(|| entry["size"].as_u64())
                    .unwrap_or(0);
                files.push(DriveFile {
                    id: id.to_owned(),
                    name: name.to_owned(),
                    modified,
                    size,
                });
            }
        }
        match body["nextPageToken"]
            .as_str()
            .filter(|next| !next.is_empty())
        {
            Some(next) => page_token = Some(next.to_owned()),
            None => break,
        }
    }
    Ok(files)
}

/// Verifies `file` lives inside `folder_id` (and is a `.dnk` file) before downloading it.
fn download_design_at(
    files_url: &str,
    token: &str,
    folder_id: &str,
    file: &DriveFile,
    dest_dir: &Path,
    synced_files: &BTreeMap<String, String>,
) -> Result<PathBuf, String> {
    let meta_url = format!("{files_url}/{}?fields=id,name,parents,trashed", file.id);
    let meta_resp = http_agent()
        .get(&meta_url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|error| format!("Could not verify Google Drive file: {error}"))?;
    let meta = read_json_or_error(meta_resp, "Could not verify Google Drive file")?;
    if meta["trashed"].as_bool() == Some(true) {
        return Err(format!("\"{}\" is in Google Drive trash.", file.name));
    }
    let in_scoped_folder = meta["parents"]
        .as_array()
        .is_some_and(|parents| parents.iter().any(|p| p.as_str() == Some(folder_id)));
    if !in_scoped_folder {
        return Err(format!(
            "Refused to open \"{}\": only .dnk files inside the Draftnook folder can be read.",
            file.name
        ));
    }
    let verified_name = meta["name"].as_str().unwrap_or(&file.name);
    if !is_scoped_dnk_name(verified_name) {
        return Err(format!(
            "Refused to open non-.dnk file \"{verified_name}\"."
        ));
    }

    let media_url = format!("{files_url}/{}?alt=media", file.id);
    let mut media_resp = http_agent()
        .get(&media_url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|error| format!("Could not download \"{verified_name}\": {error}"))?;
    if media_resp.status().as_u16() >= 400 {
        return Err(format!(
            "Could not download \"{verified_name}\" (HTTP {}).",
            media_resp.status().as_u16()
        ));
    }
    let bytes = media_resp
        .body_mut()
        .read_to_vec()
        .map_err(|error| format!("Could not read downloaded \"{verified_name}\": {error}"))?;

    let existing_local = synced_files.iter().find_map(|(path, id)| {
        if id == &file.id {
            let candidate = PathBuf::from(path);
            candidate.parent().is_some().then_some(candidate)
        } else {
            None
        }
    });
    let target = match existing_local {
        Some(path) => {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
            }
            path
        }
        None => {
            fs::create_dir_all(dest_dir)
                .map_err(|error| format!("Could not create {}: {error}", dest_dir.display()))?;
            let direct = dest_dir.join(verified_name);
            let direct_key = direct.to_string_lossy();
            let owned_by_other = synced_files
                .get(direct_key.as_ref())
                .is_some_and(|other_id| other_id != &file.id);
            if owned_by_other {
                draftnook_library::free_path(dest_dir, verified_name)
            } else {
                direct
            }
        }
    };
    let tmp = target.with_extension("dnk.tmp");
    fs::write(&tmp, &bytes)
        .map_err(|error| format!("Could not write {}: {error}", target.display()))?;
    if let Err(error) = fs::rename(&tmp, &target) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Could not save {}: {error}", target.display()));
    }
    Ok(target)
}

/// Parses an RFC 3339 UTC timestamp (`YYYY-MM-DDTHH:MM:SS(.fff)Z`) into `SystemTime`.
fn parse_rfc3339(text: &str) -> Option<SystemTime> {
    let trimmed = text.trim().strip_suffix('Z')?;
    let (date, time) = trimmed.split_once('T')?;
    let mut date_parts = date.split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: i64 = date_parts.next()?.parse().ok()?;
    let day: i64 = date_parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let time_whole = time.split('.').next()?;
    let mut time_parts = time_whole.split(':');
    let hour: i64 = time_parts.next()?.parse().ok()?;
    let minute: i64 = time_parts.next()?.parse().ok()?;
    let second: i64 = time_parts.next()?.parse().ok()?;
    if !(0..=23).contains(&hour) || !(0..=59).contains(&minute) || !(0..=60).contains(&second) {
        return None;
    }
    // Howard Hinnant's civil-from-days inverse (days since 1970-01-01).
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + hour * 3_600 + minute * 60 + second;
    if secs < 0 {
        return None;
    }
    Some(UNIX_EPOCH + Duration::from_secs(secs as u64))
}

fn drive_file_exists_at(files_url: &str, token: &str, id: &str) -> bool {
    let url = format!("{files_url}/{id}?fields=id,trashed");
    let Ok(mut response) = ureq::get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
    else {
        return false;
    };
    let Ok(body) = response.body_mut().read_json::<Value>() else {
        return false;
    };
    body["trashed"].as_bool() != Some(true)
}

/// Picks `base`, or `base 2`, `base 3`, … on collision, keeping `.dnk` at the end.
pub fn free_drive_name<F>(base: &str, mut exists: F) -> Result<String, String>
where
    F: FnMut(&str) -> Result<bool, String>,
{
    let (stem, ending) = match base.rsplit_once('.') {
        Some((stem, ending)) if ending.eq_ignore_ascii_case("dnk") => (stem, ".dnk"),
        _ => (base, ""),
    };
    if !exists(base)? {
        return Ok(base.to_owned());
    }
    for number in 2..=(MAX_SUFFIX_ATTEMPTS + 1) {
        let candidate = format!("{stem} {number}{ending}");
        if !exists(&candidate)? {
            return Ok(candidate);
        }
    }
    Err(format!("Could not find an unused name for \"{base}\"."))
}

/// Creates the default `"Draftnook"` directory in Google Drive root, adding a numeric
/// suffix (`Draftnook 2`, `Draftnook 3`, …) if a directory or item with that name exists.
fn create_unique_folder_at(
    files_url: &str,
    token: &str,
    base_name: &str,
) -> Result<(String, String), String> {
    let base = if base_name.trim().is_empty() {
        DEFAULT_FOLDER
    } else {
        base_name.trim()
    };
    let chosen_name = free_drive_name(base, |candidate| {
        drive_name_exists_in_parent(files_url, token, "root", candidate)
    })?;
    let payload = json!({
        "name": chosen_name,
        "mimeType": "application/vnd.google-apps.folder",
        "parents": ["root"]
    })
    .to_string();
    let response = http_agent()
        .post(&format!("{files_url}?fields=id"))
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json; charset=UTF-8")
        .send(payload.as_bytes())
        .map_err(|error| {
            format!("Could not create \"{chosen_name}\" folder in Google Drive: {error}")
        })?;
    let created = read_json_or_error(
        response,
        &format!("Could not create \"{chosen_name}\" folder in Google Drive"),
    )?;
    let id = created["id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "Google Drive did not return a folder ID.".to_owned())?;
    Ok((id, chosen_name))
}

fn unique_file_name_in_folder(token: &str, folder_id: &str, name: &str) -> Result<String, String> {
    free_drive_name(name, |candidate| {
        drive_name_exists_in_parent(DRIVE_FILES_URL, token, folder_id, candidate)
    })
}

fn drive_name_exists_in_parent(
    files_url: &str,
    token: &str,
    parent_id: &str,
    name: &str,
) -> Result<bool, String> {
    let escaped = name.replace('\\', "\\\\").replace('\'', "\\'");
    let query = format!("'{parent_id}' in parents and name = '{escaped}' and trashed = false");
    let url = format!(
        "{files_url}?q={}&fields=files(id)&pageSize=1",
        url_encode(&query)
    );
    let response = http_agent()
        .get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|error| format!("Could not search Google Drive folders: {error}"))?;
    let body = read_json_or_error(response, "Could not search Google Drive folders")?;
    Ok(body["files"]
        .as_array()
        .is_some_and(|files| !files.is_empty()))
}

enum UpdateError {
    NotFound,
    Other(String),
}

fn update_drive_file(token: &str, file_id: &str, bytes: &[u8]) -> Result<(), UpdateError> {
    let url = format!("{DRIVE_UPLOAD_URL}/{file_id}?uploadType=media");
    let response = http_agent()
        .patch(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/octet-stream")
        .send(bytes)
        .map_err(|error| UpdateError::Other(format!("Google Drive upload failed: {error}")))?;
    if response.status().as_u16() == 404 {
        return Err(UpdateError::NotFound);
    }
    read_json_or_error(response, "Google Drive upload failed")
        .map(|_| ())
        .map_err(UpdateError::Other)
}

fn create_drive_file(
    token: &str,
    folder_id: &str,
    name: &str,
    bytes: &[u8],
) -> Result<String, String> {
    let boundary = format!("draftnook_{}", random_urlsafe(12)?);
    let payload = multipart_related(&boundary, folder_id, name, bytes);
    let url = format!("{DRIVE_UPLOAD_URL}?uploadType=multipart&fields=id");
    let response = http_agent()
        .post(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .header(
            "Content-Type",
            &format!("multipart/related; boundary={boundary}"),
        )
        .send(&payload)
        .map_err(|error| format!("Google Drive upload failed: {error}"))?;
    let body = read_json_or_error(response, "Google Drive upload failed")?;
    body["id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "Google Drive upload did not return a file ID.".to_owned())
}

fn multipart_related(boundary: &str, folder_id: &str, name: &str, bytes: &[u8]) -> Vec<u8> {
    let metadata = json!({
        "name": name,
        "parents": [folder_id]
    })
    .to_string();
    let mut body = Vec::with_capacity(metadata.len() + bytes.len() + 256);
    let header = format!(
        "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{metadata}\r\n\
         --{boundary}\r\nContent-Type: application/octet-stream\r\n\r\n"
    );
    body.extend_from_slice(header.as_bytes());
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

pub fn authorize_url(client_id: &str, redirect_uri: &str, challenge: &str, state: &str) -> String {
    format!(
        "{AUTH_URL}?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={}&code_challenge_method=S256&state={}&access_type=offline&prompt=consent",
        url_encode(client_id),
        url_encode(redirect_uri),
        url_encode(DRIVE_SCOPE),
        url_encode(challenge),
        url_encode(state),
    )
}

pub fn pkce_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

pub fn parse_callback(request: &str, expected_state: &str) -> Result<String, String> {
    let line = request.lines().next().unwrap_or_default();
    let target = line
        .split_whitespace()
        .nth(1)
        .ok_or("Invalid OAuth callback request.")?;
    let query = target
        .split_once('?')
        .map(|(_, query)| query)
        .unwrap_or_default();
    let mut code = None;
    let mut state = None;
    let mut error = None;
    for pair in query.split('&').filter(|part| !part.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let value = url_decode(value);
        match key {
            "code" => code = Some(value),
            "state" => state = Some(value),
            "error" => error = Some(value),
            _ => {}
        }
    }
    if let Some(error) = error {
        return Err(format!("Google sign-in was cancelled or denied ({error})."));
    }
    let state = state.ok_or("OAuth callback was missing the state parameter.")?;
    if !constant_time_eq(state.as_bytes(), expected_state.as_bytes()) {
        return Err("OAuth state mismatch. Please try connecting again.".to_owned());
    }
    code.filter(|code| !code.is_empty())
        .ok_or_else(|| "Google did not return an authorization code.".to_owned())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let diff = a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y));
    a.len() == b.len() && diff == 0
}

fn random_urlsafe(len: usize) -> Result<String, String> {
    let mut bytes = vec![0u8; len];
    getrandom::fill(&mut bytes).map_err(|error| format!("Random generator failed: {error}"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Untitled.dnk".to_owned())
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn url_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = &input[i + 1..i + 3];
                if let Ok(value) = u8::from_str_radix(hex, 16) {
                    out.push(value);
                    i += 3;
                    continue;
                }
                out.push(b'%');
                i += 1;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn open_browser(url: &str) -> Result<(), String> {
    // Pass the whole URL to the browser. Windows cmd treats '&' as a command separator.
    webbrowser::open(url)
        .map_err(|error| format!("Could not open browser for Google sign-in: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;

    #[test]
    fn pkce_s256_matches_rfc_7636_vector() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            pkce_challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn parses_google_cloud_installed_oauth_json() {
        let json = br#"{
            "installed": {
                "client_id": "123456.apps.googleusercontent.com",
                "client_secret": "GOCSPX-secret"
            }
        }"#;
        let (id, secret) = parse_oauth_json(json).unwrap();
        assert_eq!(id, "123456.apps.googleusercontent.com");
        assert_eq!(secret, "GOCSPX-secret");

        assert!(parse_oauth_json(br#"{"installed":{}}"#).is_err());
    }

    /// Reads a whole request, including its body. Answering before the body is read makes
    /// Windows reset the connection, and the client sees a failure instead of the answer.
    fn read_request(stream: &mut TcpStream) -> String {
        let mut raw = Vec::new();
        let mut buf = [0u8; 4096];
        let header_end = loop {
            let n = stream.read(&mut buf).unwrap();
            assert!(n > 0);
            raw.extend_from_slice(&buf[..n]);
            if let Some(pos) = raw.windows(4).position(|window| window == b"\r\n\r\n") {
                break pos + 4;
            }
        };
        let headers = String::from_utf8_lossy(&raw[..header_end]).into_owned();
        let content_len = headers
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().ok())
                    .flatten()
            })
            .unwrap_or(0);
        while raw.len() < header_end + content_len {
            let n = stream.read(&mut buf).unwrap();
            assert!(n > 0);
            raw.extend_from_slice(&buf[..n]);
        }
        String::from_utf8_lossy(&raw).into_owned()
    }

    #[test]
    fn free_drive_name_adds_numeric_suffix_on_collision() {
        let taken = ["Draftnook", "Draftnook 2"];
        let folder = free_drive_name("Draftnook", |name| Ok(taken.contains(&name))).unwrap();
        assert_eq!(folder, "Draftnook 3");

        let taken_files = ["Design.dnk"];
        let file = free_drive_name("Design.dnk", |name| Ok(taken_files.contains(&name))).unwrap();
        assert_eq!(file, "Design 2.dnk");
    }

    #[test]
    fn create_unique_folder_adds_suffix_when_default_name_collides() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let responses = [
                // 1. Search "Draftnook" -> collision
                r#"{"files":[{"id":"existing-1"}]}"#,
                // 2. Search "Draftnook 2" -> free
                r#"{"files":[]}"#,
                // 3. Create "Draftnook 2"
                r#"{"id":"folder-2"}"#,
            ];
            let mut created_body = String::new();
            for (index, response_body) in responses.into_iter().enumerate() {
                let (mut stream, _) = listener.accept().unwrap();
                let text = read_request(&mut stream);
                if index == 2 {
                    assert!(text.starts_with("POST /files?fields=id HTTP/1.1"));
                    created_body = text;
                } else {
                    assert!(text.starts_with("GET /files?q="));
                }
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response_body}",
                    response_body.len()
                );
                stream.write_all(reply.as_bytes()).unwrap();
            }
            created_body
        });

        let url = format!("http://127.0.0.1:{port}/files");
        let (id, name) = create_unique_folder_at(&url, "tok", DEFAULT_FOLDER).unwrap();
        assert_eq!(id, "folder-2");
        assert_eq!(name, "Draftnook 2");
        let body = server.join().unwrap();
        assert!(body.contains("\"name\":\"Draftnook 2\""));
    }

    #[test]
    fn callback_parser_checks_state_and_extracts_code() {
        let req = "GET /callback?state=abc123&code=4%2F0AX4Xf HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
        assert_eq!(parse_callback(req, "abc123").unwrap(), "4/0AX4Xf");

        let wrong_state = "GET /callback?state=other&code=ok HTTP/1.1\r\n\r\n";
        assert!(
            parse_callback(wrong_state, "abc123")
                .unwrap_err()
                .contains("state mismatch")
        );

        let denied = "GET /callback?error=access_denied&state=abc123 HTTP/1.1\r\n\r\n";
        assert!(
            parse_callback(denied, "abc123")
                .unwrap_err()
                .contains("access_denied")
        );
    }

    #[test]
    fn loopback_listener_ignores_favicon_and_receives_callback_code() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = Arc::clone(&cancel);
        let handle = thread::spawn(move || wait_for_callback(&listener, "state42", &cancel_worker));

        let mut favicon = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        favicon
            .write_all(b"GET /favicon.ico HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .unwrap();
        let mut resp = String::new();
        favicon.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 404"));

        let mut callback = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        callback
            .write_all(
                b"GET /callback?state=state42&code=4%2Fcode-ok HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
            )
            .unwrap();
        let mut ok_resp = String::new();
        callback.read_to_string(&mut ok_resp).unwrap();
        assert!(ok_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(ok_resp.contains("Connected to Google Drive"));

        let code = handle.join().unwrap().unwrap();
        assert_eq!(code, "4/code-ok");
    }

    #[test]
    fn token_exchange_and_refresh_work_against_oauth_endpoint() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            for response_body in [
                r#"{"access_token":"acc1","refresh_token":"ref1","expires_in":3600}"#,
                r#"{"access_token":"acc2","expires_in":3600}"#,
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let text = read_request(&mut stream);
                assert!(text.starts_with("POST /token HTTP/1.1"));
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response_body}",
                    response_body.len()
                );
                stream.write_all(reply.as_bytes()).unwrap();
            }
        });

        let url = format!("http://127.0.0.1:{port}/token");
        let tokens = exchange_code_at(
            &url,
            "cid",
            "csec",
            "auth-code",
            "http://127.0.0.1:9999/callback",
            "verifier",
        )
        .unwrap();
        assert_eq!(tokens.access_token, "acc1");
        assert_eq!(tokens.refresh_token, "ref1");

        let mut account = StoredAccount {
            email: "dev@example.com".to_owned(),
            access_token: tokens.access_token,
            refresh_token: tokens.refresh_token,
            expires_at: 0,
            folder_id: None,
        };
        refresh_access_token_at(&url, "cid", "csec", &mut account).unwrap();
        assert_eq!(account.access_token, "acc2");
        assert_eq!(account.refresh_token, "ref1");
        server.join().unwrap();
    }

    #[test]
    fn authorize_url_requests_drive_file_scope_and_pkce() {
        let url = authorize_url(
            "123.apps.googleusercontent.com",
            "http://127.0.0.1:50000/callback",
            "CHALLENGE",
            "STATE",
        );
        let (endpoint, query) = url.split_once('?').unwrap();
        assert_eq!(endpoint, AUTH_URL);
        let params: BTreeMap<_, _> = query
            .split('&')
            .map(|pair| {
                let (name, value) = pair.split_once('=').unwrap();
                (name, url_decode(value))
            })
            .collect();
        assert_eq!(params["client_id"], "123.apps.googleusercontent.com");
        assert_eq!(params["redirect_uri"], "http://127.0.0.1:50000/callback");
        assert_eq!(params["response_type"], "code");
        assert_eq!(params["scope"], DRIVE_SCOPE);
        assert_eq!(params["code_challenge"], "CHALLENGE");
        assert_eq!(params["code_challenge_method"], "S256");
        assert_eq!(params["state"], "STATE");
        assert_eq!(params["access_type"], "offline");
        assert_eq!(params["prompt"], "consent");
    }

    #[test]
    fn multipart_payload_contains_metadata_and_file_bytes() {
        let payload = multipart_related("bnd", "folder123", "design.dnk", b"PK\x03\x04test");
        let text = String::from_utf8_lossy(&payload);
        assert!(text.contains("--bnd\r\nContent-Type: application/json; charset=UTF-8"));
        assert!(text.contains("\"name\":\"design.dnk\""));
        assert!(text.contains("\"parents\":[\"folder123\"]"));
        assert!(text.contains("PK\x03\x04test"));
        assert!(text.ends_with("\r\n--bnd--\r\n"));
    }

    #[test]
    fn drive_config_round_trips_on_disk() {
        let path =
            std::env::temp_dir().join(format!("draftnook-gdrive-test-{}.json", std::process::id()));
        let _ = fs::remove_file(&path);
        let mut config = DriveConfig {
            client_id: "client-id".to_owned(),
            client_secret: "secret".to_owned(),
            auto_sync: true,
            folder_name: "Draftnook".to_owned(),
            account: Some(StoredAccount {
                email: "dev@example.com".to_owned(),
                access_token: "acc".to_owned(),
                refresh_token: "ref".to_owned(),
                expires_at: 9_999_999,
                folder_id: Some("folder-1".to_owned()),
            }),
            synced_files: BTreeMap::new(),
        };
        config
            .synced_files
            .insert("/tmp/a.dnk".to_owned(), "drive-file-1".to_owned());
        config.save(&path).unwrap();
        let loaded = DriveConfig::load(&path).unwrap();
        assert_eq!(loaded, config);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn resolves_and_reuses_existing_draftnook_folder() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let req = read_request(&mut stream);
            assert!(req.contains("mimeType"));
            assert!(req.contains("Draftnook"));
            let body = r#"{"files":[{"id":"existing-draftnook","name":"Draftnook"}]}"#;
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(reply.as_bytes()).unwrap();
        });
        let url = format!("http://127.0.0.1:{port}/files");
        let (id, name) = resolve_scoped_folder_at(&url, "tok", None, DEFAULT_FOLDER).unwrap();
        assert_eq!(id, "existing-draftnook");
        assert_eq!(name, "Draftnook");
        server.join().unwrap();
    }

    #[test]
    fn lists_only_dnk_files_inside_scoped_folder() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let req = read_request(&mut stream);
            assert!(req.contains("folder-42"));
            let body = r#"{"files":[
                {"id":"f1","name":"Landing.dnk","modifiedTime":"2026-12-29T20:00:00.000Z","size":"4096"},
                {"id":"f2","name":"Notes.txt","modifiedTime":"2026-12-29T19:00:00.000Z","size":"512"},
                {"id":"f3","name":"../escape.dnk","modifiedTime":"2026-12-29T18:00:00.000Z","size":"128"},
                {"id":"f4","name":"Board.DNK","modifiedTime":"2026-12-29T17:00:00.000Z","size":"8192"}
            ]}"#;
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(reply.as_bytes()).unwrap();
        });
        let url = format!("http://127.0.0.1:{port}/files");
        let files = list_dnk_files_at(&url, "tok", "folder-42").unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].id, "f1");
        assert_eq!(files[0].stem(), "Landing");
        assert_eq!(files[0].size, 4096);
        assert!(files[0].modified.is_some());
        assert_eq!(files[1].id, "f4");
        assert_eq!(files[1].stem(), "Board");
        server.join().unwrap();
    }

    #[test]
    fn refuses_download_outside_scoped_draftnook_folder() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = read_request(&mut stream);
            let body =
                r#"{"id":"f9","name":"Secret.dnk","parents":["other-folder"],"trashed":false}"#;
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(reply.as_bytes()).unwrap();
        });
        let url = format!("http://127.0.0.1:{port}/files");
        let file = DriveFile {
            id: "f9".to_owned(),
            name: "Secret.dnk".to_owned(),
            modified: None,
            size: 10,
        };
        let err = download_design_at(
            &url,
            "tok",
            "folder-42",
            &file,
            &std::env::temp_dir(),
            &BTreeMap::new(),
        )
        .unwrap_err();
        assert!(err.contains("Draftnook"), "{err}");
        server.join().unwrap();
    }

    #[test]
    fn parses_rfc3339_timestamps() {
        let epoch = parse_rfc3339("1970-01-01T00:00:00Z").unwrap();
        assert_eq!(epoch, UNIX_EPOCH);
        let dt = parse_rfc3339("2026-12-29T20:00:00.123Z").unwrap();
        assert!(dt > UNIX_EPOCH);
        assert!(parse_rfc3339("invalid").is_none());
    }
}
