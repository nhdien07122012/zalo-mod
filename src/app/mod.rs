//! Lớp ứng dụng (`src/app/`) — quản lý trạng thái GPUI, Tokio runtime,
//! điều phối sự kiện realtime và toàn bộ luồng nghiệp vụ bất đồng bộ.

pub mod call_actions;
pub mod chat_actions;
pub mod events;
pub mod media_actions;
pub mod media_cache;
pub mod social_actions;
pub mod store;
pub mod types;
pub mod updater_actions;
pub mod video_player;

use std::future::Future;
use std::path::Path;
#[cfg(all(target_os = "linux", target_env = "gnu"))]
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, OnceLock};

pub use store::AppStore;
pub use types::*;

static TOKIO_RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
static DISPLAY_INFO: OnceLock<Mutex<DisplayInfo>> = OnceLock::new();
#[cfg(all(target_os = "linux", target_env = "gnu"))]
static LAST_MALLOC_TRIM_SECS: AtomicI64 = AtomicI64::new(0);

/// Tokio multi-thread runtime dùng chung cho mọi lệnh `api::*` / HTTP / SQLite / Call.
pub fn tokio_rt() -> &'static tokio::runtime::Runtime {
    TOKIO_RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .max_blocking_threads(12)
            .thread_keep_alive(std::time::Duration::from_secs(15))
            .enable_all()
            .build()
            .expect("khoi tao tokio runtime that bai")
    })
}

/// Chạy future trên Tokio pool (không bao giờ chặn luồng UI GPUI).
pub fn spawn_bg<F>(fut: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    tokio_rt().spawn(fut)
}

pub fn display_info() -> DisplayInfo {
    DISPLAY_INFO
        .get_or_init(|| Mutex::new(DisplayInfo::default()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

pub fn set_display_info(info: DisplayInfo) {
    if let Ok(mut g) = DISPLAY_INFO
        .get_or_init(|| Mutex::new(DisplayInfo::default()))
        .lock()
    {
        *g = info;
    }
}

/// Trả các trang C-heap đã `free()` (libsqlite3/Mesa/Vulkan) về OS, tối đa 1 lần / `min_interval_secs`.
pub fn trim_c_heap_throttled(min_interval_secs: u64) {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let prev = LAST_MALLOC_TRIM_SECS.load(Ordering::Relaxed);
        if now.saturating_sub(prev) < min_interval_secs as i64 {
            return;
        }
        if LAST_MALLOC_TRIM_SECS
            .compare_exchange(prev, now, Ordering::SeqCst, Ordering::Relaxed)
            .is_ok()
        {
            unsafe {
                extern "C" {
                    fn malloc_trim(pad: usize) -> std::ffi::c_int;
                }
                let _ = malloc_trim(0);
            }
        }
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    let _ = min_interval_secs;
}

pub fn clear_all_app_caches() {
    crate::api::clear_all_caches();
    media_cache::clear_cache();
    trim_c_heap_throttled(1);
}

pub fn copy_to_clipboard(text: &str) -> bool {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        if cb.set_text(text.to_string()).is_ok() {
            return true;
        }
    }
    #[cfg(target_os = "linux")]
    {
        use std::io::Write;
        use std::process::{Command, Stdio};
        for (bin, args) in [
            ("wl-copy", &[][..]),
            ("xclip", &["-selection", "clipboard"][..]),
            ("xsel", &["--clipboard", "--input"][..]),
        ] {
            if let Ok(mut child) = Command::new(bin)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                let owned = text.to_string();
                std::thread::spawn(move || {
                    if let Some(mut stdin) = child.stdin.take() {
                        let _ = stdin.write_all(owned.as_bytes());
                    }
                    let _ = child.wait();
                });
                return true;
            }
        }
    }
    false
}

/// Ghi hình ảnh (`image/png` + RGBA) vào clipboard hệ thống để dán sang ứng dụng khác.
/// Trên Linux ưu tiên `wl-copy --type image/png` (Wayland) / `xclip -t image/png` (X11) vì giữ
/// quyền sở hữu clipboard ngay cả sau khi trả về; fallback `arboard` giữ kết nối sống trong process.
pub fn copy_image_to_clipboard(
    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))] png_bytes: &[u8],
    width: usize,
    height: usize,
    rgba: Vec<u8>,
) -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let on_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let candidates: &[(&str, &[&str])] = if on_wayland {
            &[
                ("wl-copy", &["--type", "image/png"]),
                ("xclip", &["-selection", "clipboard", "-t", "image/png", "-i"]),
            ]
        } else {
            &[
                ("xclip", &["-selection", "clipboard", "-t", "image/png", "-i"]),
                ("wl-copy", &["--type", "image/png"]),
            ]
        };
        for &(bin, args) in candidates {
            if let Ok(mut child) = Command::new(bin)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                let data = png_bytes.to_vec();
                std::thread::spawn(move || {
                    if let Some(mut stdin) = child.stdin.take() {
                        let _ = stdin.write_all(&data);
                    }
                    let _ = child.wait();
                });
                return true;
            }
        }
    }

    static PERSISTENT_CB: std::sync::OnceLock<std::sync::Mutex<Option<arboard::Clipboard>>> =
        std::sync::OnceLock::new();
    let slot = PERSISTENT_CB.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(mut g) = slot.lock() {
        if g.is_none() {
            *g = arboard::Clipboard::new().ok();
        }
        if let Some(cb) = g.as_mut() {
            let img_data = arboard::ImageData {
                width,
                height,
                bytes: std::borrow::Cow::Owned(rgba),
            };
            if cb.set_image(img_data).is_ok() {
                return true;
            }
        }
    }
    false
}

