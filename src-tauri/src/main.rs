#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::{HashSet, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tauri::menu::{MenuBuilder, MenuItem, PredefinedMenuItem};
use tauri::ipc::CapabilityBuilder;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::{DownloadEvent, NewWindowResponse};
use tauri::{
    AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_notification::{ActionPerformed, NotificationExt, PermissionState};
use sha2::{Digest, Sha256};
use url::{Host, Url};

static TRAY_AVAILABLE: AtomicBool = AtomicBool::new(false);
static QUITTING: AtomicBool = AtomicBool::new(false);
static POPUP_COUNTER: AtomicUsize = AtomicUsize::new(0);
static SHELL_FIRST_MODE: AtomicBool = AtomicBool::new(false);
static RUN_GENERATION: AtomicUsize = AtomicUsize::new(0);
static RECOVERY_IN_PROGRESS: AtomicBool = AtomicBool::new(false);
static RECOVERY_NOTICE: Mutex<Option<String>> = Mutex::new(None);

const SETTINGS_SCRIPT: &str = include_str!("settings_overlay.js");
const WEB_NOTIFICATIONS_KEY: &str = "webNotifications";
const LANGUAGE_KEY: &str = "language";
const THEME_KEY: &str = "theme";
const LAN_SHARE_KEY: &str = "lanShare";
const LAN_IP_KEY: &str = "lanIp";
const WEB_ARGS_ENV: &str = "DSH_LITE_WEB_ARGS";
const DOWNLOAD_FINISHED_EVENT: &str = "dsh-lite-download-finished";
const DEFAULT_CAPABILITY_JSON: &str = include_str!("../capabilities/default.json");
const UPDATE_EVENT: &str = "dsh-lite-update";
const THEME_EVENT: &str = "dsh-lite-theme";
const UPDATE_URL_ENV: &str = "DSH_LITE_UPDATE_URL";
const UPDATE_URL_KEY: &str = "updateUrl";
const DEFAULT_UPDATE_URL: &str =
    "https://github.com/earlcheungl/edsh/releases/latest/download/latest.json";
/// Shell page colors for the error surface that replaces a loaded page. The
/// inline custom properties keep working on pages with a restrictive CSP and
/// let the colors follow a live system theme change. Keep the shared colors in
/// sync with `dist/index.html`.
const PAGE_THEME_SCRIPT: &str = r#"const pageThemeMedia = window.matchMedia('(prefers-color-scheme: light)');
const pageThemePalettes = {
  dark: { bg: '#151517', fg: '#e8e8ea', note: '#c8c8ce', 'notice-border': '#d4b45a', 'notice-bg': 'rgba(212,180,90,.12)', 'notice-fg': '#e8e2ce', 'button-bg': '#24242b', 'button-fg': '#eee', 'control-border': 'rgba(255,255,255,.25)' },
  light: { bg: '#f5f5f7', fg: '#1c1c1f', note: '#55555f', 'notice-border': '#b8860b', 'notice-bg': 'rgba(212,180,90,.18)', 'notice-fg': '#5c4a12', 'button-bg': '#f0f0f3', 'button-fg': '#1c1c1f', 'control-border': 'rgba(0,0,0,.18)' },
};
const pageThemeIsLight = () => {
  const setting = window.__DSH_LITE_THEME_SETTING__;
  return setting === 'light' || (setting !== 'dark' && pageThemeMedia.matches);
};
const pageThemeApply = () => {
  const light = pageThemeIsLight();
  const palette = light ? pageThemePalettes.light : pageThemePalettes.dark;
  const rootStyle = document.documentElement.style;
  rootStyle.setProperty('color-scheme', light ? 'light' : 'dark');
  for (const name of Object.keys(palette)) rootStyle.setProperty('--dsh-lite-' + name, palette[name]);
};
pageThemeApply();
window.__dshLitePageThemeApply = pageThemeApply;
if (!window.__dshLitePageTheme) {
  window.__dshLitePageTheme = true;
  if (typeof pageThemeMedia.addEventListener === 'function') pageThemeMedia.addEventListener('change', pageThemeApply);
  else if (typeof pageThemeMedia.addListener === 'function') pageThemeMedia.addListener(pageThemeApply);
}
"#;
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Bump for every release. The update manifest compares this build number
/// when present, so same-version hotfixes can still be delivered.
const APP_BUILD: u64 = 4;
/// Keep in sync with the `identifier` in tauri.conf.json, the desktop entry
/// installed by scripts/install.sh and the embedded hicolor icon names.
/// GTK3 derives the Wayland `app_id` (and X11 WM_CLASS) from GLib's program
/// name, not from the GtkApplication ID, so main() sets this explicitly.
const APP_ID: &str = "dev.ecl.dsh-lite";
const MAIN_WINDOW_SIZE_FILE: &str = ".window-size.json";
const MAIN_WINDOW_DEFAULT_SIZE: (f64, f64) = (1280.0, 860.0);
const MAIN_WINDOW_MIN_SIZE: (f64, f64) = (800.0, 600.0);
/// GTK client-side decorations and shadow are included in `inner_size()` but
/// not in the content area sized by `set_size()`. Reserve logical room for
/// them when fitting a saved window into the monitor work area.
const MAIN_WINDOW_DECORATION_MARGIN: (f64, f64) = (80.0, 140.0);
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
const MAX_UPDATE_BYTES: u64 = 256 * 1024 * 1024;
const UPDATE_CHECK_SECONDS: u64 = 24 * 60 * 60;
const UPDATE_NETWORK_ATTEMPTS: u32 = 3;
/// Shipped `web` profile bundle list. Extra installed bundles stay as profile
/// dependencies so the Plugins page can re-enable or update them after recovery.
const DEFAULT_WEB_PROFILE_BUNDLES: [&str; 2] = ["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app"];
const PROFILE_PATCH_FILENAME: &str = "cordis.patch.yml";
/// The safe-mode recovery action must stay local-only: the LAN capability filter
/// in `shell_permissions` removes this permission.
const RECOVERY_PERMISSION: &str = "allow-lite-recover-profile";
/// DSH accepts up to 50 MiB encoded per image and 200 MiB aggregate; these
/// limits keep base64 output safely below those ceilings.
const CLIPBOARD_IMAGE_MAX_BYTES: u64 = 32 * 1024 * 1024;
const CLIPBOARD_IMAGE_MAX_TOTAL_BYTES: u64 = 128 * 1024 * 1024;
const CLIPBOARD_IMAGE_MAX_COUNT: usize = 20;
const USER_AGENT: &str = concat!("DSH-Lite/", env!("CARGO_PKG_VERSION"));
const APP_ICON_32: &[u8] = include_bytes!("../icons/32x32.png");
const APP_ICON_128: &[u8] = include_bytes!("../icons/128x128.png");
const APP_ICON_512: &[u8] = include_bytes!("../icons/icon.png");
/// Printed by the configured command before it runs. Everything the login
/// shell emitted while reading its profile comes before this marker and is
/// treated as startup noise.
const START_MARKER: &str = "\x1eDSH_LITE_START\x1e";
const START_MARKER_PRINTF: &str = "'\\036DSH_LITE_START\\036\\n'";

const DEFAULT_COMMAND: &str = r#"if [ -n "${DSH_LITE_NODE_BIN:-}" ] && [ -d "$DSH_LITE_NODE_BIN" ]; then export PATH="$DSH_LITE_NODE_BIN:$PATH"; fi
export npm_config_loglevel=http
export npm_config_prefer_offline=true
export npm_config_audit=false
export npm_config_fund=false
if command -v pnpm >/dev/null 2>&1; then exec pnpm dlx @deepseek-ai/dsh@next web --port 0 --no-open $DSH_LITE_WEB_ARGS; else exec npx -y @deepseek-ai/dsh@next web --port 0 --no-open $DSH_LITE_WEB_ARGS; fi"#;

/// The default command saved by builds before LAN sharing existed. Treat it as
/// the current default so stored configurations do not block LAN sharing.
const LEGACY_DEFAULT_COMMAND: &str = r#"if [ -n "${DSH_LITE_NODE_BIN:-}" ] && [ -d "$DSH_LITE_NODE_BIN" ]; then export PATH="$DSH_LITE_NODE_BIN:$PATH"; fi
export npm_config_loglevel=http
export npm_config_prefer_offline=true
export npm_config_audit=false
export npm_config_fund=false
if command -v pnpm >/dev/null 2>&1; then exec pnpm dlx @deepseek-ai/dsh@next web --port 0 --no-open; else exec npx -y @deepseek-ai/dsh@next web --port 0 --no-open; fi"#;

fn verbose_logging() -> bool {
    static VERBOSE: OnceLock<bool> = OnceLock::new();
    *VERBOSE.get_or_init(|| {
        matches!(
            std::env::var("DSH_LITE_VERBOSE").ok().as_deref(),
            Some("1") | Some("true") | Some("yes")
        )
    })
}

#[cfg(target_os = "linux")]
fn silence_known_glib_noise() {
    // The tray still uses the deprecated libayatana-appindicator binding,
    // which logs a warning on every launch. It is not actionable for users.
    glib::log_set_handler(
        Some("libayatana-appindicator"),
        glib::LogLevels::LEVEL_WARNING,
        false,
        false,
        |_domain: Option<&str>, _level: glib::LogLevel, _message: &str| {},
    );
}

#[cfg(target_os = "linux")]
fn sync_desktop_icons() {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return;
    };
    let hicolor = home.join(".local/share/icons/hicolor");
    let installed = [
        (format!("32x32/apps/{APP_ID}.png"), APP_ICON_32),
        (format!("128x128/apps/{APP_ID}.png"), APP_ICON_128),
        (format!("512x512/apps/{APP_ID}.png"), APP_ICON_512),
    ];
    let mut changed = false;
    for (relative, current) in installed {
        let path = hicolor.join(relative);
        if !path.is_file() {
            // Only refresh a desktop integration that is already installed.
            continue;
        }
        match std::fs::read(&path) {
            Ok(existing) if existing == current => {}
            _ => {
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if std::fs::write(&path, current).is_ok() {
                    changed = true;
                }
            }
        }
    }
    let icon = hicolor.join(format!("128x128/apps/{APP_ID}.png"));
    if !icon.is_file() {
        return;
    }
    let cache = hicolor.join("icon-theme.cache");
    let icon_modified = std::fs::metadata(&icon)
        .and_then(|metadata| metadata.modified())
        .ok();
    let cache_modified = std::fs::metadata(&cache)
        .and_then(|metadata| metadata.modified())
        .ok();
    let stale = match (icon_modified, cache_modified) {
        (Some(icon_time), Some(cache_time)) => icon_time > cache_time,
        (Some(_), None) => true,
        _ => false,
    };
    if !changed && !stale {
        return;
    }
    let _ = Command::new("gtk-update-icon-cache")
        .arg("-f")
        .arg("-t")
        .arg(&hicolor)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// The harness process launched in shell-first mode (None in plugin/direct mode).
#[derive(Default)]
struct ChildState {
    child: Mutex<Option<Child>>,
}

/// The last download that completed successfully, used by the page's
/// "show in folder" action. The page cannot pass a path of its own.
#[derive(Default)]
struct DownloadState {
    last: Mutex<Option<PathBuf>>,
}

/// Tray labels that change with the interface language.
#[derive(Default)]
struct TrayState {
    show_hide: Mutex<Option<MenuItem<tauri::Wry>>>,
    quit: Mutex<Option<MenuItem<tauri::Wry>>>,
}

#[derive(Default)]
struct ShareState {
    url: Mutex<Option<String>>,
    lan_ip: Mutex<Option<String>>,
    granted: Mutex<HashSet<String>>,
}

fn clear_share_state(app: &AppHandle) {
    if let Some(share) = app.try_state::<ShareState>() {
        *share
            .url
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        *share
            .lan_ip
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }
}

#[derive(Clone, serde::Serialize)]
struct UpdateInfo {
    state: String,
    current_version: String,
    current_build: u64,
    latest_version: String,
    latest_build: Option<u64>,
    notes: Vec<String>,
    notes_en: Vec<String>,
    update_url: String,
    configured: bool,
    available: bool,
    ready: bool,
    progress: u64,
    total: u64,
    error: String,
}

impl Default for UpdateInfo {
    fn default() -> Self {
        Self {
            state: "idle".to_string(),
            current_version: APP_VERSION.to_string(),
            current_build: APP_BUILD,
            latest_version: String::new(),
            latest_build: None,
            notes: Vec::new(),
            notes_en: Vec::new(),
            update_url: String::new(),
            configured: false,
            available: false,
            ready: false,
            progress: 0,
            total: 0,
            error: String::new(),
        }
    }
}

#[derive(Clone)]
struct PendingUpdate {
    url: String,
    sha256: String,
    version: String,
    build: Option<u64>,
    notes: Vec<String>,
    notes_en: Vec<String>,
}

#[derive(Default)]
struct UpdateState {
    info: Mutex<UpdateInfo>,
    pending: Mutex<Option<PendingUpdate>>,
    temp: Mutex<Option<PathBuf>>,
    busy: AtomicBool,
}

struct UpdateBusyGuard {
    app: AppHandle,
}

impl Drop for UpdateBusyGuard {
    fn drop(&mut self) {
        self.app
            .state::<UpdateState>()
            .busy
            .store(false, Ordering::SeqCst);
    }
}

#[derive(Clone, Copy)]
enum UpdateTask {
    Check,
    Download,
    Install,
}

#[derive(serde::Serialize)]
struct SettingsInfo {
    command: String,
    proxy: String,
    web_notifications: bool,
    notification_permission: String,
    language: String,
    theme: String,
    effective_language: String,
    source: String,
    config_path: String,
    default_command: String,
    env_override: bool,
}

#[derive(serde::Serialize)]
struct ClipboardImage {
    name: String,
    media_type: String,
    data: String,
}

fn primary_window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    app.get_webview_window("main")
        .or_else(|| app.get_webview_window("splash"))
}

fn show_window(app: &AppHandle) {
    if let Some(window) = primary_window(app) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn hide_window(app: &AppHandle) {
    if let Some(window) = primary_window(app) {
        let _ = window.hide();
    }
    keep_tray_alive(app);
}

fn toggle_window(app: &AppHandle) {
    if let Some(window) = primary_window(app) {
        let visible = window.is_visible().unwrap_or(false);
        let minimized = window.is_minimized().unwrap_or(false);
        if visible && !minimized {
            hide_window(app);
        } else {
            show_window(app);
        }
    }
}

/// A tray click on a window that is visible but behind another app brings it
/// forward instead of hiding it. Hiding is only for an already focused window.
fn focus_window_or_hide(app: &AppHandle) {
    if let Some(window) = primary_window(app) {
        let visible = window.is_visible().unwrap_or(false);
        let minimized = window.is_minimized().unwrap_or(false);
        if visible && !minimized && window.is_focused().unwrap_or(false) {
            hide_window(app);
        } else {
            show_window(app);
        }
    }
}

fn keep_tray_alive(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_visible(true);
    }
}

fn show_notification(
    app: &AppHandle,
    title: &str,
    body: &str,
    session_id: Option<&str>,
) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        if window.is_focused().unwrap_or(false) {
            return Ok(());
        }
    }
    show_notification_now(app, title, body, session_id)
}

fn show_notification_now(
    app: &AppHandle,
    title: &str,
    body: &str,
    session_id: Option<&str>,
) -> Result<(), String> {
    let mut builder = app
        .notification()
        .builder()
        .title(title)
        .body(body)
        .sound("default");
    if let Some(session_id) = session_id.filter(|value| !value.trim().is_empty()) {
        builder = builder.extra("sessionId", session_id);
    }
    builder.show().map_err(|error| {
        eprintln!("dsh-lite: notification failed: {error}");
        error.to_string()
    })
}

fn web_notifications_enabled() -> bool {
    file_config()
        .and_then(|config| config.get(WEB_NOTIFICATIONS_KEY).and_then(|value| value.as_bool()))
        .unwrap_or(true)
}

fn language_setting() -> String {
    file_config()
        .and_then(|config| {
            config
                .get(LANGUAGE_KEY)
                .and_then(|value| value.as_str())
                .map(str::to_string)
        })
        .filter(|value| matches!(value.as_str(), "zh" | "en"))
        .unwrap_or_else(|| "system".to_string())
}

fn theme_setting() -> String {
    file_config()
        .and_then(|config| {
            config
                .get(THEME_KEY)
                .and_then(|value| value.as_str())
                .map(str::to_string)
        })
        .filter(|value| matches!(value.as_str(), "light" | "dark"))
        .unwrap_or_else(|| "system".to_string())
}