/// Tách phần HTML hữu ích từ định dạng Windows `CF_HTML` (`HTML Format`).
pub fn extract_win_cf_html(raw: &str) -> Option<String> {
    fn header_offset(raw: &str, key: &str) -> Option<usize> {
        for line in raw.lines() {
            let line = line.trim_end_matches('\r');
            if let Some(rest) = line.strip_prefix(key) {
                if let Ok(val) = rest.trim().parse::<usize>() {
                    return Some(val);
                }
            }
            if line.is_empty() || line.starts_with('<') {
                break;
            }
        }
        None
    }
    fn slice_utf8(raw: &str, start: usize, end: usize) -> Option<&str> {
        if start < end
            && end <= raw.len()
            && raw.is_char_boundary(start)
            && raw.is_char_boundary(end)
        {
            let s = raw[start..end].trim();
            if !s.is_empty() {
                return Some(s);
            }
        }
        None
    }

    if let (Some(start), Some(end)) = (
        header_offset(raw, "StartFragment:"),
        header_offset(raw, "EndFragment:"),
    ) {
        if let Some(s) = slice_utf8(raw, start, end) {
            return Some(s.to_string());
        }
    }

    const START_MARK: &str = "<!--StartFragment-->";
    const END_MARK: &str = "<!--EndFragment-->";
    if let (Some(a), Some(b)) = (raw.find(START_MARK), raw.find(END_MARK)) {
        let s = a + START_MARK.len();
        if s < b {
            let inner = raw[s..b].trim();
            if !inner.is_empty() {
                return Some(inner.to_string());
            }
        }
    }

    if let (Some(start), Some(end)) = (
        header_offset(raw, "StartHTML:"),
        header_offset(raw, "EndHTML:"),
    ) {
        if let Some(s) = slice_utf8(raw, start, end) {
            return Some(s.to_string());
        }
    }
    None
}

#[cfg(target_os = "windows")]
struct ClipboardGuard;

#[cfg(target_os = "windows")]
impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::System::DataExchange::CloseClipboard();
        }
    }
}

#[cfg(target_os = "windows")]
fn read_windows_clipboard_files() -> Option<Vec<String>> {
    use windows_sys::Win32::System::DataExchange::{GetClipboardData, OpenClipboard};
    use windows_sys::Win32::System::Ole::CF_HDROP;
    use windows_sys::Win32::UI::Shell::{DragQueryFileW, HDROP};

    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let _guard = ClipboardGuard;
        let handle = GetClipboardData(CF_HDROP as u32);
        if handle.is_null() {
            return None;
        }
        let hdrop = handle as HDROP;
        let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, std::ptr::null_mut(), 0).min(64);
        if count == 0 {
            return None;
        }
        let mut paths = Vec::with_capacity(count as usize);
        for i in 0..count {
            let len = DragQueryFileW(hdrop, i, std::ptr::null_mut(), 0);
            if len == 0 {
                continue;
            }
            let mut buf = vec![0u16; len as usize + 1];
            let copied = DragQueryFileW(hdrop, i, buf.as_mut_ptr(), len + 1);
            if copied > 0 {
                let p = String::from_utf16_lossy(&buf[..copied as usize]);
                if Path::new(&p).is_file() {
                    paths.push(p);
                }
            }
        }
        (!paths.is_empty()).then_some(paths)
    }
}

#[cfg(target_os = "windows")]
fn read_windows_clipboard_html() -> Option<String> {
    use windows_sys::Win32::System::DataExchange::{
        GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    const MAX_HTML_BYTES: usize = 4 * 1024 * 1024;
    let fmt_name: Vec<u16> = "HTML Format\0".encode_utf16().collect();
    unsafe {
        let fmt = RegisterClipboardFormatW(fmt_name.as_ptr());
        if fmt == 0 {
            return None;
        }
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let _guard = ClipboardGuard;
        let handle = GetClipboardData(fmt);
        if handle.is_null() {
            return None;
        }
        let size = GlobalSize(handle).min(MAX_HTML_BYTES);
        if size == 0 {
            return None;
        }
        let ptr = GlobalLock(handle) as *const u8;
        if ptr.is_null() {
            return None;
        }
        let slice = std::slice::from_raw_parts(ptr, size);
        let len = slice.iter().position(|&b| b == 0).unwrap_or(size);
        let raw = String::from_utf8_lossy(&slice[..len]).into_owned();
        GlobalUnlock(handle);
        extract_win_cf_html(&raw)
    }
}

/// Đọc ảnh hoặc danh sách file từ clipboard (hỗ trợ Windows `CF_HDROP`, Wayland `wl-paste`, `arboard`).
pub fn read_clipboard_media() -> Option<Vec<String>> {
    // 0. Windows: ưu tiên danh sách file copy từ File Explorer (`CF_HDROP`).
    #[cfg(target_os = "windows")]
    if let Some(paths) = read_windows_clipboard_files() {
        return Some(paths);
    }
    // 1. Thử đọc ảnh qua arboard trước (đa nền tảng).
    if let Ok(mut cb) = arboard::Clipboard::new() {
        if let Ok(img) = cb.get_image() {
            if let Some(rgba) =
                image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.bytes.into_owned())
            {
                let ts = crate::system::unix_ms();
                let path = std::env::temp_dir().join(format!("zalux-paste-{ts}.png"));
                if rgba.save(&path).is_ok() {
                    return Some(vec![path.to_string_lossy().into_owned()]);
                }
            }
        }
    }
    // 2. Linux Wayland/X11: kiểm tra `text/uri-list` hoặc `image/png` từ `wl-paste` / `xclip`.
    #[cfg(target_os = "linux")]
    {
        use std::process::Command;
        let on_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        if on_wayland {
            if let Ok(out) = Command::new("wl-paste").args(["--list-types"]).output() {
                if out.status.success() {
                    let types = String::from_utf8_lossy(&out.stdout);
                    if types.lines().any(|l| l.trim() == "text/uri-list") {
                        if let Ok(uri_out) =
                            Command::new("wl-paste").args(["--type", "text/uri-list"]).output()
                        {
                            let paths = parse_uri_list(&String::from_utf8_lossy(&uri_out.stdout));
                            if !paths.is_empty() {
                                return Some(paths);
                            }
                        }
                    }
                    if types.lines().any(|l| l.trim() == "image/png") {
                        if let Ok(img_out) =
                            Command::new("wl-paste").args(["--type", "image/png"]).output()
                        {
                            if !img_out.stdout.is_empty() {
                                let ts = crate::system::unix_ms();
                                let path = std::env::temp_dir().join(format!("zalux-paste-{ts}.png"));
                                if std::fs::write(&path, &img_out.stdout).is_ok() {
                                    return Some(vec![path.to_string_lossy().into_owned()]);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

/// Đọc dữ liệu HTML có định dạng (`text/html`) từ clipboard hệ thống để hỗ trợ dán văn bản
/// giàu định dạng (từ trình duyệt, trình soạn thảo văn bản, tài liệu trực tuyến…) vào chế độ Rich Text (`Aa`).
pub fn read_clipboard_html() -> Option<String> {
    #[cfg(target_os = "windows")]
    if let Some(html) = read_windows_clipboard_html() {
        return Some(html);
    }
    #[cfg(target_os = "linux")]
    {
        use std::process::Command;
        let on_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        if on_wayland {
            if let Ok(out) = Command::new("wl-paste").args(["--list-types"]).output() {
                if out.status.success() {
                    let types = String::from_utf8_lossy(&out.stdout);
                    let html_mime = types
                        .lines()
                        .map(str::trim)
                        .find(|t| *t == "text/html" || t.starts_with("text/html;"));
                    if let Some(mime) = html_mime {
                        if let Ok(html_out) = Command::new("wl-paste")
                            .args(["--no-newline", "--type", mime])
                            .output()
                        {
                            if html_out.status.success() && !html_out.stdout.is_empty() {
                                let s = String::from_utf8_lossy(&html_out.stdout).into_owned();
                                if !s.trim().is_empty() {
                                    return Some(s);
                                }
                            }
                        }
                    }
                }
            }
        }
        // Fallback X11 / XWayland qua `xclip`.
        if let Ok(out) = Command::new("xclip")
            .args(["-selection", "clipboard", "-o", "-t", "text/html"])
            .output()
        {
            if out.status.success() && !out.stdout.is_empty() {
                let s = String::from_utf8_lossy(&out.stdout).into_owned();
                if !s.trim().is_empty() {
                    return Some(s);
                }
            }
        }
    }
    None
}

fn parse_uri_list(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let s = line.trim();
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        if let Some(rest) = s.strip_prefix("file://") {
            let decoded = percent_decode_path(rest);
            if Path::new(&decoded).exists() {
                out.push(decoded);
            }
        }
    }
    out
}

pub fn percent_decode_path(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(s) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(s, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn is_image_path(path: &str) -> bool {
    let low = path.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp", ".heic", ".avif"]
        .iter()
        .any(|ext| low.ends_with(ext))
}

pub async fn pick_files_native(title: &str, images_only: bool, multiple: bool) -> Vec<String> {
    let mut dlg = rfd::AsyncFileDialog::new().set_title(title);
    if images_only {
        dlg = dlg.add_filter(
            "Images",
            &["png", "jpg", "jpeg", "webp", "gif", "bmp", "avif"],
        );
    }
    if multiple {
        dlg.pick_files()
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|f| f.path().to_string_lossy().into_owned())
            .collect()
    } else {
        dlg.pick_file()
            .await
            .map(|f| vec![f.path().to_string_lossy().into_owned()])
            .unwrap_or_default()
    }
}

/// Mở hộp thoại chọn thư mục gốc của hệ điều hành (dùng cho chọn thư mục tải xuống mặc định).
pub async fn pick_folder_native(title: &str, initial_dir: Option<&Path>) -> Option<String> {
    let mut dlg = rfd::AsyncFileDialog::new().set_title(title);
    if let Some(dir) = initial_dir.filter(|d| d.is_dir()) {
        dlg = dlg.set_directory(dir);
    }
    dlg.pick_folder()
        .await
        .map(|h| h.path().to_string_lossy().into_owned())
}

/// Mở hộp thoại Lưu tệp (Save As) trỏ sẵn vào thư mục tải xuống mặc định với tên gợi ý
/// (đã tự gắn `(1)`, `(2)`… nếu trùng tên).
pub async fn save_file_dialog_native(
    title: &str,
    initial_dir: &Path,
    suggested_name: &str,
) -> Option<std::path::PathBuf> {
    let _ = std::fs::create_dir_all(initial_dir);
    let mut dlg = rfd::AsyncFileDialog::new()
        .set_title(title)
        .set_file_name(suggested_name);
    if initial_dir.is_dir() {
        dlg = dlg.set_directory(initial_dir);
    }
    dlg.save_file().await.map(|h| h.path().to_path_buf())
}

pub fn open_external(url: &str) {
    let u = url.trim();
    let low = u.to_ascii_lowercase();
    if !low.starts_with("http://") && !low.starts_with("https://") {
        return;
    }
    let _ = open::that_detached(u);
}

pub fn open_local(path: &str) {
    let p = path.trim();
    if p.is_empty() {
        return;
    }
    let _ = open::that_detached(p);
}

/// Mở thư mục chứa tệp trên trình quản lý tệp hệ thống (ưu tiên highlight đúng tệp qua DBus FileManager1 trên Linux).
pub fn reveal_in_folder(path: &str) {
    let p = path.trim();
    if p.is_empty() {
        return;
    }
    let pb = Path::new(p);
    #[cfg(target_os = "linux")]
    {
        if pb.exists() {
            let abs = std::fs::canonicalize(pb).unwrap_or_else(|_| pb.to_path_buf());
            let uri = format!("file://{}", abs.to_string_lossy());
            let dbus_ok = std::process::Command::new("dbus-send")
                .args([
                    "--session",
                    "--dest=org.freedesktop.FileManager1",
                    "--type=method_call",
                    "/org/freedesktop/FileManager1",
                    "org.freedesktop.FileManager1.ShowItems",
                    &format!("array:string:{uri}"),
                    "string:",
                ])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .is_ok();
            if dbus_ok {
                return;
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        if pb.is_file() {
            use std::os::windows::process::CommandExt as _;
            let mut cmd = std::process::Command::new("explorer");
            cmd.creation_flags(0x0800_0000)
                .arg("/select,")
                .arg(pb);
            if cmd.spawn().is_ok() {
                return;
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if pb.is_file()
            && std::process::Command::new("open")
                .arg("-R")
                .arg(pb)
                .spawn()
                .is_ok()
        {
            return;
        }
    }
    let target = if pb.is_dir() {
        pb.to_path_buf()
    } else {
        pb.parent()
            .filter(|d| !d.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| pb.to_path_buf())
    };
    let _ = open::that_detached(target);
}

pub fn is_openable_local(path: &str) -> bool {
    !path.trim().is_empty() && Path::new(path.trim()).exists()
}

/// Nạp/làm mới ảnh nền ứng dụng trên luồng nền Tokio với bộ thông số blur + grain chỉ định.
pub fn reload_wallpaper_with_params(
    store: gpui::Entity<AppStore>,
    path: String,
    blur: u8,
    grain: u8,
    cx: &mut gpui::App,
) {
    let gen = store.update(cx, |s, cx| {
        s.wallpaper_gen = s.wallpaper_gen.wrapping_add(1);
        if path.trim().is_empty() {
            s.wallpaper_image = None;
            s.wallpaper_loading = false;
            crate::ui::theme::set_wallpaper_active(false);
        } else {
            s.wallpaper_loading = true;
        }
        cx.notify();
        s.wallpaper_gen
    });

    if path.trim().is_empty() {
        let _ = spawn_bg(async {
            crate::system::wallpaper::clear_source_cache();
        });
        return;
    }

    cx.spawn(async move |cx: &mut gpui::AsyncApp| {
        let img = spawn_bg(async move {
            tokio::task::spawn_blocking(move || {
                crate::system::wallpaper::render_wallpaper(&path, blur, grain)
            })
            .await
            .ok()
            .flatten()
        })
        .await
        .ok()
        .flatten();

        let _ = store.update(cx, |s, cx| {
            if s.wallpaper_gen != gen {
                return;
            }
            s.wallpaper_loading = false;
            s.wallpaper_image = img;
            crate::ui::theme::set_wallpaper_active(s.wallpaper_image.is_some());
            cx.notify();
        });
    })
    .detach();
}

/// Nạp lại ảnh nền theo cấu hình đang lưu trong `shell_settings`.
pub fn reload_wallpaper_now(store: gpui::Entity<AppStore>, cx: &mut gpui::App) {
    let (path, blur, grain) = {
        let s = store.read(cx);
        (
            s.shell_settings.wallpaper_path.clone(),
            s.shell_settings.wallpaper_blur,
            s.shell_settings.wallpaper_grain,
        )
    };
    reload_wallpaper_with_params(store, path, blur, grain, cx);
}

/// Mở hộp thoại chọn tệp ảnh nền, import vào `<data_dir>/wallpapers/` và áp dụng toàn app.
pub fn pick_wallpaper_now(store: gpui::Entity<AppStore>, cx: &mut gpui::App) {
    let lang = store.read(cx).lang();
    let title = crate::i18n::t(lang, "Chọn ảnh nền ứng dụng", "Choose app wallpaper");
    cx.spawn(async move |cx: &mut gpui::AsyncApp| {
        let picked = spawn_bg(async move { pick_files_native(title, true, false).await })
            .await
            .ok()
            .and_then(|v| v.into_iter().next());
        let Some(src_path) = picked else {
            return;
        };

        let _ = store.update(cx, |s, cx| {
            s.wallpaper_loading = true;
            cx.notify();
        });

        let imported: Result<String, String> = spawn_bg(async move {
            tokio::task::spawn_blocking(move || {
                crate::system::wallpaper::import_wallpaper_file(Path::new(&src_path))
            })
            .await
            .map_err(|e| format!("Lỗi tác vụ nền: {e}"))
            .and_then(|r| r)
        })
        .await
        .map_err(|e| format!("Lỗi tác vụ nền: {e}"))
        .and_then(|r| r);

        match imported {
            Ok(file_name) => {
                let next = crate::system::SystemManager::update_shell_settings(serde_json::json!({
                    "wallpaper_path": file_name,
                }));
                let _ = store.update(cx, |s, cx| {
                    s.shell_settings = next;
                    s.show_toast(
                        crate::i18n::t(
                            s.lang(),
                            "Đã áp dụng ảnh nền ứng dụng",
                            "App wallpaper applied",
                        ),
                        false,
                        cx,
                    );
                });
                let _ = cx.update(|cx| {
                    reload_wallpaper_now(store.clone(), cx);
                });
            }
            Err(err) => {
                let _ = store.update(cx, |s, cx| {
                    s.wallpaper_loading = false;
                    s.show_toast(err, true, cx);
                });
            }
        }
    })
    .detach();
}

/// Xoá ảnh nền hiện tại và khôi phục nền mặc định của theme.
pub fn clear_wallpaper_now(store: gpui::Entity<AppStore>, cx: &mut gpui::App) {
    let next = crate::system::SystemManager::update_shell_settings(serde_json::json!({
        "wallpaper_path": "",
    }));
    store.update(cx, |s, cx| {
        s.shell_settings = next;
        s.wallpaper_gen = s.wallpaper_gen.wrapping_add(1);
        s.wallpaper_image = None;
        s.wallpaper_preview_opacity = None;
        s.wallpaper_loading = false;
        crate::ui::theme::set_wallpaper_active(false);
        cx.notify();
    });
    let _ = spawn_bg(async {
        crate::system::wallpaper::remove_wallpaper_files();
    });
}

#[cfg(test)]
mod clipboard_tests {
    use super::extract_win_cf_html;

    #[test]
    fn extract_win_cf_html_reads_fragment_offsets_with_utf8() {
        let frag = "<b>Xin chào</b>";
        let prefix = "<html><body><!--StartFragment-->";
        let suffix = "<!--EndFragment--></body></html>";
        let header_placeholder =
            "Version:0.9\r\nStartHTML:00000000\r\nEndHTML:00000000\r\nStartFragment:00000000\r\nEndFragment:00000000\r\n";
        let start_html = header_placeholder.len();
        let start_frag = start_html + prefix.len();
        let end_frag = start_frag + frag.len();
        let end_html = end_frag + suffix.len();
        let raw = format!(
            "Version:0.9\r\nStartHTML:{start_html:08}\r\nEndHTML:{end_html:08}\r\nStartFragment:{start_frag:08}\r\nEndFragment:{end_frag:08}\r\n{prefix}{frag}{suffix}"
        );
        assert_eq!(extract_win_cf_html(&raw).as_deref(), Some(frag));
    }

    #[test]
    fn extract_win_cf_html_falls_back_to_markers_and_start_html() {
        let marked = "Version:0.9\r\nStartFragment:999\r\nEndFragment:100\r\n<!--StartFragment--><i>Test</i><!--EndFragment-->";
        assert_eq!(extract_win_cf_html(marked).as_deref(), Some("<i>Test</i>"));

        let html_only = "<p>Hello</p>";
        let hdr = format!(
            "Version:0.9\r\nStartHTML:00000051\r\nEndHTML:{:08}\r\n{html_only}",
            51 + html_only.len()
        );
        assert_eq!(extract_win_cf_html(&hdr).as_deref(), Some(html_only));
        assert_eq!(extract_win_cf_html("   "), None);
    }
}