fn system_language() -> String {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        let Ok(value) = std::env::var(key) else {
            continue;
        };
        let value = value.to_ascii_lowercase();
        if value.starts_with("zh") {
            return "zh".to_string();
        }
        if !value.is_empty()
            && value != "c"
            && !value.starts_with("c.")
            && !value.starts_with("posix")
        {
            return "en".to_string();
        }
    }
    "en".to_string()
}

fn effective_language() -> String {
    match language_setting().as_str() {
        "zh" => "zh".to_string(),
        "en" => "en".to_string(),
        _ => system_language(),
    }
}

fn lan_share_enabled() -> bool {
    file_config()
        .and_then(|config| config.get(LAN_SHARE_KEY).and_then(|value| value.as_bool()))
        .unwrap_or(false)
}

fn set_lan_share_in_document(
    document: &mut serde_json::Map<String, serde_json::Value>,
    enabled: bool,
    lan_ip: Option<&str>,
) {
    if enabled {
        document.insert(LAN_SHARE_KEY.into(), serde_json::Value::Bool(true));
        if let Some(lan_ip) = lan_ip {
            document.insert(
                LAN_IP_KEY.into(),
                serde_json::Value::String(lan_ip.to_string()),
            );
        } else {
            document.remove(LAN_IP_KEY);
        }
    } else {
        document.remove(LAN_SHARE_KEY);
        document.remove(LAN_IP_KEY);
    }
}

fn usable_lan_ipv4(ip: Ipv4Addr) -> bool {
    !ip.is_loopback()
        && !ip.is_unspecified()
        && !ip.is_link_local()
        && ip != Ipv4Addr::BROADCAST
        && !ip.is_multicast()
}

fn lan_ip_from_url(url: &Url) -> Option<String> {
    match url.host() {
        Some(Host::Ipv4(ip)) if usable_lan_ipv4(ip) => Some(ip.to_string()),
        _ => None,
    }
}

fn is_private_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    a == 10 || (a == 172 && (16..=31).contains(&b)) || (a == 192 && b == 168)
}

fn is_virtual_interface(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [
        "lo",
        "docker",
        "veth",
        "virbr",
        "br-",
        "tun",
        "tap",
        "wg",
        "zt",
        "tailscale",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
}

#[cfg(unix)]
fn interface_ipv4_addresses() -> Vec<(String, Ipv4Addr)> {
    use std::ffi::CStr;

    let mut results = Vec::new();
    unsafe {
        let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut head) != 0 {
            return results;
        }
        let mut cursor = head;
        while !cursor.is_null() {
            let ifa = &*cursor;
            cursor = ifa.ifa_next;
            if ifa.ifa_addr.is_null() {
                continue;
            }
            if (*ifa.ifa_addr).sa_family as i32 != libc::AF_INET {
                continue;
            }
            let flags = ifa.ifa_flags as i32;
            let required = libc::IFF_UP | libc::IFF_RUNNING;
            if flags & required != required || flags & libc::IFF_LOOPBACK != 0 {
                continue;
            }
            let name = if ifa.ifa_name.is_null() {
                String::new()
            } else {
                CStr::from_ptr(ifa.ifa_name).to_string_lossy().into_owned()
            };
            let address = (*(ifa.ifa_addr as *const libc::sockaddr_in)).sin_addr.s_addr;
            let ip = Ipv4Addr::from(u32::from_be(address));
            if usable_lan_ipv4(ip) && !is_virtual_interface(&name) {
                results.push((name, ip));
            }
        }
        libc::freeifaddrs(head);
    }
    results
}

#[cfg(not(unix))]
fn interface_ipv4_addresses() -> Vec<(String, Ipv4Addr)> {
    Vec::new()
}

fn route_lan_ipv4() -> Option<Ipv4Addr> {
    if let Ok(socket) = UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("1.1.1.1:80").is_ok() {
            if let Ok(address) = socket.local_addr() {
                if let IpAddr::V4(ip) = address.ip() {
                    if usable_lan_ipv4(ip) {
                        return Some(ip);
                    }
                }
            }
        }
    }
    None
}

fn primary_lan_ipv4() -> Option<Ipv4Addr> {
    let route_ip = route_lan_ipv4();
    let mut candidates = interface_ipv4_addresses();
    if let Some(route_ip) = route_ip {
        if candidates
            .iter()
            .any(|(_, candidate)| *candidate == route_ip)
        {
            return Some(route_ip);
        }
    }
    candidates.sort_by_key(|(_, ip)| !is_private_ipv4(*ip));
    candidates
        .into_iter()
        .find(|(_, ip)| usable_lan_ipv4(*ip))
        .map(|(_, ip)| ip)
        .or(route_ip)
}

fn command_accepts_web_args(command: &str) -> bool {
    command.contains(WEB_ARGS_ENV) || safe_to_append_web_args(command)
}

fn safe_to_append_web_args(command: &str) -> bool {
    let command = command.trim();
    if command.is_empty() || command.ends_with('\\') {
        return false;
    }
    if command.contains('\n') || command.contains('\r') {
        return false;
    }
    let risky = [";", "|", "&", "`", "$(", ">", "<", "#", "(", ")"];
    !risky.iter().any(|token| command.contains(token))
}

fn shell_permissions() -> Vec<String> {
    serde_json::from_str::<serde_json::Value>(DEFAULT_CAPABILITY_JSON)
        .ok()
        .and_then(|value| {
            value
                .get("permissions")
                .and_then(|permissions| permissions.as_array())
                .cloned()
        })
        .map(|permissions| {
            permissions
                .into_iter()
                .filter_map(|permission| permission.as_str().map(str::to_string))
                .filter(|permission| permission != RECOVERY_PERMISSION)
                .collect()
        })
        .unwrap_or_default()
}

fn grant_lan_capability(app: &AppHandle, lan_ip: &str) {
    let state = app.state::<ShareState>();
    {
        let mut granted = state
            .granted
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !granted.insert(lan_ip.to_string()) {
            return;
        }
    }
    let permissions = shell_permissions();
    if permissions.is_empty() {
        eprintln!("dsh-lite: cannot read shell permissions for LAN sharing");
        return;
    }
    let mut capability = CapabilityBuilder::new(format!(
        "lan-share-{}",
        lan_ip.replace('.', "-").replace(':', "-")
    ))
    .window("main")
    .local(false)
    .remote(format!("http://{lan_ip}:*"));
    for permission in permissions {
        capability = capability.permission(permission);
    }
    if let Err(error) = app.add_capability(capability) {
        eprintln!("dsh-lite: cannot grant LAN IPC capability: {error}");
        state
            .granted
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(lan_ip);
    }
}

fn render_qr_svg(data: &str) -> String {
    let Ok(code) = qrcode::QrCode::with_error_correction_level(data.as_bytes(), qrcode::EcLevel::M)
    else {
        return String::new();
    };
    let width = code.width();
    let colors = code.to_colors();
    let margin = 4usize;
    let total = width + margin * 2;
    let mut svg = String::with_capacity(total * total * 12);
    {
        use std::fmt::Write as _;
        let _ = write!(
            svg,
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {total} {total}" shape-rendering="crispEdges"><rect width="{total}" height="{total}" fill="#fff"/>"##
        );
        for (index, color) in colors.iter().enumerate() {
            if *color != qrcode::Color::Dark {
                continue;
            }
            let x = index % width + margin;
            let y = index / width + margin;
            let _ = write!(
                svg,
                r##"<rect x="{x}" y="{y}" width="1" height="1" fill="#000"/>"##
            );
        }
    }
    svg.push_str("</svg>");
    svg
}

#[derive(serde::Serialize)]
struct LanShareInfo {
    supported: bool,
    external: bool,
    enabled: bool,
    active: bool,
    available: bool,
    ip: String,
    url: String,
    command_ready: bool,
    restart_required: bool,
    qr_svg: String,
}

fn build_lan_share_info(app: &AppHandle) -> LanShareInfo {
    let external = !SHELL_FIRST_MODE.load(Ordering::SeqCst);
    let supported = true;
    let enabled = lan_share_enabled();
    let command = configured_command().unwrap_or_else(|| DEFAULT_COMMAND.to_string());
    let command_ready = external || command_accepts_web_args(&command);
    let current_ip = primary_lan_ipv4().map(|ip| ip.to_string());
    let state = app.state::<ShareState>();
    let active_ip = state
        .lan_ip
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
        .unwrap_or_default();
    let url = state
        .url
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
        .unwrap_or_default();
    let active = !active_ip.is_empty() && !url.is_empty();
    let ip = if active_ip.is_empty() {
        current_ip.clone().unwrap_or_default()
    } else {
        active_ip
    };
    let qr_svg = if active && !url.is_empty() {
        render_qr_svg(&url)
    } else {
        String::new()
    };
    LanShareInfo {
        supported,
        external,
        enabled,
        active,
        available: current_ip.is_some(),
        ip,
        url,
        command_ready,
        restart_required: enabled != active,
        qr_svg,
    }
}

fn update_url() -> Option<String> {
    if let Some(url) = std::env::var(UPDATE_URL_ENV)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    {
        return Some(url);
    }
    if let Some(config) = file_config() {
        if let Some(value) = config.get(UPDATE_URL_KEY) {
            return value
                .as_str()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty());
        }
    }
    Some(DEFAULT_UPDATE_URL.to_string())
}

fn validate_update_url(raw: &str) -> Result<(), String> {
    let url = Url::parse(raw).map_err(|error| format!("invalid update URL: {error}"))?;
    match url.scheme() {
        "https" => Ok(()),
        "http" => {
            let loopback = match url.host() {
                Some(Host::Domain(name)) => name.eq_ignore_ascii_case("localhost"),
                Some(Host::Ipv4(ip)) => ip.is_loopback(),
                Some(Host::Ipv6(ip)) => ip.is_loopback(),
                None => false,
            };
            if loopback {
                Ok(())
            } else {
                Err("update URL must use HTTPS (HTTP is only allowed for localhost)".to_string())
            }
        }
        _ => Err("update URL must use HTTPS".to_string()),
    }
}

fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let core = text.trim().trim_start_matches('v');
    let core = core.split(|c| c == '-' || c == '+').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

fn is_update_newer(version: &str, build: Option<u64>) -> bool {
    if let Some(build) = build {
        return build > APP_BUILD;
    }
    match (parse_version(version), parse_version(APP_VERSION)) {
        (Some(remote), Some(current)) => remote > current,
        _ => false,
    }
}

fn json_string_list(value: Option<&serde_json::Value>) -> Vec<String> {
    match value {
        Some(serde_json::Value::Array(items)) => items
            .iter()
            .filter_map(|item| item.as_str().map(str::trim))
            .filter(|item| !item.is_empty())
            .map(str::to_string)
            .collect(),
        Some(serde_json::Value::String(text)) => text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

fn manifest_from_json(value: &serde_json::Value) -> Result<PendingUpdate, String> {
    let version = value
        .get("version")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .unwrap_or("");
    if version.is_empty() {
        return Err("update manifest is missing version".to_string());
    }
    let build = value.get("build").and_then(|value| value.as_u64());
    let url = value
        .get("url")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .unwrap_or("");
    if url.is_empty() {
        return Err("update manifest is missing url".to_string());
    }
    validate_update_url(url)?;
    let sha256 = value
        .get("sha256")
        .and_then(|value| value.as_str())
        .map(|value| value.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if sha256.len() != 64 || !sha256.chars().all(|character| character.is_ascii_hexdigit()) {
        return Err("update manifest must provide a 64-character hex sha256".to_string());
    }
    let notes = json_string_list(value.get("notes"));
    let notes_en = json_string_list(
        value
            .get("notes_en")
            .or_else(|| value.get("notesEn")),
    );
    Ok(PendingUpdate {
        url: url.to_string(),
        sha256,
        version: version.to_string(),
        build,
        notes,
        notes_en,
    })
}

fn env_proxy_url() -> Option<String> {
    [
        "HTTPS_PROXY",
        "https_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "ALL_PROXY",
        "all_proxy",
    ]
    .iter()
    .find_map(|name| {
        std::env::var(name)
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    })
    .map(|value| normalize_proxy_url(&value))
}

#[cfg(target_os = "linux")]
fn desktop_http_proxy() -> Option<String> {
    use gio::prelude::SettingsExt as _;

    let source = gio::SettingsSchemaSource::default()?;
    source.lookup("org.gnome.system.proxy", true)?;
    let settings = gio::Settings::new("org.gnome.system.proxy");
    if settings.string("mode").as_str() != "manual" {
        return None;
    }
    for schema in [
        "org.gnome.system.proxy.https",
        "org.gnome.system.proxy.http",
    ] {
        if source.lookup(schema, true).is_none() {
            continue;
        }
        let settings = gio::Settings::new(schema);
        let host = settings.string("host");
        let port = settings.int("port");
        if !host.is_empty() && port > 0 && port <= u16::MAX as i32 {
            return Some(format!("http://{host}:{port}"));
        }
    }
    None
}

#[cfg(not(target_os = "linux"))]
fn desktop_http_proxy() -> Option<String> {
    None
}

fn normalize_proxy_url(raw: &str) -> String {
    let raw = raw.trim();
    if raw.contains("://") {
        raw.to_string()
    } else {
        format!("http://{raw}")
    }
}

fn usable_proxy_url(raw: &str) -> Option<String> {
    let normalized = normalize_proxy_url(raw);
    ureq::Proxy::new(&normalized)
        .ok()
        .map(|_| normalized)
}

fn update_proxy_url() -> Option<String> {
    file_proxy()
        .and_then(|proxy| usable_proxy_url(&proxy))
        .or_else(|| env_proxy_url().and_then(|proxy| usable_proxy_url(&proxy)))
        .or_else(|| desktop_http_proxy().and_then(|proxy| usable_proxy_url(&proxy)))
}

fn http_agent(timeout: Duration) -> ureq::Agent {
    let mut builder = ureq::Agent::config_builder().timeout_global(Some(timeout));
    let proxy_url = update_proxy_url();
    if verbose_logging() && proxy_url.is_some() {
        eprintln!("dsh-lite: update request uses a proxy");
    }
    if let Some(proxy_url) = proxy_url {
        match ureq::Proxy::new(&proxy_url) {
            Ok(proxy) => builder = builder.proxy(Some(proxy)),
            Err(error) => {
                if verbose_logging() {
                    eprintln!("dsh-lite: ignoring invalid update proxy: {error}");
                }
                builder = builder.proxy(None);
            }
        }
    } else {
        builder = builder.proxy(None);
    }
    builder.build().into()
}

fn fetch_update_manifest_once(url: &str) -> Result<serde_json::Value, String> {
    let agent = http_agent(Duration::from_secs(20));
    let response = agent
        .get(url)
        .header("user-agent", USER_AGENT)
        .call()
        .map_err(|error| format!("update check failed: {error}"))?;
    let mut response = response;
    let body = response.body_mut();
    let reader = body.as_reader();
    let mut text = String::new();
    reader
        .take(MAX_MANIFEST_BYTES)
        .read_to_string(&mut text)
        .map_err(|error| format!("cannot read update manifest: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("invalid update manifest: {error}"))
}

fn fetch_update_manifest(url: &str) -> Result<serde_json::Value, String> {
    let mut last_error = String::new();
    for attempt in 0..UPDATE_NETWORK_ATTEMPTS {
        match fetch_update_manifest_once(url) {
            Ok(value) => return Ok(value),
            Err(error) => {
                if verbose_logging() {
                    eprintln!(
                        "dsh-lite: update manifest attempt {}/{} failed: {error}",
                        attempt + 1,
                        UPDATE_NETWORK_ATTEMPTS
                    );
                }
                last_error = error;
                if attempt + 1 < UPDATE_NETWORK_ATTEMPTS {
                    std::thread::sleep(Duration::from_millis(500 * (attempt as u64 + 1)));
                }
            }
        }
    }
    Err(format!(
        "{last_error} (after {UPDATE_NETWORK_ATTEMPTS} attempts)"
    ))
}

fn app_state_dir() -> PathBuf {
    let base = std::env::var("XDG_STATE_HOME")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|home| PathBuf::from(home).join(".local").join("state"))
        })
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("dsh-lite")
}

fn update_check_stamp_path() -> PathBuf {
    app_state_dir().join("last-update-check")
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn update_check_due() -> bool {
    let Ok(text) = std::fs::read_to_string(update_check_stamp_path()) else {
        return true;
    };
    let Ok(last) = text.trim().parse::<u64>() else {
        return true;
    };
    unix_now().saturating_sub(last) >= UPDATE_CHECK_SECONDS
}

fn record_update_check() {
    let path = update_check_stamp_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(error) = std::fs::write(&path, unix_now().to_string()) {
        if verbose_logging() {
            eprintln!("dsh-lite: cannot record update check: {error}");
        }
    }
}

fn update_info_snapshot(app: &AppHandle) -> UpdateInfo {
    let state = app.state::<UpdateState>();
    let mut info = state
        .info
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let url = update_url();
    info.configured = url.is_some();
    info.update_url = url.unwrap_or_default();
    info.current_version = APP_VERSION.to_string();
    info.current_build = APP_BUILD;
    info.available = state
        .pending
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .is_some();
    info.ready = state
        .temp
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .is_some();
    info
}

fn emit_update_info(app: &AppHandle) {
    let info = update_info_snapshot(app);
    let _ = app.emit_to("main", UPDATE_EVENT, info);
}

fn update_info_mut(app: &AppHandle, mutate: impl FnOnce(&mut UpdateInfo)) {
    {
        let state = app.state::<UpdateState>();
        let mut info = state
            .info
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        mutate(&mut info);
    }
    emit_update_info(app);
}

fn clear_pending_update(app: &AppHandle) {
    let state = app.state::<UpdateState>();
    let temp = state
        .temp
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take();
    if let Some(path) = temp {
        let _ = std::fs::remove_file(path);
    }
    *state
        .pending
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file =
        std::fs::File::open(path).map_err(|error| format!("cannot open update file: {error}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("cannot read update file: {error}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn spawn_restart_helper(binary: &Path, pid: u32) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;

        let mut command = Command::new("/bin/sh");
        command
            .arg("-c")
            .arg("while kill -0 \"$1\" 2>/dev/null; do sleep 0.1; done; exec \"$2\"")
            .arg("dsh-lite-updater")
            .arg(pid.to_string())
            .arg(binary)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .env_remove("DSH_LITE_URL")
            .env_remove("DSH_LITE_MANAGED_BY_PLUGIN")
            .env_remove("DSH_LITE_MANAGED_BY_SHELL")
            .env_remove("DSH_LITE_SELFTEST_CLOSE_MS")
            .env_remove("DSH_LITE_SELFTEST_CLOSE_SPLASH_MS");
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        command
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("cannot restart DSH Lite: {error}"))
    }
    #[cfg(not(unix))]
    {
        let _ = (binary, pid);
        Err("restart after update is only implemented on Unix".to_string())
    }
}

fn perform_update_check(app: &AppHandle) -> Result<(), String> {
    let result = (|| -> Result<(), String> {
        let url = update_url().ok_or_else(|| "update source is disabled".to_string())?;
        validate_update_url(&url)?;
        clear_pending_update(app);
        update_info_mut(app, |info| {
            info.state = "checking".to_string();
            info.latest_version.clear();
            info.latest_build = None;
            info.notes.clear();
            info.notes_en.clear();
            info.progress = 0;
            info.total = 0;
            info.error.clear();
        });
        let value = fetch_update_manifest(&url)?;
        let pending = manifest_from_json(&value)?;
        if is_update_newer(&pending.version, pending.build) {
            {
                let state = app.state::<UpdateState>();
                *state
                    .pending
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(pending.clone());
            }
            update_info_mut(app, |info| {
                info.state = "available".to_string();
                info.latest_version = pending.version.clone();
                info.latest_build = pending.build;
                info.notes = pending.notes.clone();
                info.notes_en = pending.notes_en.clone();
                info.error.clear();
            });
        } else {
            update_info_mut(app, |info| {
                info.state = "up-to-date".to_string();
                info.latest_version = pending.version.clone();
                info.latest_build = pending.build;
                info.notes = pending.notes.clone();
                info.notes_en = pending.notes_en.clone();
                info.error.clear();
            });
        }
        record_update_check();
        Ok(())
    })();
    if let Err(error) = &result {
        update_info_mut(app, |info| {
            info.state = "error".to_string();
            info.error = error.clone();
        });
    }
    result
}

fn download_update_file(
    app: &AppHandle,
    pending: &PendingUpdate,
    directory: &Path,
    agent: &ureq::Agent,
) -> Result<(tempfile::NamedTempFile, u64, u64), String> {
    let mut response = agent
        .get(&pending.url)
        .header("user-agent", USER_AGENT)
        .call()
        .map_err(|error| format!("update download failed: {error}"))?;
    let total = response
        .headers()
        .get("content-length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    if total > MAX_UPDATE_BYTES {
        return Err(format!("update is too large ({total} bytes)"));
    }
    let mut temp = tempfile::Builder::new()
        .prefix(".dsh-lite-update-")
        .tempfile_in(directory)
        .map_err(|error| format!("cannot create update file: {error}"))?;
    let mut reader = response.body_mut().as_reader();
    let mut buffer = [0u8; 64 * 1024];
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| format!("update download interrupted: {error}"))?;
        if read == 0 {
            break;
        }
        downloaded += read as u64;
        if downloaded > MAX_UPDATE_BYTES {
            return Err(format!(
                "update is too large (over {MAX_UPDATE_BYTES} bytes)"
            ));
        }
        temp.as_file_mut()
            .write_all(&buffer[..read])
            .map_err(|error| format!("cannot write update file: {error}"))?;
        hasher.update(&buffer[..read]);
        if last_emit.elapsed() >= Duration::from_millis(200) {
            update_info_mut(app, |info| {
                info.progress = downloaded;
                info.total = total;
            });
            last_emit = Instant::now();
        }
    }
    if total > 0 && downloaded != total {
        return Err(format!(
            "update download incomplete: expected {total} bytes, got {downloaded}"
        ));
    }
    temp.as_file_mut()
        .sync_all()
        .map_err(|error| format!("cannot flush update file: {error}"))?;
    let digest = hex::encode(hasher.finalize());
    if !digest.eq_ignore_ascii_case(&pending.sha256) {
        return Err(format!(
            "update checksum mismatch: expected {}, got {digest}",
            pending.sha256
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let permissions = std::fs::Permissions::from_mode(0o755);
        temp.as_file()
            .set_permissions(permissions)
            .map_err(|error| format!("cannot make update executable: {error}"))?;
    }
    Ok((temp, total, downloaded))
}

fn perform_update_download(app: &AppHandle) -> Result<(), String> {
    let pending = {
        let state = app.state::<UpdateState>();
        let pending = state
            .pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        pending
    };
    let result = (|| -> Result<(), String> {
        let pending =
            pending.ok_or_else(|| "no update is available to download".to_string())?;
        validate_update_url(&pending.url)?;
        {
            let state = app.state::<UpdateState>();
            let old = state
                .temp
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take();
            if let Some(path) = old {
                let _ = std::fs::remove_file(path);
            }
        }
        update_info_mut(app, |info| {
            info.state = "downloading".to_string();
            info.progress = 0;
            info.total = 0;
            info.error.clear();
        });
        let (target, _) = update_install_paths()?;
        let directory = target
            .parent()
            .ok_or_else(|| "update target has no parent directory".to_string())?;
        let agent = http_agent(Duration::from_secs(600));
        let mut last_error = String::new();
        for attempt in 0..UPDATE_NETWORK_ATTEMPTS {
            update_info_mut(app, |info| {
                info.progress = 0;
                info.total = 0;
                info.error.clear();
            });
            match download_update_file(app, &pending, directory, &agent) {
                Ok((temp, total, downloaded)) => {
                    let (_file, path) = temp
                        .keep()
                        .map_err(|error| format!("cannot keep update file: {}", error.error))?;
                    {
                        let state = app.state::<UpdateState>();
                        *state
                            .temp
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(path);
                    }
                    update_info_mut(app, |info| {
                        info.state = "ready".to_string();
                        info.progress = downloaded;
                        info.total = if total > 0 { total } else { downloaded };
                        info.error.clear();
                    });
                    return Ok(());
                }
                Err(error) => {
                    if verbose_logging() {
                        eprintln!(
                            "dsh-lite: update download attempt {}/{} failed: {error}",
                            attempt + 1,
                            UPDATE_NETWORK_ATTEMPTS
                        );
                    }
                    last_error = error;
                    if attempt + 1 < UPDATE_NETWORK_ATTEMPTS {
                        std::thread::sleep(Duration::from_millis(1000 * (attempt as u64 + 1)));
                    }
                }
            }
        }
        Err(format!(
            "{last_error} (after {UPDATE_NETWORK_ATTEMPTS} attempts)"
        ))
    })();
    if let Err(error) = &result {
        update_info_mut(app, |info| {
            info.state = "error".to_string();
            info.error = error.clone();
        });
    }
    result
}

/// Resolve the file an update replaces and the file the restart helper must
/// launch. AppImages run from a temporary read-only mount, so their persistent
/// `APPIMAGE` file is the update target instead of `current_exe()`.
fn update_install_paths() -> Result<(PathBuf, PathBuf), String> {
    let executable =
        std::env::current_exe().map_err(|error| format!("cannot locate executable: {error}"))?;
    if let Some(appimage) = std::env::var_os("APPIMAGE").filter(|value| !value.is_empty()) {
        let appimage = PathBuf::from(appimage);
        let resolved = std::fs::canonicalize(&appimage).map_err(|error| {
            format!(
                "cannot resolve AppImage {}: {error}",
                appimage.display()
            )
        })?;
        if !resolved.is_file() {
            return Err(format!(
                "AppImage target {} is not a regular file",
                resolved.display()
            ));
        }
        return Ok((resolved.clone(), resolved));
    }
    Ok((executable.clone(), executable))
}

fn perform_update_install(app: &AppHandle) -> Result<(), String> {
    let (temp_path, expected_sha) = {
        let state = app.state::<UpdateState>();
        let temp = state
            .temp
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let sha = state
            .pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .map(|pending| pending.sha256.clone());
        (temp, sha)
    };
    let result = (|| -> Result<(), String> {
        let temp_path =
            temp_path.ok_or_else(|| "no downloaded update is ready to install".to_string())?;
        let expected_sha =
            expected_sha.ok_or_else(|| "no update manifest is available".to_string())?;
        let digest = sha256_file(&temp_path)?;
        if !digest.eq_ignore_ascii_case(&expected_sha) {
            let _ = std::fs::remove_file(&temp_path);
            {
                let state = app.state::<UpdateState>();
                *state
                    .temp
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
            }
            return Err(format!(
                "update checksum mismatch before install: expected {expected_sha}, got {digest}"
            ));
        }
        let (target, restart_path) = update_install_paths()?;
        #[cfg(unix)]
        {
            std::fs::rename(&temp_path, &target).map_err(|error| {
                format!(
                    "cannot replace update target {}: {error}",
                    target.display()
                )
            })?;
        }
        #[cfg(not(unix))]
        {
            return Err("in-place self-update is only implemented on Unix".to_string());
        }
        {
            let state = app.state::<UpdateState>();
            *state
                .temp
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        }
        let pid = std::process::id();
        spawn_restart_helper(&restart_path, pid)?;
        QUITTING.store(true, Ordering::SeqCst);
        stop_child(app);
        app.exit(0);
        Ok(())
    })();
    if let Err(error) = &result {
        update_info_mut(app, |info| {
            info.state = "error".to_string();
            info.error = error.clone();
        });
    }
    result
}

fn spawn_update_task(app: &AppHandle, task: UpdateTask) -> Result<(), String> {
    let state = app.state::<UpdateState>();
    if state.busy.swap(true, Ordering::SeqCst) {
        return Err("an update operation is already running".to_string());
    }
    let preflight = match task {
        UpdateTask::Check => update_url()
            .ok_or_else(|| "update source is disabled".to_string())
            .and_then(|url| validate_update_url(&url)),
        UpdateTask::Download => {
            let available = state
                .pending
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .is_some();
            if available {
                Ok(())
            } else {
                Err("no update is available to download".to_string())
            }
        }
        UpdateTask::Install => {
            let ready = state
                .temp
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .is_some();
            if ready {
                Ok(())
            } else {
                Err("no downloaded update is ready to install".to_string())
            }
        }
    };
    if let Err(error) = preflight {
        state.busy.store(false, Ordering::SeqCst);
        return Err(error);
    }
    update_info_mut(app, |info| match task {
        UpdateTask::Check => {
            info.state = "checking".to_string();
            info.error.clear();
        }
        UpdateTask::Download => {
            info.state = "downloading".to_string();
            info.progress = 0;
            info.total = 0;
            info.error.clear();
        }
        UpdateTask::Install => {
            info.state = "installing".to_string();
            info.error.clear();
        }
    });
    let app = app.clone();
    std::thread::spawn(move || {
        let _guard = UpdateBusyGuard { app: app.clone() };
        let result = match task {
            UpdateTask::Check => perform_update_check(&app),
            UpdateTask::Download => perform_update_download(&app),
            UpdateTask::Install => perform_update_install(&app),
        };
        if let Err(error) = result {
            if verbose_logging() {
                eprintln!("dsh-lite: update task failed: {error}");
            }
        }
    });
    Ok(())
}

fn spawn_auto_update_check(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(5));
        if update_url().is_none() || !update_check_due() {
            return;
        }
        {
            let state = app.state::<UpdateState>();
            let pending = state
                .pending
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .is_some();
            let ready = state
                .temp
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .is_some();
            if pending || ready {
                return;
            }
        }
        if let Err(error) = spawn_update_task(&app, UpdateTask::Check) {
            if verbose_logging() {
                println!("dsh-lite: automatic update check skipped: {error}");
            }
        }
    });
}

fn notification_permission(app: &AppHandle) -> String {
    app.notification()
        .permission_state()
        .map(|state| state.to_string())
        .unwrap_or_else(|_| "unknown".to_string())
}

fn notification_session_id(message: &serde_json::Value) -> Option<String> {
    message
        .get("sessionId")
        .or_else(|| message.get("session_id"))
        .and_then(|value| value.as_str())
        .map(str::to_string)
}

fn notification_click_payload(performed: &ActionPerformed) -> serde_json::Value {
    let mut session_id = None;
    let mut title = String::new();
    let mut body = String::new();
    if let Some(notification) = performed.notification() {
        session_id = notification
            .extra()
            .get("sessionId")
            .and_then(|value| value.as_str())
            .map(str::to_string);
        title = notification.title().unwrap_or_default().to_string();
        body = notification.body().unwrap_or_default().to_string();
    }
    serde_json::json!({
        "sessionId": session_id,
        "title": title,
        "body": body,
    })
}

/// Register the single click handler shared by web and plugin notifications.
/// A click restores the main window and hands the session id back to the page
/// through `window.dshShell.onNotificationClick`.
fn setup_notification_actions(app: &AppHandle) {
    let handle = app.clone();
    let result = app.notification().on_action(move |performed| {
        if performed.action_id() != "tap" {
            return;
        }
        let payload = notification_click_payload(performed);
        if verbose_logging() {
            println!(
                "dsh-lite: notification clicked (session={})",
                payload
                    .get("sessionId")
                    .and_then(|value| value.as_str())
                    .unwrap_or("-")
            );
        }
        let main_handle = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            show_window(&main_handle);
            if let Some(window) = main_handle.get_webview_window("main") {
                let serialized =
                    serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
                let script = format!(
                    "window.dshShell && typeof window.dshShell.__dshNotifyClick === 'function' && window.dshShell.__dshNotifyClick({serialized});"
                );
                let _ = window.eval(script);
            }
        });
    });
    if let Err(error) = result {
        eprintln!("dsh-lite: cannot register notification click handler: {error}");
    }
}

fn redact_tokens(input: &str) -> String {
    let mut out = String::new();
    let mut rest = input;
    while let Some(index) = rest.find("token=") {
        out.push_str(&rest[..index + 6]);
        let after = &rest[index + 6..];
        let end = after
            .find(|c: char| c == '&' || c.is_whitespace() || c == '"' || c == '\'' || c == ')' || c == ']')
            .unwrap_or(after.len());
        out.push_str("<redacted>");
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

fn js_string(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string())
}

fn is_local_app_window(window: &tauri::WebviewWindow) -> bool {
    if window.label() == "splash" {
        return true;
    }
    if window.label() != "main" {
        return false;
    }
    let Ok(url) = window.url() else {
        return false;
    };
    match url.host() {
        Some(Host::Domain(host)) => host.eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

#[derive(Clone, Debug, Default)]
struct StartupSignals {
    startup_failed: bool,
    failed_packages: Vec<String>,
    done: bool,
}

fn observe_startup_line(signals: &Arc<Mutex<StartupSignals>>, line: &str) {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return;
    }
    let Ok(mut signals) = signals.lock() else {
        return;
    };
    if trimmed.starts_with("dsh: startup failed:") {
        signals.startup_failed = true;
        return;
    }
    if !signals.startup_failed {
        return;
    }
    let Some(package) = trimmed.strip_prefix("Package: ") else {
        return;
    };
    let package = package.trim();
    if package.is_empty()
        || signals.failed_packages.len() >= 64
        || signals.failed_packages.iter().any(|existing| existing == package)
    {
        return;
    }
    signals.failed_packages.push(package.to_string());
}

fn wait_for_startup_signals(
    signals: &Arc<Mutex<StartupSignals>>,
    timeout: Duration,
) -> StartupSignals {
    let deadline = Instant::now() + timeout;
    loop {
        let snapshot = {
            let signals = signals
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            signals.clone()
        };
        if snapshot.done || Instant::now() >= deadline {
            return snapshot;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn should_auto_recover(signals: &StartupSignals, failed_command: &str) -> bool {
    signals.done
        && signals.startup_failed
        && signals
            .failed_packages
            .iter()
            .any(|package| is_third_party_package(package))
        && !command_sets_dsh_home(failed_command)
        && command_targets_web_profile(failed_command)
}

fn error_page_script(
    message: &str,
    notice: Option<&str>,
    recovery: Option<&RecoveryUiText>,
) -> String {
    let mut script = String::from("(() => {\n");
    script.push_str(&format!(
        "window.__DSH_LITE_THEME_SETTING__ = {};\n",
        js_string(&theme_setting())
    ));
    script.push_str(PAGE_THEME_SCRIPT);
    script.push_str("document.body.style.cssText = 'display:block;margin:0;background:var(--dsh-lite-bg);color:var(--dsh-lite-fg);';\n");
    script.push_str("document.body.innerHTML = '';\n");
    script.push_str("const wrap = document.createElement('div');\n");
    script.push_str("wrap.style.cssText = 'box-sizing:border-box;min-height:100vh;padding:24px;background:var(--dsh-lite-bg);color:var(--dsh-lite-fg);';\n");
    if let Some(notice) = notice {
        script.push_str(&format!(
            "const notice = document.createElement('p'); notice.style.cssText = 'max-width:900px;margin:0 0 14px;padding:10px 12px;border-left:3px solid var(--dsh-lite-notice-border);background:var(--dsh-lite-notice-bg);color:var(--dsh-lite-notice-fg);font:13px system-ui,sans-serif;line-height:1.5;white-space:pre-wrap;'; notice.textContent = {}; wrap.appendChild(notice);\n",
            js_string(notice)
        ));
    }
    script.push_str(&format!(
        "const pre = document.createElement('pre'); pre.style.cssText = 'white-space:pre-wrap;margin:0 0 16px;font:14px monospace;'; pre.textContent = {}; wrap.appendChild(pre);\n",
        js_string(message)
    ));
    if let Some(recovery) = recovery {
        script.push_str(&format!(
            "const note = document.createElement('p'); note.style.cssText = 'max-width:900px;margin:0 0 12px;color:var(--dsh-lite-note);font:14px system-ui,sans-serif;line-height:1.5;white-space:pre-wrap;'; note.textContent = {}; wrap.appendChild(note);\n",
            js_string(&recovery.note)
        ));
        script.push_str(&format!(
            "const btn = document.createElement('button'); btn.id = 'dsh-lite-recover'; btn.type = 'button'; btn.textContent = {}; btn.style.cssText = 'padding:8px 14px;border:1px solid var(--dsh-lite-control-border);border-radius:8px;background:var(--dsh-lite-button-bg);color:var(--dsh-lite-button-fg);font:14px system-ui,sans-serif;cursor:pointer;'; wrap.appendChild(btn);\n",
            js_string(&recovery.button)
        ));
        script.push_str("const status = document.createElement('div'); status.id = 'dsh-lite-recover-status'; status.style.cssText = 'margin-top:10px;color:var(--dsh-lite-note);font:13px system-ui,sans-serif;white-space:pre-wrap;'; wrap.appendChild(status);\n");
        script.push_str(&format!(
            "btn.addEventListener('click', () => {{ const invoke = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke; if (!invoke) {{ status.textContent = {}; return; }} btn.disabled = true; status.textContent = {}; invoke('lite_recover_profile').catch((error) => {{ btn.disabled = false; status.textContent = {} + error; }}); }});\n",
            js_string(&recovery.unavailable),
            js_string(&recovery.starting),
            js_string(&recovery.failed_prefix)
        ));
    }
    script.push_str("document.body.appendChild(wrap);\n})();");
    script
}

fn show_error(app: &AppHandle, message: &str) {
    show_error_with_recovery(app, message, false);
}

fn show_error_with_recovery(app: &AppHandle, message: &str, detected_plugin_failure: bool) {
    eprintln!("dsh-lite: {}", redact_tokens(message));
    let target = app.get_webview_window("main").or_else(|| app.get_webview_window("splash"));
    let Some(window) = target else {
        return;
    };
    let recovery_enabled = SHELL_FIRST_MODE.load(Ordering::SeqCst)
        && !command_sets_dsh_home(&base_launch_command())
        && is_local_app_window(&window)
        && web_profile_dir().is_some();
    let recovery_ui = if recovery_enabled {
        Some(recovery_ui_text(detected_plugin_failure))
    } else {
        None
    };
    let notice = recovery_notice();
    let script = error_page_script(message, notice.as_deref(), recovery_ui.as_ref());
    let _ = window.eval(script);
    let _ = window.show();
    let _ = window.set_focus();
}

fn append_status(app: &AppHandle, status: &Arc<Mutex<VecDeque<String>>>, line: &str) {
    let cleaned = redact_tokens(line.trim_end());
    if cleaned.is_empty() {
        return;
    }
    let text = {
        let mut buffer = status.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if buffer.len() >= 8 {
            buffer.pop_front();
        }
        buffer.push_back(cleaned);
        buffer.iter().cloned().collect::<Vec<_>>().join("\n")
    };
    if let Some(window) = app.get_webview_window("splash") {
        let script = format!(
            "(() => {{ const el = document.getElementById('status'); if (el) el.textContent = {}; }})();",
            serde_json::to_string(&text).unwrap_or_else(|_| "\"\"".to_string())
        );
        let _ = window.eval(script);
    }
}

fn stop_child(app: &AppHandle) {
    clear_share_state(app);
    let state = app.state::<ChildState>();
    let mut guard = state
        .child
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(mut child) = guard.take() else { return };

    #[cfg(unix)]
    {
        let pid = child.id() as i32;
        unsafe {
            libc::kill(-pid, libc::SIGTERM);
        }
        // Wait for the whole process group (shell -> dsh -> tool children) to
        // drain before the Tauri process exits; a detached reaper thread would
        // die with the app and leave the harness orphaned.
        for _ in 0..50 {
            let group_alive = unsafe { libc::kill(-pid, 0) } == 0;
            if !group_alive {
                break;
            }
            let _ = child.try_wait();
            std::thread::sleep(Duration::from_millis(100));
        }
        if unsafe { libc::kill(-pid, 0) } == 0 {
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
        let _ = child.wait();
    }
    #[cfg(not(unix))]
    {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn config_path() -> PathBuf {
    let base = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var("HOME").ok().map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("dsh-lite").join("config.json")
}

fn env_command() -> Option<String> {
    std::env::var("DSH_LITE_COMMAND")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn file_config() -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(config_path()).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    if value.is_object() { Some(value) } else { None }
}

fn file_command() -> Option<String> {
    file_config()?
        .get("command")
        .and_then(|value| value.as_str())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn file_proxy() -> Option<String> {
    file_config()?
        .get("proxy")
        .and_then(|value| value.as_str())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn configured_command() -> Option<String> {
    env_command().or_else(file_command).map(|command| {
        if command.trim() == LEGACY_DEFAULT_COMMAND.trim() {
            DEFAULT_COMMAND.to_string()
        } else {
            command
        }
    })
}

fn base_launch_command() -> String {
    configured_command().unwrap_or_else(|| DEFAULT_COMMAND.to_string())
}

fn command_sets_dsh_home(command: &str) -> bool {
    command.contains("DSH_HOME=")
}

fn command_targets_web_profile(command: &str) -> bool {
    let mut saw_dsh = false;
    let mut expects_profile = false;
    for raw in command.split_whitespace() {
        let token = raw.trim_matches(|character: char| {
            matches!(
                character,
                '\'' | '"' | ';' | '&' | '|' | '(' | ')' | '{' | '}' | ','
            )
        });
        if token.is_empty() {
            continue;
        }
        if expects_profile {
            if token == "web" {
                return true;
            }
            expects_profile = false;
        }
        if token == "--profile" {
            expects_profile = true;
            continue;
        }
        if let Some(value) = token.strip_prefix("--profile=") {
            if value == "web" {
                return true;
            }
            continue;
        }
        if token.contains("dsh") {
            saw_dsh = true;
        }
        if saw_dsh && token == "web" {
            return true;
        }
    }
    false
}

fn dsh_home_from_env() -> Option<PathBuf> {
    if let Ok(value) = std::env::var("DSH_HOME") {
        let value = value.trim();
        if !value.is_empty() {
            return Some(PathBuf::from(value));
        }
    }
    let home = if cfg!(windows) {
        std::env::var_os("USERPROFILE")
    } else {
        std::env::var_os("HOME")
    }?;
    Some(PathBuf::from(home).join(".dsh"))
}

fn web_profile_dir() -> Option<PathBuf> {
    Some(dsh_home_from_env()?.join("profiles").join("web"))
}

fn is_third_party_package(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty() && !name.starts_with("@deepseek-ai/")
}

#[derive(Debug)]
struct ProfileRecoveryPlan {
    manifest: Option<serde_json::Value>,
    bundles_match_default: bool,
    extra_bundles: Vec<String>,
    patch_exists: bool,
    needs_recovery: bool,
}

#[derive(Debug)]
struct RecoveryOutcome {
    backup: Option<PathBuf>,
    home_backup: Option<PathBuf>,
    bundles_changed: bool,
    removed_bundles: Vec<String>,
}

fn profile_bundles(manifest: &serde_json::Value) -> Result<Vec<String>, String> {
    let Some(dsh) = manifest.get("dsh") else {
        return Ok(Vec::new());
    };
    let Some(dsh) = dsh.as_object() else {
        return Err("profile manifest \"dsh\" must be an object".to_string());
    };
    let Some(profile) = dsh.get("profile") else {
        return Ok(Vec::new());
    };
    let Some(profile) = profile.as_object() else {
        return Err("profile manifest \"dsh.profile\" must be an object".to_string());
    };
    let Some(bundles) = profile.get("bundles") else {
        return Ok(Vec::new());
    };
    let Some(items) = bundles.as_array() else {
        return Err("profile manifest \"dsh.profile.bundles\" must be an array".to_string());
    };
    let mut result = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let Some(name) = item.as_str() else {
            return Err(format!(
                "profile manifest \"dsh.profile.bundles[{index}]\" must be a string"
            ));
        };
        result.push(name.to_string());
    }
    Ok(result)
}

fn patch_has_meaningful_content(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return true;
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let mut meaningful = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    match meaningful.next() {
        None => false,
        Some("[]") if meaningful.next().is_none() => false,
        Some(_) => true,
    }
}

fn inspect_profile(profile_dir: &Path) -> Result<ProfileRecoveryPlan, String> {
    let manifest_path = profile_dir.join("package.json");
    let manifest_exists = std::fs::symlink_metadata(&manifest_path).is_ok();
    let (manifest, bundles) = if manifest_exists {
        let text = std::fs::read_to_string(&manifest_path)
            .map_err(|error| format!("cannot read {}: {error}", manifest_path.display()))?;
        let value: serde_json::Value = serde_json::from_str(&text)
            .map_err(|error| format!("{} is not valid JSON: {error}", manifest_path.display()))?;
        if !value.is_object() {
            return Err(format!(
                "{} must contain a JSON object",
                manifest_path.display()
            ));
        }
        let bundles = profile_bundles(&value)
            .map_err(|error| format!("{}: {error}", manifest_path.display()))?;
        (Some(value), bundles)
    } else {
        (None, Vec::new())
    };
    let bundles_match_default = manifest.is_none()
        || (bundles.len() == DEFAULT_WEB_PROFILE_BUNDLES.len()
            && bundles
                .iter()
                .zip(DEFAULT_WEB_PROFILE_BUNDLES.iter())
                .all(|(current, expected)| current == expected));
    let mut extra_bundles = Vec::new();
    for name in &bundles {
        if !DEFAULT_WEB_PROFILE_BUNDLES.contains(&name.as_str()) && !extra_bundles.contains(name) {
            extra_bundles.push(name.clone());
        }
    }
    let patch_path = profile_dir.join(PROFILE_PATCH_FILENAME);
    let patch_exists = std::fs::symlink_metadata(&patch_path).is_ok();
    let patch_has_content = patch_exists && patch_has_meaningful_content(&patch_path);
    Ok(ProfileRecoveryPlan {
        manifest,
        bundles_match_default,
        extra_bundles,
        patch_exists,
        needs_recovery: !bundles_match_default || patch_has_content,
    })
}

fn set_default_web_bundles(manifest: &mut serde_json::Value) -> Result<(), String> {
    let root = manifest
        .as_object_mut()
        .ok_or_else(|| "profile package.json must be a JSON object".to_string())?;
    let dsh = root
        .entry("dsh".to_string())
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    let dsh = dsh
        .as_object_mut()
        .ok_or_else(|| "profile package.json \"dsh\" must be an object".to_string())?;
    let profile = dsh
        .entry("profile".to_string())
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    let profile = profile
        .as_object_mut()
        .ok_or_else(|| "profile package.json \"dsh.profile\" must be an object".to_string())?;
    let bundles = DEFAULT_WEB_PROFILE_BUNDLES
        .iter()
        .map(|name| serde_json::Value::String((*name).to_string()))
        .collect();
    profile.insert("bundles".to_string(), serde_json::Value::Array(bundles));
    Ok(())
}

fn write_manifest_atomic(path: &Path, value: &serde_json::Value) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("cannot determine the directory of {}", path.display()))?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)
        .map_err(|error| format!("cannot create a temporary profile manifest: {error}"))?;
    let mut data = serde_json::to_vec_pretty(value)
        .map_err(|error| format!("cannot serialize the profile manifest: {error}"))?;
    data.push(b'\n');
    temp.write_all(&data)
        .map_err(|error| format!("cannot write the temporary profile manifest: {error}"))?;
    if let Ok(metadata) = std::fs::metadata(path) {
        let _ = temp.as_file().set_permissions(metadata.permissions());
    }
    temp.persist(path).map_err(|error| {
        format!(
            "cannot replace the profile manifest {}: {}",
            path.display(),
            error.error
        )
    })?;
    Ok(())
}

fn backup_patch_in_dir(directory: &Path) -> Result<PathBuf, String> {
    let patch_path = directory.join(PROFILE_PATCH_FILENAME);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let base = format!("{PROFILE_PATCH_FILENAME}.bak-{stamp}");
    let mut backup = directory.join(&base);
    let mut ordinal = 0;
    while backup.exists() {
        ordinal += 1;
        backup = directory.join(format!("{base}-{ordinal}"));
    }
    std::fs::rename(&patch_path, &backup)
        .map_err(|error| format!("cannot back up {}: {error}", patch_path.display()))?;
    Ok(backup)
}

fn recover_profile_dir(profile_dir: &Path) -> Result<RecoveryOutcome, String> {
    let plan = inspect_profile(profile_dir)?;
    let backup = if plan.patch_exists {
        Some(backup_patch_in_dir(profile_dir)?)
    } else {
        None
    };
    let mut bundles_changed = false;
    if let Some(mut manifest) = plan.manifest {
        if !plan.bundles_match_default {
            set_default_web_bundles(&mut manifest)?;
            write_manifest_atomic(&profile_dir.join("package.json"), &manifest)?;
            bundles_changed = true;
        }
    }
    Ok(RecoveryOutcome {
        backup,
        home_backup: None,
        bundles_changed,
        removed_bundles: plan.extra_bundles,
    })
}

fn recover_web_profile() -> Result<RecoveryOutcome, String> {
    let profile_dir =
        web_profile_dir().ok_or_else(|| "cannot resolve DSH_HOME".to_string())?;
    let mut outcome = recover_profile_dir(&profile_dir)?;
    if let Some(home) = dsh_home_from_env() {
        outcome.home_backup = backup_home_patch(&home)?;
    }
    Ok(outcome)
}

fn backup_home_patch(home: &Path) -> Result<Option<PathBuf>, String> {
    let patch = home.join(PROFILE_PATCH_FILENAME);
    if std::fs::symlink_metadata(&patch).is_err() {
        return Ok(None);
    }
    backup_patch_in_dir(home).map(Some)
}

fn web_profile_has_recovery_work() -> bool {
    web_profile_dir()
        .and_then(|profile_dir| inspect_profile(&profile_dir).ok())
        .map(|plan| plan.needs_recovery)
        .unwrap_or(false)
}

fn home_patch_has_recovery_work() -> bool {
    dsh_home_from_env()
        .map(|home| home.join(PROFILE_PATCH_FILENAME))
        .map(|patch| {
            std::fs::symlink_metadata(&patch).is_ok() && patch_has_meaningful_content(&patch)
        })
        .unwrap_or(false)
}

fn recovery_has_work() -> bool {
    home_patch_has_recovery_work() || web_profile_has_recovery_work()
}

fn set_recovery_notice(notice: Option<String>) {
    *RECOVERY_NOTICE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = notice;
}

fn recovery_notice() -> Option<String> {
    RECOVERY_NOTICE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

fn recovery_outcome_text(outcome: &RecoveryOutcome, automatic: bool) -> String {
    let chinese = effective_language() == "zh";
    let mut parts = Vec::new();
    if automatic {
        parts.push(if chinese {
            "检测到第三方插件启动失败，已自动进入安全模式。".to_string()
        } else {
            "A third-party plugin failed during startup; safe mode was started automatically."
                .to_string()
        });
    } else {
        parts.push(if chinese {
            "已以安全模式重启。".to_string()
        } else {
            "Restarted in safe mode.".to_string()
        });
    }
    if !outcome.removed_bundles.is_empty() {
        let mut listed = outcome
            .removed_bundles
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join("、");
        if outcome.removed_bundles.len() > 3 {
            listed.push_str(if chinese { " 等" } else { ", …" });
        }
        parts.push(if chinese {
            format!("web profile 的额外插件已禁用：{listed}。")
        } else {
            format!("Extra web-profile plugins were disabled: {listed}.")
        });
    } else if outcome.bundles_changed {
        parts.push(if chinese {
            "web profile 的插件列表已恢复为 DSH 默认设置。".to_string()
        } else {
            "The web profile's bundle list was restored to DSH's default.".to_string()
        });
    }
    if let Some(backup) = &outcome.backup {
        let name = backup
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("cordis.patch.yml.bak");
        parts.push(if chinese {
            format!("原 profile patch 已备份为 {name}。")
        } else {
            format!("The previous profile patch was backed up as {name}.")
        });
    }
    if let Some(backup) = &outcome.home_backup {
        let name = backup
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("cordis.patch.yml.bak");
        parts.push(if chinese {
            format!("原 DSH home 级 patch 已备份为 {name} 并移除。")
        } else {
            format!("The previous DSH home-level patch was backed up as {name} and removed.")
        });
    }
    if !outcome.bundles_changed && outcome.backup.is_none() && outcome.home_backup.is_none() {
        parts.push(if chinese {
            "web profile 与 DSH home 没有需要清理的额外插件或 patch。".to_string()
        } else {
            "The web profile and DSH home had no extra plugins or patch to reset.".to_string()
        });
    }
    parts.push(if chinese {
        "启动后可在 DSH 的 Plugins 页面重新启用或更新插件。".to_string()
    } else {
        "After startup, re-enable or update plugins from DSH's Plugins page.".to_string()
    });
    parts.join(" ")
}

fn recovery_notification_title(automatic: bool) -> String {
    let chinese = effective_language() == "zh";
    match (automatic, chinese) {
        (true, true) => "DSH Lite 已自动进入安全模式".to_string(),
        (true, false) => "DSH Lite started in safe mode automatically".to_string(),
        (false, true) => "DSH Lite 已进入安全模式".to_string(),
        (false, false) => "DSH Lite started in safe mode".to_string(),
    }
}

#[derive(Debug)]
struct RecoveryUiText {
    note: String,
    button: String,
    starting: String,
    failed_prefix: String,
    unavailable: String,
}

fn recovery_ui_text(detected_plugin_failure: bool) -> RecoveryUiText {
    let chinese = effective_language() == "zh";
    let note = match (chinese, detected_plugin_failure) {
        (true, true) => "DSH 启动时报告了插件或 profile 配置问题。安全模式会重置 web profile 的插件列表、禁用额外插件（保留已安装包），并把 profile 级与 DSH home 级的当前 patch 备份后移除。启动后可在 DSH 的 Plugins 页面重新启用或更新插件。",
        (true, false) => "如果启动失败与插件或 DSH profile 配置有关，可以用安全模式重启：重置 web profile 的插件列表、禁用额外插件（保留已安装包），并把 profile 级与 DSH home 级的当前 patch 备份后移除。启动后可在 DSH 的 Plugins 页面重新启用或更新插件。",
        (false, true) => "DSH reported a plugin or profile configuration problem during startup. Safe mode restores the web profile's default bundle list, disables extra plugins (keeping installed packages), and backs up and removes the current profile-level and DSH home-level patches. After startup, re-enable or update plugins from DSH's Plugins page.",
        (false, false) => "If a plugin or DSH profile configuration is preventing startup, restart in safe mode: it restores the web profile's default bundle list, disables extra plugins (keeping installed packages), and backs up and removes the current profile-level and DSH home-level patches. After startup, re-enable or update plugins from DSH's Plugins page.",
    };
    RecoveryUiText {
        note: note.to_string(),
        button: if chinese {
            "禁用额外插件、备份并移除 profile/home patch 并重启".to_string()
        } else {
            "Disable extra plugins, back up and remove profile/home patches, and restart".to_string()
        },
        starting: if chinese {
            "正在进入安全模式…".to_string()
        } else {
            "Restarting in safe mode…".to_string()
        },
        failed_prefix: if chinese {
            "安全模式恢复失败：".to_string()
        } else {
            "Safe-mode recovery failed: ".to_string()
        },
        unavailable: if chinese {
            "无法调用应用接口。".to_string()
        } else {
            "The application API is unavailable.".to_string()
        },
    }
}

fn write_config_document(
    document: serde_json::Map<String, serde_json::Value>,
) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    let mut text = serde_json::to_string_pretty(&serde_json::Value::Object(document))
        .map_err(|error| error.to_string())?;
    text.push('\n');
    std::fs::write(&path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn existing_config_document() -> serde_json::Map<String, serde_json::Value> {
    match file_config() {
        Some(serde_json::Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    }
}

#[tauri::command]
fn lite_get_settings(app: AppHandle) -> SettingsInfo {
    let env_override = env_command().is_some();
    let source = if env_override {
        "env"
    } else if file_command().is_some() {
        "config"
    } else {
        "default"
    };
    SettingsInfo {
        command: configured_command().unwrap_or_else(|| DEFAULT_COMMAND.to_string()),
        proxy: file_proxy().unwrap_or_default(),
        web_notifications: web_notifications_enabled(),
        notification_permission: notification_permission(&app),
        language: language_setting(),
        theme: theme_setting(),
        effective_language: effective_language(),
        source: source.to_string(),
        config_path: config_path().display().to_string(),
        default_command: DEFAULT_COMMAND.to_string(),
        env_override,
    }
}

#[tauri::command]
fn lite_save_settings(
    app: AppHandle,
    command: String,
    proxy: String,
    web_notifications: Option<bool>,
    language: Option<String>,
    theme: Option<String>,
) -> Result<(), String> {
    let command = command.trim();
    let proxy = proxy.trim();
    // Start from the current document so keys owned by other features survive
    // a save from this panel.
    let mut document = existing_config_document();
    if command.is_empty() {
        document.remove("command");
    } else {
        document.insert(
            "command".into(),
            serde_json::Value::String(command.to_string()),
        );
    }
    if proxy.is_empty() {
        document.remove("proxy");
    } else {
        document.insert("proxy".into(), serde_json::Value::String(proxy.to_string()));
    }
    if let Some(enabled) = web_notifications {
        document.insert(
            WEB_NOTIFICATIONS_KEY.into(),
            serde_json::Value::Bool(enabled),
        );
    }
    if let Some(language) = language {
        set_language_in_document(&mut document, &language);
    }
    if let Some(theme) = theme {
        set_theme_in_document(&mut document, &theme);
    }
    write_config_document(document)?;
    refresh_tray_language(&app);
    broadcast_theme(&app);
    Ok(())
}

fn set_language_in_document(
    document: &mut serde_json::Map<String, serde_json::Value>,
    language: &str,
) {
    let language = language.trim();
    if matches!(language, "zh" | "en") {
        document.insert(
            LANGUAGE_KEY.into(),
            serde_json::Value::String(language.to_string()),
        );
    } else {
        document.remove(LANGUAGE_KEY);
    }
}

fn set_theme_in_document(
    document: &mut serde_json::Map<String, serde_json::Value>,
    theme: &str,
) {
    let theme = theme.trim();
    if matches!(theme, "light" | "dark") {
        document.insert(
            THEME_KEY.into(),
            serde_json::Value::String(theme.to_string()),
        );
    } else {
        document.remove(THEME_KEY);
    }
}

fn broadcast_theme(app: &AppHandle) {
    let theme = theme_setting();
    for label in ["main", "splash"] {
        if app.get_webview_window(label).is_some() {
            if let Err(error) = app.emit_to(label, THEME_EVENT, theme.clone()) {
                if verbose_logging() {
                    eprintln!("dsh-lite: cannot send theme to {label}: {error}");
                }
            }
        }
    }
}

#[tauri::command]
fn lite_set_web_notifications(enabled: bool) -> Result<(), String> {
    let mut document = existing_config_document();
    document.insert(
        WEB_NOTIFICATIONS_KEY.into(),
        serde_json::Value::Bool(enabled),
    );
    write_config_document(document)
}

#[tauri::command]
fn lite_set_language(app: AppHandle, language: String) -> Result<(), String> {
    let mut document = existing_config_document();
    set_language_in_document(&mut document, &language);
    write_config_document(document)?;
    refresh_tray_language(&app);
    Ok(())
}

#[tauri::command]
fn lite_set_theme(app: AppHandle, theme: String) -> Result<(), String> {
    let mut document = existing_config_document();
    set_theme_in_document(&mut document, &theme);
    write_config_document(document)?;
    broadcast_theme(&app);
    Ok(())
}

fn image_extension_media_type(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" | "jfif" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

fn detected_image_media_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

fn read_clipboard_image_file(path: &Path) -> Option<(String, String, Vec<u8>)> {
    // Only inspect paths whose names already look like images; a clipboard
    // file list must not turn into arbitrary file reads.
    image_extension_media_type(path)?;
    let metadata = std::fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > CLIPBOARD_IMAGE_MAX_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let media_type = detected_image_media_type(&bytes)?;
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .unwrap_or("image")
        .to_string();
    Some((name, media_type.to_string(), bytes))
}

#[cfg(target_os = "linux")]
fn clipboard_images_from_uri_strings<'a>(
    uris: impl IntoIterator<Item = &'a str>,
) -> Vec<ClipboardImage> {
    use base64::Engine as _;

    let mut images = Vec::new();
    let mut seen = HashSet::new();
    let mut total = 0u64;
    for uri in uris {
        if images.len() >= CLIPBOARD_IMAGE_MAX_COUNT {
            break;
        }
        let Ok(url) = Url::parse(uri) else {
            continue;
        };
        if url.scheme() != "file" {
            continue;
        }
        let Ok(path) = url.to_file_path() else {
            continue;
        };
        if !seen.insert(path.clone()) {
            continue;
        }
        let Some((name, media_type, bytes)) = read_clipboard_image_file(&path) else {
            continue;
        };
        let size = bytes.len() as u64;
        if total.saturating_add(size) > CLIPBOARD_IMAGE_MAX_TOTAL_BYTES {
            continue;
        }
        total += size;
        images.push(ClipboardImage {
            name,
            media_type,
            data: base64::engine::general_purpose::STANDARD.encode(bytes),
        });
    }
    images
}

#[cfg(target_os = "linux")]
fn clipboard_images_from_uris(uris: &[glib::GString]) -> Vec<ClipboardImage> {
    clipboard_images_from_uri_strings(uris.iter().map(|uri| uri.as_str()))
}

#[cfg(target_os = "linux")]
fn clipboard_images_from_selection_data(data: &[u8]) -> Vec<ClipboardImage> {
    let text = String::from_utf8_lossy(data);
    clipboard_images_from_uri_strings(
        text.lines()
            .map(str::trim)
            .filter(|line| line.starts_with("file://")),
    )
}

#[tauri::command]
async fn lite_read_clipboard_images(app: AppHandle) -> Result<Vec<ClipboardImage>, String> {
    #[cfg(target_os = "linux")]
    {
        use base64::Engine as _;

        let (sender, receiver) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
            // Keep a reference to the singleton alive until the request
            // callback runs; WebKitGTK exposes neither clipboard images nor
            // file-manager file lists as paste files, so the shell reads
            // them on the page's behalf.
            let request_keep = clipboard.clone();
            clipboard.request_uris(move |clipboard, uris| {
                let _keep = &request_keep;
                let images = clipboard_images_from_uris(uris);
                if !images.is_empty() {
                    let _ = sender.send(Ok(images));
                    return;
                }
                for target in [
                    "x-special/gnome-copied-files",
                    "x-special/nautilus-clipboard",
                ] {
                    let atom = gtk::gdk::Atom::intern(target);
                    let Some(selection) = clipboard.wait_for_contents(&atom) else {
                        continue;
                    };
                    let images = clipboard_images_from_selection_data(&selection.data());
                    if !images.is_empty() {
                        let _ = sender.send(Ok(images));
                        return;
                    }
                }
                let image_keep = clipboard.clone();
                let image_sender = sender.clone();
                clipboard.request_image(move |_clipboard, pixbuf| {
                    let _keep = &image_keep;
                    let result = match pixbuf {
                        Some(pixbuf) => pixbuf.save_to_bufferv("png", &[]).map(|bytes| {
                            vec![ClipboardImage {
                                name: "clipboard.png".to_string(),
                                media_type: "image/png".to_string(),
                                data: base64::engine::general_purpose::STANDARD.encode(bytes),
                            }]
                        }),
                        None => Ok(Vec::new()),
                    }
                    .map_err(|error| format!("cannot encode clipboard image: {error}"));
                    let _ = image_sender.send(result);
                });
            });
        })
        .map_err(|error| format!("cannot access the main thread: {error}"))?;
        receiver
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "timed out while reading the system clipboard".to_string())?
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
        Err("clipboard image paste is only implemented on Linux".to_string())
    }
}

#[tauri::command]
fn lite_get_lan_share(app: AppHandle) -> LanShareInfo {
    build_lan_share_info(&app)
}

#[tauri::command]
fn lite_set_lan_share(app: AppHandle, enabled: bool) -> Result<LanShareInfo, String> {
    let mut lan_ip = None;
    if enabled {
        let ip = primary_lan_ipv4()
            .ok_or_else(|| "no usable LAN IPv4 address was found".to_string())?;
        lan_ip = Some(ip.to_string());
        if SHELL_FIRST_MODE.load(Ordering::SeqCst) {
            let command = configured_command().unwrap_or_else(|| DEFAULT_COMMAND.to_string());
            if !command_accepts_web_args(&command) {
                return Err(format!(
                    "the launch command must accept ${WEB_ARGS_ENV} or be a simple command line"
                ));
            }
        }
    }
    let mut document = existing_config_document();
    set_lan_share_in_document(&mut document, enabled, lan_ip.as_deref());
    write_config_document(document)?;
    Ok(build_lan_share_info(&app))
}

#[tauri::command]
fn lite_get_update_state(app: AppHandle) -> UpdateInfo {
    update_info_snapshot(&app)
}

#[tauri::command]
fn lite_check_update(app: AppHandle) -> Result<(), String> {
    spawn_update_task(&app, UpdateTask::Check)
}

#[tauri::command]
fn lite_download_update(app: AppHandle) -> Result<(), String> {
    spawn_update_task(&app, UpdateTask::Download)
}

#[tauri::command]
fn lite_install_update(app: AppHandle) -> Result<(), String> {
    spawn_update_task(&app, UpdateTask::Install)
}

#[tauri::command]
fn lite_notify(
    app: AppHandle,
    title: Option<String>,
    body: String,
    session_id: Option<String>,
) -> Result<(), String> {
    if !web_notifications_enabled() {
        return Ok(());
    }
    if matches!(
        app.notification().permission_state(),
        Ok(PermissionState::Denied)
    ) {
        return Err(
            "system notifications are denied; re-enable them in system settings".to_string(),
        );
    }
    let title = title.unwrap_or_else(|| "DeepSeek Harness".to_string());
    show_notification_now(&app, &title, &body, session_id.as_deref())
}

#[tauri::command]
fn lite_reveal_last_download(app: AppHandle) -> Result<(), String> {
    let last = {
        let state = app.state::<DownloadState>();
        let guard = state
            .last
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.clone()
    };
    let Some(path) = last else {
        return Err("no completed download yet".to_string());
    };
    let folder = if path.is_dir() {
        path.clone()
    } else {
        path.parent().map(Path::to_path_buf).unwrap_or(path)
    };
    if !folder.exists() {
        return Err(format!("folder no longer exists: {}", folder.display()));
    }
    open::that(&folder).map_err(|error| format!("cannot open {}: {error}", folder.display()))
}

/// Rebuild the shell-first splash and launch the harness. Must run on the main
/// thread, after the previous harness has stopped.
fn rebuild_shell_first(app: &AppHandle, notice: Option<String>) {
    save_main_window_size(app);
    let existing_splash = app.get_webview_window("splash");
    let labels: Vec<String> = app.webview_windows().keys().cloned().collect();
    for label in labels {
        if label == "splash" {
            continue;
        }
        if let Some(window) = app.get_webview_window(&label) {
            let _ = window.destroy();
        }
    }
    if let Some(splash) = existing_splash {
        reset_splash_page(&splash, notice.as_deref());
        if notice.is_some() {
            let _ = splash.set_size(tauri::Size::Logical(tauri::LogicalSize::new(640.0, 520.0)));
        }
        let _ = splash.show();
        let _ = splash.set_focus();
    } else {
        match build_splash_window(app, notice.as_deref()) {
            Ok(splash) => {
                let _ = splash.show();
                let _ = splash.set_focus();
            }
            Err(error) => eprintln!("dsh-lite: cannot create splash window: {error}"),
        }
    }
    let allowed_origin: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let download_dir = default_download_dir(app);
    let _ = std::fs::create_dir_all(&download_dir);
    spawn_harness(app, allowed_origin, download_dir);
}

fn start_web_profile_recovery(app: AppHandle, automatic: bool) -> Result<(), String> {
    if !SHELL_FIRST_MODE.load(Ordering::SeqCst) {
        return Err("safe-mode recovery is only available in shell-first mode".to_string());
    }
    if RECOVERY_IN_PROGRESS
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("a safe-mode recovery is already in progress".to_string());
    }
    RUN_GENERATION.fetch_add(1, Ordering::SeqCst);
    let app_for_stop = app.clone();
    std::thread::spawn(move || {
        stop_child(&app_for_stop);
        if QUITTING.load(Ordering::SeqCst) {
            RECOVERY_IN_PROGRESS.store(false, Ordering::SeqCst);
            return;
        }
        match recover_web_profile() {
            Ok(outcome) => {
                let notice = recovery_outcome_text(&outcome, automatic);
                eprintln!("dsh-lite: safe mode: {}", notice);
                set_recovery_notice(Some(notice.clone()));
                if !QUITTING.load(Ordering::SeqCst) {
                    let title = recovery_notification_title(automatic);
                    if let Err(error) =
                        show_notification_now(&app_for_stop, &title, &notice, None)
                    {
                        eprintln!("dsh-lite: recovery notification failed: {error}");
                    }
                }
                let app2 = app_for_stop.clone();
                let notice_for_splash = notice;
                let scheduled = app_for_stop.run_on_main_thread(move || {
                    if QUITTING.load(Ordering::SeqCst) {
                        RECOVERY_IN_PROGRESS.store(false, Ordering::SeqCst);
                        return;
                    }
                    rebuild_shell_first(&app2, Some(notice_for_splash));
                    RECOVERY_IN_PROGRESS.store(false, Ordering::SeqCst);
                });
                if scheduled.is_err() {
                    RECOVERY_IN_PROGRESS.store(false, Ordering::SeqCst);
                }
            }
            Err(error) => {
                set_recovery_notice(None);
                RECOVERY_IN_PROGRESS.store(false, Ordering::SeqCst);
                show_error_with_recovery(
                    &app_for_stop,
                    &format!("Safe-mode recovery failed: {error}"),
                    false,
                );
            }
        }
    });
    Ok(())
}

#[tauri::command]
fn lite_restart_harness(app: AppHandle) -> Result<(), String> {
    if !SHELL_FIRST_MODE.load(Ordering::SeqCst) {
        return Err("restart is only available in shell-first mode".to_string());
    }
    set_recovery_notice(None);
    // Invalidate the old harness readers, stop the old process group, then
    // rebuild splash + harness in-process. Avoid app.restart(): the new
    // process would race the single-instance lock owned by this one.
    RUN_GENERATION.fetch_add(1, Ordering::SeqCst);
    let app_for_stop = app.clone();
    std::thread::spawn(move || {
        stop_child(&app_for_stop);
        let app2 = app_for_stop.clone();
        let _ = app_for_stop.run_on_main_thread(move || {
            if QUITTING.load(Ordering::SeqCst) {
                return;
            }
            rebuild_shell_first(&app2, None);
        });
    });
    Ok(())
}

#[tauri::command]
fn lite_recover_profile(
    app: AppHandle,
    window: tauri::WebviewWindow,
) -> Result<(), String> {
    if !SHELL_FIRST_MODE.load(Ordering::SeqCst) {
        return Err("safe-mode recovery is only available in shell-first mode".to_string());
    }
    if QUITTING.load(Ordering::SeqCst) {
        return Err("the application is quitting".to_string());
    }
    if !is_local_app_window(&window) {
        return Err(
            "safe-mode recovery is only available from the local application window".to_string(),
        );
    }
    if command_sets_dsh_home(&base_launch_command()) {
        return Err(
            "the launch command overrides DSH_HOME; refusing to reset an unknown profile"
                .to_string(),
        );
    }
    if web_profile_dir().is_none() {
        return Err("cannot resolve DSH_HOME".to_string());
    }
    start_web_profile_recovery(app, false)
}

#[tauri::command]
fn lite_quit(app: AppHandle) {
    QUITTING.store(true, Ordering::SeqCst);
    stop_child(&app);
    app.exit(0);
}

fn node_version_at(dir: &Path) -> Option<(u32, u32, u32)> {
    let node = if cfg!(windows) {
        dir.join("node.exe")
    } else {
        dir.join("node")
    };
    if !node.is_file() {
        return None;
    }
    let output = Command::new(&node).arg("--version").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let version = text.trim().strip_prefix('v')?;
    let mut parts = version.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    Some((major, minor, patch))
}

fn scan_bin_dirs(root: &Path, tails: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            continue;
        }
        let mut path = entry.path();
        for tail in tails {
            path.push(tail);
        }
        out.push(path);
    }
}

/// Find a Node.js >= 24.9 binary directory (DSH requires it). The window
/// launches from a desktop session whose PATH may point at an older system
/// Node; prefer a newer toolchain when one exists.
fn find_node24_bin() -> Option<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(value) = std::env::var("DSH_LITE_NODE_BIN") {
        if !value.trim().is_empty() {
            dirs.push(PathBuf::from(value));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let home = PathBuf::from(home);
        scan_bin_dirs(&home.join(".nvm/versions/node"), &["bin"], &mut dirs);
        scan_bin_dirs(
            &home.join(".local/share/fnm/node-versions"),
            &["installation", "bin"],
            &mut dirs,
        );
        scan_bin_dirs(&home.join(".local/share/mise/installs/node"), &["bin"], &mut dirs);
        scan_bin_dirs(&home.join(".asdf/installs/nodejs"), &["bin"], &mut dirs);
        dirs.push(home.join(".volta/bin"));
        dirs.push(home.join(".local/bin"));
        dirs.push(home.join("bin"));
    }
    for path in ["/usr/local/bin", "/usr/bin"] {
        dirs.push(PathBuf::from(path));
    }
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in path_env.split(':') {
            if !dir.is_empty() {
                dirs.push(PathBuf::from(dir));
            }
        }
    }

    let mut seen = HashSet::new();
    let mut best: Option<((u32, u32, u32), PathBuf)> = None;
    for dir in dirs {
        if !seen.insert(dir.clone()) {
            continue;
        }
        let Some(version) = node_version_at(&dir) else {
            continue;
        };
        if version >= (24, 9, 0) && best.as_ref().map_or(true, |(best_version, _)| version > *best_version) {
            best = Some((version, dir));
        }
    }
    best.map(|(_, dir)| dir)
}

fn default_download_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .download_dir()
        .ok()
        .or_else(|| app.path().home_dir().ok().map(|home| home.join("Downloads")))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn reset_splash_page_script(notice: Option<&str>) -> String {
    let notice_json = notice.map(js_string).unwrap_or_else(|| "null".to_string());
    let mut script = String::from("(() => {\n");
    script.push_str(&format!(
        "window.__DSH_LITE_THEME_SETTING__ = {};\n",
        js_string(&theme_setting())
    ));
    script.push_str("if (typeof window.__dshLiteApplyTheme === 'function') window.__dshLiteApplyTheme();\n");
    script.push_str("document.body.style.cssText = '';\n");
    script.push_str("document.body.innerHTML = '';\n");
    script.push_str("const main = document.createElement('main');\n");
    script.push_str("const heading = document.createElement('h1'); heading.textContent = 'DeepSeek Harness'; main.appendChild(heading);\n");
    script.push_str(&format!("const notice = {notice_json};\n"));
    script.push_str("if (typeof notice === 'string' && notice.trim() !== '') { const p = document.createElement('p'); p.id = 'notice'; p.textContent = notice; main.appendChild(p); }\n");
    script.push_str("const status = document.createElement('p'); status.id = 'status'; status.textContent = 'Starting the harness…\\nFirst run may resolve/download DSH via npm (this can take several minutes).'; main.appendChild(status);\n");
    script.push_str("document.body.appendChild(main);\n})();");
    script
}

fn reset_splash_page(window: &tauri::WebviewWindow, notice: Option<&str>) {
    let _ = window.eval(reset_splash_page_script(notice));
}

fn build_splash_window(
    app: &AppHandle,
    notice: Option<&str>,
) -> tauri::Result<tauri::WebviewWindow> {
    let (width, height) = if notice.is_some() {
        (640.0, 520.0)
    } else {
        (560.0, 380.0)
    };
    let mut builder = WebviewWindowBuilder::new(app, "splash", WebviewUrl::App("index.html".into()))
        .title("DeepSeek Harness")
        .inner_size(width, height)
        .min_inner_size(420.0, 260.0)
        .center()
        .visible(false);
    builder = builder.initialization_script(format!(
        "window.__DSH_LITE_THEME_SETTING__ = {};",
        js_string(&theme_setting())
    ));
    if let Some(notice) = notice {
        builder = builder.initialization_script(format!(
            "window.__DSH_LITE_NOTICE__ = {};",
            js_string(notice)
        ));
    }
    builder.initialization_script(SETTINGS_SCRIPT).build()
}

fn main_window_size_limits(app: &AppHandle) -> ((f64, f64), (f64, f64)) {
    let monitor = app
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| {
            app.available_monitors()
                .ok()
                .and_then(|monitors| monitors.into_iter().next())
        });
    let (max_width, max_height) = monitor
        .map(|monitor| {
            let scale = monitor.scale_factor();
            let work = monitor.work_area();
            (
                (work.size.width as f64 / scale - MAIN_WINDOW_DECORATION_MARGIN.0).max(320.0),
                (work.size.height as f64 / scale - MAIN_WINDOW_DECORATION_MARGIN.1).max(240.0),
            )
        })
        .unwrap_or(MAIN_WINDOW_DEFAULT_SIZE);
    let min_width = MAIN_WINDOW_MIN_SIZE.0.min(max_width);
    let min_height = MAIN_WINDOW_MIN_SIZE.1.min(max_height);
    ((min_width, min_height), (max_width, max_height))
}

fn clamp_main_window_size(
    limits: ((f64, f64), (f64, f64)),
    saved: Option<(f64, f64)>,
) -> (f64, f64) {
    let ((min_width, min_height), (max_width, max_height)) = limits;
    let (width, height) = saved.unwrap_or(MAIN_WINDOW_DEFAULT_SIZE);
    (
        width.clamp(min_width, max_width),
        height.clamp(min_height, max_height),
    )
}

fn preferred_main_window_size(app: &AppHandle) -> (f64, f64) {
    let saved = app
        .path()
        .app_config_dir()
        .ok()
        .and_then(|dir| std::fs::read_to_string(dir.join(MAIN_WINDOW_SIZE_FILE)).ok())
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| {
            let width = value.get("width")?.as_f64()?;
            let height = value.get("height")?.as_f64()?;
            (width.is_finite()
                && height.is_finite()
                && width >= 320.0
                && height >= 240.0)
                .then_some((width, height))
        });
    clamp_main_window_size(main_window_size_limits(app), saved)
}

fn window_content_size(window: &tauri::WebviewWindow) -> Option<(u32, u32)> {
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::GtkWindowExt as _;
        if let Ok(gtk_window) = window.gtk_window() {
            let (width, height) = gtk_window.size();
            if width > 0 && height > 0 {
                return Some((width as u32, height as u32));
            }
        }
    }
    let size = window.inner_size().ok()?;
    let scale = window.scale_factor().ok()?;
    let logical = size.to_logical::<f64>(scale);
    (logical.width > 0.0 && logical.height > 0.0)
        .then(|| (logical.width.round() as u32, logical.height.round() as u32))
}

fn save_main_window_size(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if window.is_maximized().unwrap_or(false)
        || window.is_fullscreen().unwrap_or(false)
        || window.is_minimized().unwrap_or(false)
    {
        return;
    }
    let Some((width, height)) = window_content_size(&window) else {
        return;
    };
    let Ok(dir) = app.path().app_config_dir() else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let payload = serde_json::json!({ "width": width, "height": height });
    if let Ok(text) = serde_json::to_vec_pretty(&payload) {
        let _ = std::fs::write(dir.join(MAIN_WINDOW_SIZE_FILE), text);
    }
}

fn build_main_window(
    app: &AppHandle,
    dsh_url: Url,
    allowed_origin: Arc<Mutex<Option<String>>>,
    download_dir: PathBuf,
) -> tauri::Result<tauri::WebviewWindow> {
    if let Ok(mut slot) = allowed_origin.lock() {
        *slot = Some(dsh_url.origin().ascii_serialization());
    }
    let allowed_for_nav = allowed_origin.clone();
    let popup_app = app.clone();
    let download_app = app.clone();
    let ((min_width, min_height), _) = main_window_size_limits(app);
    let (window_width, window_height) = preferred_main_window_size(app);

    WebviewWindowBuilder::new(app, "main", WebviewUrl::External(dsh_url))
        .title("DeepSeek Harness")
        .inner_size(window_width, window_height)
        .min_inner_size(min_width, min_height)
        .center()
        .visible(false)
        .initialization_script(SETTINGS_SCRIPT)
        .on_document_title_changed(|window, title| {
            let title = title.trim();
            if !title.is_empty() {
                let _ = window.set_title(title);
            }
        })
        .on_navigation(move |url| {
            if matches!(url.scheme(), "tauri" | "data" | "about" | "blob")
                || url.host_str() == Some("tauri.localhost")
            {
                return true;
            }
            if let Ok(slot) = allowed_for_nav.lock() {
                if let Some(origin) = slot.as_ref() {
                    if url.origin().ascii_serialization() == *origin {
                        return true;
                    }
                }
            }
            let _ = open::that(url.as_str());
            false
        })
        .on_new_window(move |url, features| {
            // The plain-web DSH account flow preopens an about:blank popup
            // during the sign-in click and then navigates it to the Platform
            // authorization URL. Keep that popup inside a related Tauri window
            // so the page can drive it. Ordinary external target=_blank links
            // go to the system browser.
            if url.scheme() == "about" {
                let label = format!("popup-{}", POPUP_COUNTER.fetch_add(1, Ordering::SeqCst));
                if verbose_logging() {
                    println!("dsh-lite: opening auth popup window {label}");
                }
                let builder = WebviewWindowBuilder::new(
                    &popup_app,
                    label,
                    WebviewUrl::External(url),
                )
                .title("DeepSeek Harness")
                .inner_size(1000.0, 760.0)
                .window_features(features);
                match builder.build() {
                    Ok(window) => NewWindowResponse::Create { window },
                    Err(error) => {
                        eprintln!("dsh-lite: cannot create popup window: {error}");
                        NewWindowResponse::Deny
                    }
                }
            } else {
                if verbose_logging() {
                    println!(
                        "dsh-lite: opening external link in system browser {}",
                        url.origin().ascii_serialization()
                    );
                }
                let _ = open::that(url.as_str());
                NewWindowResponse::<tauri::Wry>::Deny
            }
        })
        .on_download(move |_webview, event| match event {
            DownloadEvent::Requested { url, destination } => {
                let fallback = url
                    .path_segments()
                    .and_then(|mut segments| segments.next_back())
                    .filter(|segment| !segment.is_empty())
                    .map(|segment| segment.to_string());
                let name = destination
                    .file_name()
                    .map(|value| value.to_os_string())
                    .or_else(|| fallback.map(std::ffi::OsString::from))
                    .unwrap_or_else(|| std::ffi::OsString::from("download"));
                let path = unique_download_path(&download_dir, &name);
                if verbose_logging() {
                    println!("dsh-lite: download requested -> {}", path.display());
                }
                *destination = path;
                true
            }
            DownloadEvent::Finished { url, path, success } => {
                if verbose_logging() {
                    println!(
                        "dsh-lite: download finished success={success} url={} path={:?}",
                        url.origin().ascii_serialization(),
                        path
                    );
                }
                if success {
                    if let Some(path) = path.as_ref() {
                        let state = download_app.state::<DownloadState>();
                        let mut slot = state
                            .last
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        *slot = Some(path.clone());
                    }
                }
                let payload = serde_json::json!({
                    "success": success,
                    "path": path.as_ref().map(|value| value.display().to_string()),
                    "name": path
                        .as_ref()
                        .and_then(|value| value.file_name())
                        .and_then(|value| value.to_str()),
                });
                if let Err(error) =
                    download_app.emit_to("main", DOWNLOAD_FINISHED_EVENT, payload)
                {
                    eprintln!("dsh-lite: cannot report download result: {error}");
                }
                true
            }
            _ => true,
        })
        .build()
}

fn spawn_harness(
    app: &AppHandle,
    allowed_origin: Arc<Mutex<Option<String>>>,
    download_dir: PathBuf,
) {
    let configured = base_launch_command();
    let configured_for_recovery = configured.clone();
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
    let node_bin = find_node24_bin();
    let lan_ip = if lan_share_enabled() {
        primary_lan_ipv4()
    } else {
        None
    };
    let web_args = lan_ip
        .map(|ip| format!("--host {ip} --trusted-host {ip}"))
        .unwrap_or_default();
    let apply_lan = !web_args.is_empty() && command_accepts_web_args(&configured);
    let launch_command = if apply_lan && !configured.contains(WEB_ARGS_ENV) {
        format!("{configured} {web_args}")
    } else {
        configured
    };
    let lan_ip_for_share = if apply_lan {
        lan_ip.map(|ip| ip.to_string())
    } else {
        None
    };
    {
        let share = app.state::<ShareState>();
        *share
            .url
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        *share
            .lan_ip
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = lan_ip_for_share;
    }
    let web_args_env = if apply_lan { web_args } else { String::new() };
    // The login shell writes profile warnings (bind, version-manager banners,
    // etc.) before our command runs. Emit a marker before the command so the
    // readers can drop that startup noise while keeping the harness output.
    let wrapped_command = format!(
        "printf {START_MARKER_PRINTF} >&2; printf {START_MARKER_PRINTF}; {launch_command}"
    );

    let mut cmd = Command::new(&shell);
    cmd.arg("-lc").arg(&wrapped_command);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd.env("DSH_LITE_MANAGED_BY_SHELL", "1");
    cmd.env(WEB_ARGS_ENV, web_args_env);
    if let Some(node_bin) = &node_bin {
        cmd.env("DSH_LITE_NODE_BIN", node_bin);
    }
    if let Some(proxy) = file_proxy() {
        for key in ["http_proxy", "https_proxy", "HTTP_PROXY", "HTTPS_PROXY"] {
            cmd.env(key, &proxy);
        }
        cmd.env("NODE_USE_ENV_PROXY", "1");
        cmd.env("NO_PROXY", "127.0.0.1,localhost,::1");
        cmd.env("no_proxy", "127.0.0.1,localhost,::1");
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
        unsafe {
            cmd.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
    }

    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(error) => {
            clear_share_state(app);
            show_error(app, &format!("Failed to start DeepSeek Harness: {error}"));
            return;
        }
    };
    let generation = RUN_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    {
        let state = app.state::<ChildState>();
        *state
            .child
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(child);
    }
    if verbose_logging() {
        println!("dsh-lite: shell-first mode, starting harness");
    }

    let ready = Arc::new(AtomicBool::new(false));
    let last_errors = Arc::new(Mutex::new(VecDeque::<String>::new()));
    let startup_status = Arc::new(Mutex::new(VecDeque::<String>::new()));
    let signals = Arc::new(Mutex::new(StartupSignals {
        done: stderr.is_none(),
        ..StartupSignals::default()
    }));

    if let Some(stderr) = stderr {
        let last = last_errors.clone();
        let status = startup_status.clone();
        let status_handle = app.clone();
        let signals = signals.clone();
        std::thread::spawn(move || {
            let reader = BufReader::new(stderr);
            let mut started = false;
            let mut stale = false;
            let mut pending: VecDeque<String> = VecDeque::new();
            let record = |line: &str| {
                let line = redact_tokens(line.trim_end());
                if line.is_empty() {
                    return;
                }
                if verbose_logging() {
                    eprintln!("dsh: {line}");
                }
                append_status(&status_handle, &status, &line);
                if let Ok(mut buffer) = last.lock() {
                    if buffer.len() >= 20 {
                        buffer.pop_front();
                    }
                    buffer.push_back(line);
                }
            };
            for line in reader.lines() {
                if RUN_GENERATION.load(Ordering::SeqCst) != generation {
                    stale = true;
                    break;
                }
                let Ok(line) = line else { break };
                if !started {
                    if line.trim_end() == START_MARKER {
                        started = true;
                    } else {
                        if pending.len() >= 20 {
                            pending.pop_front();
                        }
                        pending.push_back(line);
                    }
                    continue;
                }
                observe_startup_line(&signals, &line);
                record(&line);
            }
            if !stale && !started {
                // The shell exited before it could run the configured command.
                // Surface the buffered profile output so that failure is not
                // hidden by the startup-noise filter.
                for line in pending {
                    record(&line);
                }
            }
            if let Ok(mut signals) = signals.lock() {
                signals.done = true;
            }
        });
    }

    if let Some(stdout) = stdout {
        let handle = app.clone();
        let allowed = allowed_origin;
        let ready_stdout = ready.clone();
        let last = last_errors.clone();
        let status = startup_status.clone();
        let download_dir = download_dir.clone();
        let signals = signals.clone();
        let failed_command = configured_for_recovery;
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            let mut started = false;
            for line in reader.lines() {
                if RUN_GENERATION.load(Ordering::SeqCst) != generation {
                    return;
                }
                let Ok(line) = line else { break };
                let trimmed = line.trim_end();
                if !started {
                    if trimmed == START_MARKER {
                        started = true;
                    }
                    continue;
                }

                if let Some(rest) = trimmed.strip_prefix("dsh web: ") {
                    let raw = rest.trim();
                    if let Ok(url) = raw.parse::<Url>() {
                        if !ready_stdout.swap(true, Ordering::SeqCst) {
                            if let Ok(mut slot) = allowed.lock() {
                                *slot = Some(url.origin().ascii_serialization());
                            }
                            let share_state = handle.state::<ShareState>();
                            let lan_ip = share_state
                                .lan_ip
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner())
                                .clone();
                            if let Some(lan_ip) = lan_ip {
                                if url.host_str() == Some(lan_ip.as_str()) {
                                    grant_lan_capability(&handle, &lan_ip);
                                    *share_state
                                        .url
                                        .lock()
                                        .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                                        Some(raw.to_string());
                                } else {
                                    // The launch command did not apply the LAN
                                    // arguments; do not advertise a loopback URL.
                                    *share_state
                                        .lan_ip
                                        .lock()
                                        .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                                        None;
                                }
                            }
                            if verbose_logging() {
                                println!("dsh-lite: harness ready at {}", redact_tokens(raw));
                            }
                            let handle2 = handle.clone();
                            let allowed2 = allowed.clone();
                            let dd = download_dir.clone();
                            let _ = handle.run_on_main_thread(move || {
                                // Create the main window with the tokenized URL as
                                // its initial navigation. Do NOT navigate there
                                // from a loaded local splash page: WebKit then
                                // attaches initiator/cross-site markers that DSH's
                                // trust fence rejects, leaving the "Connect to
                                // this Host" paste-token page.
                                match build_main_window(&handle2, url, allowed2, dd) {
                                    Ok(window) => {
                                        set_recovery_notice(None);
                                        let _ = window.show();
                                        let _ = window.set_focus();
                                        if let Some(splash) = handle2.get_webview_window("splash") {
                                            let _ = splash.destroy();
                                        }
                                    }
                                    Err(error) => {
                                        show_error(
                                            &handle2,
                                            &format!("Failed to open harness window: {error}"),
                                        );
                                    }
                                }
                            });
                        }
                    }
                    continue;
                }

                if let Some(json) = trimmed.strip_prefix("dsh-lite-notify: ") {
                    if let Ok(message) = serde_json::from_str::<serde_json::Value>(json) {
                        if message.get("event").and_then(|value| value.as_str()) == Some("notify") {
                            let title = message
                                .get("title")
                                .and_then(|value| value.as_str())
                                .unwrap_or("DeepSeek Harness");
                            let body = message
                                .get("body")
                                .and_then(|value| value.as_str())
                                .unwrap_or("");
                            let session_id = notification_session_id(&message);
                            if let Err(error) =
                                show_notification(&handle, title, body, session_id.as_deref())
                            {
                                eprintln!("dsh-lite: notification failed: {error}");
                            }
                        }
                    }
                    continue;
                }

                let cleaned = redact_tokens(trimmed);
                if !cleaned.is_empty() {
                    if verbose_logging() {
                        println!("dsh: {cleaned}");
                    }
                    append_status(&handle, &status, &cleaned);
                }
            }

            std::thread::sleep(Duration::from_millis(150));
            if QUITTING.load(Ordering::SeqCst) || RUN_GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
            clear_share_state(&handle);
            let mut detected_plugin_failure = false;
            if !ready_stdout.load(Ordering::SeqCst) {
                let signal_state = wait_for_startup_signals(&signals, Duration::from_secs(1));
                detected_plugin_failure = signal_state.startup_failed;
                if !QUITTING.load(Ordering::SeqCst)
                    && should_auto_recover(&signal_state, &failed_command)
                    && recovery_has_work()
                {
                    eprintln!(
                        "dsh-lite: third-party plugin startup failure detected; entering safe mode"
                    );
                    match start_web_profile_recovery(handle.clone(), true) {
                        Ok(()) => return,
                        Err(error) => eprintln!(
                            "dsh-lite: automatic safe-mode recovery could not start: {error}"
                        ),
                    }
                }
            }
            let errors: Vec<String> = last
                .lock()
                .map(|buffer| buffer.iter().cloned().collect())
                .unwrap_or_default();
            let detail = if errors.is_empty() {
                "(no stderr output)".to_string()
            } else {
                errors.join("\n")
            };
            if ready_stdout.load(Ordering::SeqCst) {
                show_error(
                    &handle,
                    &format!("DeepSeek Harness stopped unexpectedly.\n\n{detail}"),
                );
            } else {
                show_error_with_recovery(
                    &handle,
                    &format!("DeepSeek Harness failed to start.\n\n{detail}"),
                    detected_plugin_failure,
                );
            }
        });
    }
}

fn spawn_stdin_control_reader(handle: AppHandle) {
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            let Ok(line) = line else { break };
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Ok(message) = serde_json::from_str::<serde_json::Value>(line) else {
                continue;
            };
            if message.get("event").and_then(|value| value.as_str()) == Some("notify") {
                let title = message
                    .get("title")
                    .and_then(|value| value.as_str())
                    .unwrap_or("DeepSeek Harness");
                let body = message.get("body").and_then(|value| value.as_str()).unwrap_or("");
                let session_id = notification_session_id(&message);
                if let Err(error) =
                    show_notification(&handle, title, body, session_id.as_deref())
                {
                    eprintln!("dsh-lite: notification failed: {error}");
                }
            }
        }
        if !QUITTING.load(Ordering::SeqCst) {
            handle.exit(0);
        }
    });
}

fn tray_labels(language: &str) -> (&'static str, &'static str) {
    if language == "zh" {
        ("显示 / 隐藏窗口", "退出")
    } else {
        ("Show / Hide Window", "Quit")
    }
}

fn refresh_tray_language(app: &AppHandle) {
    let (show_hide_label, quit_label) = tray_labels(&effective_language());
    let state = app.state::<TrayState>();
    let show_hide = state
        .show_hide
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let quit = state
        .quit
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    if let Some(item) = show_hide {
        let _ = item.set_text(show_hide_label);
    }
    if let Some(item) = quit {
        let _ = item.set_text(quit_label);
    }
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let (show_hide_label, quit_label) = tray_labels(&effective_language());
    let show_hide = MenuItem::with_id(app, "show-hide", show_hide_label, true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?;
    {
        let state = app.state::<TrayState>();
        *state
            .show_hide
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(show_hide.clone());
        *state
            .quit
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(quit.clone());
    }
    let menu = MenuBuilder::new(app)
        .item(&show_hide)
        .item(&separator)
        .item(&quit)
        .build()?;

    let icon = app
        .default_window_icon()
        .cloned()
        .unwrap_or_else(|| tauri::image::Image::new_owned(vec![0, 0, 0, 0], 1, 1));

    TrayIconBuilder::with_id("main")
        .icon(icon)
        .tooltip("DeepSeek Harness")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show-hide" => toggle_window(app),
            "quit" => {
                QUITTING.store(true, Ordering::SeqCst);
                stop_child(app);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                focus_window_or_hide(tray.app_handle());
            }
        })
        .build(app)?;

    #[cfg(target_os = "linux")]
    hold_gtk_application(app);

    Ok(())
}

#[cfg(target_os = "linux")]
fn hold_gtk_application(app: &AppHandle) {
    use gio::prelude::ApplicationExtManual;
    use gtk::prelude::GtkWindowExt;

    let Some(win) = primary_window(app) else { return };
    let Ok(gtk_win) = win.gtk_window() else { return };
    let Some(gtk_app) = gtk_win.application() else { return };
    std::mem::forget(ApplicationExtManual::hold(&gtk_app));
}

fn unique_download_path(dir: &Path, name: &std::ffi::OsStr) -> PathBuf {
    let mut candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(name)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("download");
    let extension = Path::new(name)
        .extension()
        .and_then(|value| value.to_str());
    for index in 1..10_000 {
        let file_name = match extension {
            Some(extension) => format!("{stem} ({index}).{extension}"),
            None => format!("{stem} ({index})"),
        };
        candidate = dir.join(file_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(name)
}

fn schedule_selftest_close(handle: AppHandle) {
    if let Ok(ms) = std::env::var("DSH_LITE_SELFTEST_CLOSE_MS") {
        if let Ok(ms) = ms.parse::<u64>() {
            let handle = handle.clone();
            std::thread::spawn(move || {
                for _ in 0..600 {
                    if let Some(window) = handle.get_webview_window("main") {
                        std::thread::sleep(Duration::from_millis(ms));
                        let _ = window.close();
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            });
        }
    }
    if let Ok(ms) = std::env::var("DSH_LITE_SELFTEST_CLOSE_SPLASH_MS") {
        if let Ok(ms) = ms.parse::<u64>() {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(ms));
                if let Some(window) = handle.get_webview_window("splash") {
                    let _ = window.close();
                }
            });
        }
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    glib::set_prgname(Some(APP_ID));
    #[cfg(target_os = "linux")]
    silence_known_glib_noise();
    #[cfg(target_os = "linux")]
    std::thread::spawn(sync_desktop_icons);

    let raw_external_url = std::env::var("DSH_LITE_URL")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| std::env::args().skip(1).find(|value| !value.starts_with('-')));
    SHELL_FIRST_MODE.store(raw_external_url.is_none(), Ordering::SeqCst);

    let builder = tauri::Builder::default()
        .manage(ChildState::default())
        .manage(DownloadState::default())
        .manage(TrayState::default())
        .manage(ShareState::default())
        .manage(UpdateState::default())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_window(app);
        }))
        .plugin(
            // SIZE stays disabled: on Linux/GTK `inner_size()` includes the
            // client-side decorations while `set_size()` sizes the content,
            // so restoring the plugin's saved size grows the window on every
            // launch. `save_main_window_size` persists the logical content
            // size separately and clamps it to the monitor work area.
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .with_denylist(&["splash"])
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            lite_get_settings,
            lite_save_settings,
            lite_restart_harness,
            lite_recover_profile,
            lite_quit,
            lite_notify,
            lite_reveal_last_download,
            lite_set_web_notifications,
            lite_set_language,
            lite_set_theme,
            lite_read_clipboard_images,
            lite_get_lan_share,
            lite_set_lan_share,
            lite_get_update_state,
            lite_check_update,
            lite_download_update,
            lite_install_update,
        ])
        .on_page_load(|_webview, payload| {
            if !verbose_logging() {
                return;
            }
            let mut url = payload.url().clone();
            url.set_query(None);
            url.set_fragment(None);
            println!("dsh-lite: page {:?} {url}", payload.event());
        })
        .setup(move |app| {
            let external_url: Option<Url> = raw_external_url.and_then(|raw| raw.parse().ok());

            let download_dir = default_download_dir(app.handle());
            let _ = std::fs::create_dir_all(&download_dir);
            setup_notification_actions(app.handle());

            let no_tray = std::env::var("DSH_LITE_NO_TRAY")
                .map(|value| matches!(value.as_str(), "1" | "true" | "yes"))
                .unwrap_or(false);

            if let Some(url) = external_url {
                if let Some(lan_ip) = lan_ip_from_url(&url) {
                    grant_lan_capability(app.handle(), &lan_ip);
                    let share = app.state::<ShareState>();
                    *share
                        .lan_ip
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(lan_ip);
                    *share
                        .url
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                        Some(url.to_string());
                }
                let allowed_origin: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
                let window = build_main_window(
                    app.handle(),
                    url,
                    allowed_origin,
                    download_dir,
                )?;
                window.show()?;
                let _ = window.set_focus();

                if !no_tray {
                    match setup_tray(app.handle()) {
                        Ok(()) => TRAY_AVAILABLE.store(true, Ordering::SeqCst),
                        Err(error) => eprintln!(
                            "dsh-lite: tray unavailable, close-to-tray disabled: {error}"
                        ),
                    }
                }
                schedule_selftest_close(app.handle().clone());
                if std::env::var("DSH_LITE_MANAGED_BY_PLUGIN").ok().as_deref() == Some("1") {
                    spawn_stdin_control_reader(app.handle().clone());
                }
            } else {
                let allowed_origin: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
                let splash = build_splash_window(app.handle(), None)?;
                splash.show()?;
                let _ = splash.set_focus();

                if !no_tray {
                    match setup_tray(app.handle()) {
                        Ok(()) => TRAY_AVAILABLE.store(true, Ordering::SeqCst),
                        Err(error) => eprintln!(
                            "dsh-lite: tray unavailable, close-to-tray disabled: {error}"
                        ),
                    }
                }
                schedule_selftest_close(app.handle().clone());
                spawn_harness(app.handle(), allowed_origin, download_dir);
            }

            spawn_auto_update_check(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                match window.label() {
                    "main" => {
                        save_main_window_size(window.app_handle());
                        if TRAY_AVAILABLE.load(Ordering::SeqCst)
                            && !QUITTING.load(Ordering::SeqCst)
                        {
                            api.prevent_close();
                            hide_window(window.app_handle());
                        } else {
                            QUITTING.store(true, Ordering::SeqCst);
                            stop_child(window.app_handle());
                        }
                    }
                    "splash" => {
                        if window.app_handle().get_webview_window("main").is_none() {
                            QUITTING.store(true, Ordering::SeqCst);
                            stop_child(window.app_handle());
                        }
                    }
                    _ => {}
                }
            }
        });

    let app = builder
        .build(tauri::generate_context!())
        .expect("failed to build DSH Lite");
    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            save_main_window_size(app_handle);
            stop_child(app_handle);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write_manifest(profile_dir: &Path, manifest: &serde_json::Value) {
        fs::create_dir_all(profile_dir).unwrap();
        fs::write(
            profile_dir.join("package.json"),
            serde_json::to_vec_pretty(manifest).unwrap(),
        )
        .unwrap();
    }

    fn manifest_with_bundles(bundles: &[&str]) -> serde_json::Value {
        serde_json::json!({
            "name": "dsh-profile-web",
            "private": true,
            "dependencies": {
                "dsh-lite-shell": "file:./packages/dsh-lite-shell",
                "other-plugin": "1.2.3"
            },
            "dsh": {
                "profile": {
                    "bundles": bundles,
                    "patchReload": "live"
                }
            },
            "custom": { "keep": true }
        })
    }

    #[test]
    fn detects_web_profile_commands() {
        for command in [
            DEFAULT_COMMAND,
            LEGACY_DEFAULT_COMMAND,
            "dsh web --port 0 --no-open",
            "dsh --profile web",
            "dsh --profile=web",
            "npx -y @deepseek-ai/dsh@next web --port 0 --no-open",
            "bash -lc 'dsh web'",
        ] {
            assert!(
                command_targets_web_profile(command),
                "expected web target: {command}"
            );
        }
        for command in ["dsh tui", "dsh --profile tui", "echo web", "dsh", ""] {
            assert!(
                !command_targets_web_profile(command),
                "unexpected web target: {command}"
            );
        }
    }

    #[test]
    fn detects_dsh_home_override() {
        assert!(command_sets_dsh_home("DSH_HOME=/tmp/other dsh web"));
        assert!(command_sets_dsh_home(
            "export DSH_HOME=/tmp/other; dsh web"
        ));
        assert!(!command_sets_dsh_home(DEFAULT_COMMAND));
    }

    #[test]
    fn collects_failed_startup_packages() {
        let signals = Arc::new(Mutex::new(StartupSignals::default()));
        observe_startup_line(
            &signals,
            "dsh: startup failed: 1 required plugin did not activate",
        );
        observe_startup_line(&signals, "  webserver (required)");
        observe_startup_line(&signals, "    Package: dsh-lite-shell");
        observe_startup_line(
            &signals,
            "    Package: @deepseek-ai/dsh-credentials-local",
        );
        observe_startup_line(&signals, "    Package: dsh-lite-shell");
        let snapshot = signals
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        assert!(snapshot.startup_failed);
        assert_eq!(
            snapshot.failed_packages,
            vec![
                "dsh-lite-shell".to_string(),
                "@deepseek-ai/dsh-credentials-local".to_string()
            ]
        );
    }

    #[test]
    fn auto_recovery_requires_a_third_party_failed_package() {
        let mut signals = StartupSignals {
            done: true,
            startup_failed: true,
            failed_packages: vec!["dsh-lite-shell".to_string()],
        };
        assert!(should_auto_recover(&signals, DEFAULT_COMMAND));
        signals.failed_packages = vec!["@deepseek-ai/dsh-credentials-local".to_string()];
        assert!(!should_auto_recover(&signals, DEFAULT_COMMAND));
        signals.failed_packages = vec!["dsh-lite-shell".to_string()];
        signals.done = false;
        assert!(!should_auto_recover(&signals, DEFAULT_COMMAND));
        signals.done = true;
        assert!(!should_auto_recover(&signals, "dsh tui"));
        assert!(!should_auto_recover(
            &signals,
            "DSH_HOME=/tmp/other dsh web"
        ));
        signals.startup_failed = false;
        assert!(!should_auto_recover(&signals, DEFAULT_COMMAND));
    }

    #[test]
    fn recovery_backs_up_patch_and_restores_web_bundles() {
        let temp = tempfile::tempdir().unwrap();
        let profile_dir = temp.path().join("profiles/web");
        let manifest = manifest_with_bundles(&[
            "@deepseek-ai/dsh-base",
            "@deepseek-ai/dsh-web-app",
            "dsh-lite-shell",
        ]);
        write_manifest(&profile_dir, &manifest);
        let patch = "- id: ui-settings-general\n  disabled: true\n";
        fs::write(profile_dir.join(PROFILE_PATCH_FILENAME), patch).unwrap();
        let module_dir = profile_dir.join("node_modules/dsh-lite-shell");
        fs::create_dir_all(&module_dir).unwrap();
        fs::write(module_dir.join("package.json"), "{}").unwrap();

        let plan = inspect_profile(&profile_dir).unwrap();
        assert!(plan.needs_recovery);
        assert!(!plan.bundles_match_default);
        assert_eq!(plan.extra_bundles, vec!["dsh-lite-shell".to_string()]);

        let outcome = recover_profile_dir(&profile_dir).unwrap();
        assert!(outcome.bundles_changed);
        assert_eq!(outcome.removed_bundles, vec!["dsh-lite-shell".to_string()]);
        let backup = outcome.backup.expect("profile patch backup");
        assert!(backup
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("cordis.patch.yml.bak-")));
        assert_eq!(fs::read_to_string(&backup).unwrap(), patch);
        assert!(!profile_dir.join(PROFILE_PATCH_FILENAME).exists());
        assert!(module_dir.join("package.json").is_file());

        let updated: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(profile_dir.join("package.json")).unwrap(),
        )
        .unwrap();
        let bundles = updated
            .pointer("/dsh/profile/bundles")
            .and_then(|value| value.as_array())
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(bundles, DEFAULT_WEB_PROFILE_BUNDLES.to_vec());
        assert_eq!(
            updated
                .pointer("/dependencies/dsh-lite-shell")
                .and_then(|value| value.as_str()),
            Some("file:./packages/dsh-lite-shell")
        );
        assert_eq!(
            updated
                .pointer("/dependencies/other-plugin")
                .and_then(|value| value.as_str()),
            Some("1.2.3")
        );
        assert_eq!(
            updated
                .pointer("/dsh/profile/patchReload")
                .and_then(|value| value.as_str()),
            Some("live")
        );
        assert_eq!(
            updated
                .pointer("/custom/keep")
                .and_then(|value| value.as_bool()),
            Some(true)
        );

        let plan = inspect_profile(&profile_dir).unwrap();
        assert!(!plan.needs_recovery);
        assert!(plan.bundles_match_default);
        assert!(plan.extra_bundles.is_empty());
        let again = recover_profile_dir(&profile_dir).unwrap();
        assert!(!again.bundles_changed);
        assert!(again.backup.is_none());
    }

    #[test]
    fn invalid_manifest_does_not_mutate_the_profile() {
        let temp = tempfile::tempdir().unwrap();
        let profile_dir = temp.path().join("profiles/web");
        fs::create_dir_all(&profile_dir).unwrap();
        fs::write(profile_dir.join("package.json"), "{ not json").unwrap();
        fs::write(profile_dir.join(PROFILE_PATCH_FILENAME), "- id: x\n").unwrap();
        assert!(inspect_profile(&profile_dir).is_err());
        assert!(recover_profile_dir(&profile_dir).is_err());
        assert!(profile_dir.join(PROFILE_PATCH_FILENAME).exists());
        assert_eq!(
            fs::read_to_string(profile_dir.join("package.json")).unwrap(),
            "{ not json"
        );
    }

    #[test]
    fn empty_patch_is_not_recovery_work() {
        let temp = tempfile::tempdir().unwrap();
        let profile_dir = temp.path().join("profiles/web");
        let manifest = manifest_with_bundles(&["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app"]);
        write_manifest(&profile_dir, &manifest);
        let patch_path = profile_dir.join(PROFILE_PATCH_FILENAME);
        fs::write(&patch_path, "# comment only\n[]\n").unwrap();
        assert!(!patch_has_meaningful_content(&patch_path));
        let plan = inspect_profile(&profile_dir).unwrap();
        assert!(plan.bundles_match_default);
        assert!(plan.patch_exists);
        assert!(!plan.needs_recovery);
        fs::write(&patch_path, "- id: x\n").unwrap();
        assert!(patch_has_meaningful_content(&patch_path));
        assert!(inspect_profile(&profile_dir).unwrap().needs_recovery);
    }

    #[test]
    fn recovery_error_page_invokes_the_local_command() {
        let ui = RecoveryUiText {
            note: "note".to_string(),
            button: "button".to_string(),
            starting: "starting".to_string(),
            failed_prefix: "failed".to_string(),
            unavailable: "unavailable".to_string(),
        };
        let script = error_page_script("boom", None, Some(&ui));
        assert!(script.contains("dsh-lite-recover"));
        assert!(script.contains("lite_recover_profile"));
        assert!(script.contains("window.__TAURI__"));
        let plain = error_page_script("boom", None, None);
        assert!(!plain.contains("lite_recover_profile"));
    }

    fn check_js(source: &str) {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("script.js");
        fs::write(&path, source).unwrap();
        match std::process::Command::new("node")
            .arg("--check")
            .arg(&path)
            .output()
        {
            Ok(output) => {
                assert!(
                    output.status.success(),
                    "node --check failed: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            Err(_) => {}
        }
    }

    #[test]
    fn recovery_scripts_have_valid_javascript() {
        let ui = RecoveryUiText {
            note: "note".to_string(),
            button: "button".to_string(),
            starting: "starting".to_string(),
            failed_prefix: "failed".to_string(),
            unavailable: "unavailable".to_string(),
        };
        check_js(&error_page_script("boom", Some("notice"), Some(&ui)));
        check_js(&reset_splash_page_script(Some("notice")));
        check_js(&reset_splash_page_script(None));

        let html = include_str!("../../dist/index.html");
        let start = html
            .find("<script>")
            .map(|index| index + "<script>".len())
            .expect("splash inline script start");
        let end = html[start..]
            .find("</script>")
            .map(|index| index + start)
            .expect("splash inline script end");
        check_js(&html[start..end]);
    }

    #[test]
    fn main_window_size_is_clamped_to_the_work_area() {
        let limits = ((800.0, 600.0), (1840.0, 913.0));
        assert_eq!(
            clamp_main_window_size(limits, None),
            MAIN_WINDOW_DEFAULT_SIZE
        );
        assert_eq!(
            clamp_main_window_size(limits, Some((4000.0, 3000.0))),
            (1840.0, 913.0)
        );
        assert_eq!(
            clamp_main_window_size(limits, Some((100.0, 100.0))),
            (800.0, 600.0)
        );

        let small_work_area = ((800.0, 600.0), (1000.0, 700.0));
        assert_eq!(
            clamp_main_window_size(small_work_area, None),
            (1000.0, 700.0)
        );
    }

    #[test]
    fn normalizes_proxy_urls() {
        assert_eq!(
            normalize_proxy_url("127.0.0.1:7890"),
            "http://127.0.0.1:7890"
        );
        assert_eq!(
            normalize_proxy_url("http://127.0.0.1:7890"),
            "http://127.0.0.1:7890"
        );
        assert_eq!(
            normalize_proxy_url("socks5://127.0.0.1:1080"),
            "socks5://127.0.0.1:1080"
        );
    }

    #[test]
    fn lan_capability_keeps_clipboard_and_excludes_recovery() {
        let permissions = shell_permissions();
        assert!(permissions
            .iter()
            .any(|permission| permission == "allow-lite-get-settings"));
        assert!(!permissions
            .iter()
            .any(|permission| permission == RECOVERY_PERMISSION));
        let clipboard_permission = "allow-lite-read-clipboard-images";
        assert!(permissions
            .iter()
            .any(|permission| permission == clipboard_permission));
        let default: serde_json::Value =
            serde_json::from_str(DEFAULT_CAPABILITY_JSON).unwrap();
        assert!(default
            .get("permissions")
            .and_then(|value| value.as_array())
            .unwrap()
            .iter()
            .any(|permission| permission.as_str() == Some(RECOVERY_PERMISSION)));
        assert!(default
            .get("permissions")
            .and_then(|value| value.as_array())
            .unwrap()
            .iter()
            .any(|permission| permission.as_str() == Some(clipboard_permission)));
    }

    #[test]
    fn safe_mode_backs_up_and_removes_home_patch() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let patch = "- id: ui-settings-general\n  disabled: true\n";
        fs::write(home.join(PROFILE_PATCH_FILENAME), patch).unwrap();
        let backup = backup_home_patch(home)
            .unwrap()
            .expect("home patch backup");
        assert!(backup
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("cordis.patch.yml.bak-")));
        assert_eq!(fs::read_to_string(&backup).unwrap(), patch);
        assert!(!home.join(PROFILE_PATCH_FILENAME).exists());
        assert!(backup_home_patch(home).unwrap().is_none());
    }

    #[test]
    fn clipboard_image_files_are_read_only_when_they_look_like_images() {
        let temp = tempfile::tempdir().unwrap();
        let png = temp.path().join("shot.PNG");
        let png_bytes = b"\x89PNG\r\n\x1a\n";
        fs::write(&png, png_bytes).unwrap();
        let (name, media_type, bytes) = read_clipboard_image_file(&png).unwrap();
        assert_eq!(name, "shot.PNG");
        assert_eq!(media_type, "image/png");
        assert_eq!(bytes, png_bytes);

        let fake = temp.path().join("fake.png");
        fs::write(&fake, b"not an image").unwrap();
        assert!(read_clipboard_image_file(&fake).is_none());

        let text = temp.path().join("notes.txt");
        fs::write(&text, png_bytes).unwrap();
        assert!(read_clipboard_image_file(&text).is_none());
    }
}
