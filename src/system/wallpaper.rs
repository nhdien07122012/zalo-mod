//! Xử lý ảnh nền ứng dụng thuần Rust (chạy ngoài luồng UI):
//! import nguyên tử vào `<data_dir>/wallpapers/`, cache ảnh gốc trong RAM,
//! làm mờ 3-pass box blur O(N) và tạo nhiễu hạt film grain đơn sắc trước khi
//! đưa lên GPU qua `gpui::RenderImage`.

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use gpui::RenderImage;
use image::imageops::FilterType;

use crate::app::media_cache;
use crate::system::window_state;

const MAX_WALLPAPER_FILE_BYTES: u64 = 30 * 1024 * 1024;
const MAX_WORK_DIM: u32 = 1600;

#[derive(Clone)]
struct CachedSource {
    file_name: String,
    width: u32,
    height: u32,
    rgba: Arc<Vec<u8>>,
}

static SOURCE_CACHE: OnceLock<Mutex<Option<CachedSource>>> = OnceLock::new();

fn source_cache() -> &'static Mutex<Option<CachedSource>> {
    SOURCE_CACHE.get_or_init(|| Mutex::new(None))
}

/// Giải phóng bản sao ảnh nền gốc đang giữ trong RAM.
pub fn clear_source_cache() {
    if let Ok(mut guard) = source_cache().lock() {
        *guard = None;
    }
}

fn store_source_cache(file_name: String, width: u32, height: u32, rgba: Arc<Vec<u8>>) {
    if let Ok(mut guard) = source_cache().lock() {
        *guard = Some(CachedSource {
            file_name,
            width,
            height,
            rgba,
        });
    }
}

fn decode_and_scale_source(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| format!("Không thể đọc tệp ảnh: {e}"))?;
    let mut rgba = img.to_rgba8();
    let (w, h) = (rgba.width(), rgba.height());
    if w == 0 || h == 0 {
        return Err("Ảnh có kích thước không hợp lệ".to_string());
    }
    let max_side = w.max(h);
    if max_side > MAX_WORK_DIM {
        let scale = MAX_WORK_DIM as f32 / max_side as f32;
        let nw = ((w as f32 * scale).round() as u32).max(1);
        let nh = ((h as f32 * scale).round() as u32).max(1);
        rgba = image::imageops::resize(&rgba, nw, nh, FilterType::Triangle);
    }
    let (rw, rh) = (rgba.width(), rgba.height());
    Ok((rw, rh, rgba.into_raw()))
}

fn valid_wallpaper_ext(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg") | Some("jpeg") => "jpg",
        Some("webp") => "webp",
        Some("gif") => "gif",
        Some("bmp") => "bmp",
        _ => "png",
    }
}

/// Import tệp ảnh người dùng chọn vào `<data_dir>/wallpapers/`, xoá file cũ và nạp sẵn cache RAM.
pub fn import_wallpaper_file(src: &Path) -> Result<String, String> {
    let meta = fs::metadata(src).map_err(|_| "Không tìm thấy tệp ảnh đã chọn".to_string())?;
    if !meta.is_file() {
        return Err("Đường dẫn đã chọn không phải tệp hợp lệ".to_string());
    }
    if meta.len() == 0 {
        return Err("Tệp ảnh rỗng".to_string());
    }
    if meta.len() > MAX_WALLPAPER_FILE_BYTES {
        return Err("Ảnh vượt quá giới hạn 30 MB".to_string());
    }

    let bytes = fs::read(src).map_err(|e| format!("Không thể đọc tệp ảnh: {e}"))?;
    let (w, h, rgba) = decode_and_scale_source(&bytes)?;

    let dir = window_state::wallpaper_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Không tạo được thư mục ảnh nền: {e}"))?;
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                let _ = fs::remove_file(p);
            }
        }
    }

    let ext = valid_wallpaper_ext(src);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let file_name = format!("wallpaper-{ts}.{ext}");
    let dest = dir.join(&file_name);
    let tmp = dir.join(format!("{file_name}.tmp"));
    fs::write(&tmp, &bytes).map_err(|e| format!("Không lưu được ảnh nền: {e}"))?;
    if let Err(e) = fs::rename(&tmp, &dest) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Không lưu được ảnh nền: {e}"));
    }

    store_source_cache(file_name.clone(), w, h, Arc::new(rgba));
    Ok(file_name)
}

/// Xoá toàn bộ ảnh nền đã lưu trong `<data_dir>/wallpapers/` và giải phóng cache RAM.
pub fn remove_wallpaper_files() {
    clear_source_cache();
    let dir = window_state::wallpaper_dir();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                let _ = fs::remove_file(p);
            }
        }
    }
}

/// Làm mờ 3-pass box blur O(N) (xấp xỉ Gaussian blur mịn, giữ nguyên alpha = 255).
pub fn box_blur_3pass_rgba(buf: &mut [u8], w: usize, h: usize, radius: usize) {
    if radius == 0 || w == 0 || h == 0 || buf.len() < w * h * 4 {
        return;
    }
    let mut tmp = vec![0u8; w * h * 4];
    let win = (radius * 2 + 1) as u32;
    let max_x = (w - 1) as isize;
    let max_y = (h - 1) as isize;
    let r_isize = radius as isize;

    for _pass in 0..3 {
        // Ngang: buf -> tmp
        for y in 0..h {
            let row_off = y * w * 4;
            let mut sum_r = 0u32;
            let mut sum_g = 0u32;
            let mut sum_b = 0u32;

            for k in -r_isize..=r_isize {
                let sx = k.clamp(0, max_x) as usize;
                let idx = row_off + sx * 4;
                sum_r += buf[idx] as u32;
                sum_g += buf[idx + 1] as u32;
                sum_b += buf[idx + 2] as u32;
            }

            for x in 0..w {
                let out_idx = row_off + x * 4;
                tmp[out_idx] = (sum_r / win) as u8;
                tmp[out_idx + 1] = (sum_g / win) as u8;
                tmp[out_idx + 2] = (sum_b / win) as u8;
                tmp[out_idx + 3] = 255;

                let x_sub = (x as isize - r_isize).clamp(0, max_x) as usize;
                let x_add = (x as isize + r_isize + 1).clamp(0, max_x) as usize;
                let sub_idx = row_off + x_sub * 4;
                let add_idx = row_off + x_add * 4;
                sum_r = sum_r + buf[add_idx] as u32 - buf[sub_idx] as u32;
                sum_g = sum_g + buf[add_idx + 1] as u32 - buf[sub_idx + 1] as u32;
                sum_b = sum_b + buf[add_idx + 2] as u32 - buf[sub_idx + 2] as u32;
            }
        }

        // Dọc: tmp -> buf
        for x in 0..w {
            let mut sum_r = 0u32;
            let mut sum_g = 0u32;
            let mut sum_b = 0u32;

            for k in -r_isize..=r_isize {
                let sy = k.clamp(0, max_y) as usize;
                let idx = (sy * w + x) * 4;
                sum_r += tmp[idx] as u32;
                sum_g += tmp[idx + 1] as u32;
                sum_b += tmp[idx + 2] as u32;
            }

            for y in 0..h {
                let out_idx = (y * w + x) * 4;
                buf[out_idx] = (sum_r / win) as u8;
                buf[out_idx + 1] = (sum_g / win) as u8;
                buf[out_idx + 2] = (sum_b / win) as u8;
                buf[out_idx + 3] = 255;

                let y_sub = (y as isize - r_isize).clamp(0, max_y) as usize;
                let y_add = (y as isize + r_isize + 1).clamp(0, max_y) as usize;
                let sub_idx = (y_sub * w + x) * 4;
                let add_idx = (y_add * w + x) * 4;
                sum_r = sum_r + tmp[add_idx] as u32 - tmp[sub_idx] as u32;
                sum_g = sum_g + tmp[add_idx + 1] as u32 - tmp[sub_idx + 1] as u32;
                sum_b = sum_b + tmp[add_idx + 2] as u32 - tmp[sub_idx + 2] as u32;
            }
        }
    }
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Thêm lớp nhiễu hạt film grain đơn sắc (luminance grain) có phân phối tam giác mịn.
pub fn apply_film_grain_rgba(buf: &mut [u8], width: usize, height: usize, grain_pct: u8) {
    let pct = grain_pct.min(window_state::WALLPAPER_GRAIN_MAX);
    if pct == 0 || width == 0 || height == 0 {
        return;
    }
    let total_pixels = width.saturating_mul(height);
    let byte_len = total_pixels.saturating_mul(4).min(buf.len());
    let strength = (pct as f32 / 100.0) * 52.0;

    for (idx, px) in buf[..byte_len].chunks_exact_mut(4).enumerate() {
        let h1 = splitmix64((idx as u64) ^ 0xA5A5_5A5A_1234_5678);
        let h2 = splitmix64((idx as u64).wrapping_mul(0x517C_C1B7_2722_0A95) ^ 0xDEAD_BEEF);
        let u1 = ((h1 >> 40) as f32) * (1.0 / 16_777_215.0);
        let u2 = ((h2 >> 40) as f32) * (1.0 / 16_777_215.0);
        let tri = u1 + u2 - 1.0; // [-1.0, 1.0]
        let delta = (tri * strength).round() as i16;

        px[0] = (px[0] as i16 + delta).clamp(0, 255) as u8;
        px[1] = (px[1] as i16 + delta).clamp(0, 255) as u8;
        px[2] = (px[2] as i16 + delta).clamp(0, 255) as u8;
        px[3] = 255;
    }
}

/// Áp blur (nếu > 0) rồi áp nhiễu hạt (nếu > 0) lên buffer RGBA8.
pub fn process_wallpaper_rgba(
    src_rgba: &[u8],
    width: u32,
    height: u32,
    blur_radius: u8,
    grain_pct: u8,
) -> Vec<u8> {
    let mut out = src_rgba.to_vec();
    let w = width as usize;
    let h = height as usize;
    let radius = (blur_radius as usize).min(window_state::WALLPAPER_BLUR_MAX as usize);
    if radius > 0 {
        box_blur_3pass_rgba(&mut out, w, h, radius);
    }
    if grain_pct > 0 {
        apply_film_grain_rgba(&mut out, w, h, grain_pct);
    }
    out
}

/// Nạp ảnh nền từ cache RAM hoặc `<data_dir>/wallpapers/<file_name>`, áp blur + grain và tạo `Arc<RenderImage>`.
pub fn render_wallpaper(
    file_name: &str,
    blur_radius: u8,
    grain_pct: u8,
) -> Option<Arc<RenderImage>> {
    let clean = window_state::sanitize_wallpaper_name(file_name);
    if clean.is_empty() {
        return None;
    }

    let cached = source_cache()
        .lock()
        .ok()
        .and_then(|g| g.clone().filter(|c| c.file_name == clean));

    let (w, h, src_rgba) = if let Some(c) = cached {
        (c.width, c.height, c.rgba)
    } else {
        let path = window_state::resolve_wallpaper_path(&clean)?;
        let bytes = fs::read(path).ok()?;
        let (dw, dh, raw) = decode_and_scale_source(&bytes).ok()?;
        let arc = Arc::new(raw);
        store_source_cache(clean, dw, dh, arc.clone());
        (dw, dh, arc)
    };

    let processed = process_wallpaper_rgba(&src_rgba, w, h, blur_radius, grain_pct);
    media_cache::render_image_from_rgba(w, h, processed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_blur_smooths_step_edge_and_handles_edge_cases() {
        // 1x1 an toàn với mọi radius
        let mut tiny = vec![120u8, 80, 40, 255];
        box_blur_3pass_rgba(&mut tiny, 1, 1, 24);
        assert_eq!(tiny, vec![120, 80, 40, 255]);

        // radius = 0 giữ nguyên
        let mut keep = vec![0u8, 0, 0, 255, 255, 255, 255, 255];
        box_blur_3pass_rgba(&mut keep, 2, 1, 0);
        assert_eq!(keep[0], 0);
        assert_eq!(keep[4], 255);

        // Nửa trái đen (0), nửa phải trắng (255) trên ảnh 16x4 → sau blur biên giữa phải xám trung gian
        let w = 16usize;
        let h = 4usize;
        let mut buf = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) * 4;
                let v = if x < w / 2 { 0 } else { 255 };
                buf[idx] = v;
                buf[idx + 1] = v;
                buf[idx + 2] = v;
                buf[idx + 3] = 255;
            }
        }
        box_blur_3pass_rgba(&mut buf, w, h, 3);
        let mid_left = buf[(1 * w + 7) * 4];
        let mid_right = buf[(1 * w + 8) * 4];
        assert!(mid_left > 20 && mid_left < 200);
        assert!(mid_right > 55 && mid_right < 235);
    }

    #[test]
    fn film_grain_is_monochrome_and_preserves_alpha() {
        let mut zero = vec![128u8, 128, 128, 255, 64, 96, 200, 255];
        let orig = zero.clone();
        apply_film_grain_rgba(&mut zero, 2, 1, 0);
        assert_eq!(zero, orig);

        let w = 16usize;
        let h = 16usize;
        let mut gray = Vec::with_capacity(w * h * 4);
        for _ in 0..(w * h) {
            gray.extend_from_slice(&[128, 128, 128, 255]);
        }
        apply_film_grain_rgba(&mut gray, w, h, 60);
        let mut changed = 0usize;
        for px in gray.chunks_exact(4) {
            assert_eq!(px[0], px[1]);
            assert_eq!(px[1], px[2]);
            assert_eq!(px[3], 255);
            if px[0] != 128 {
                changed += 1;
            }
        }
        assert!(changed > 100);
    }

    #[test]
    fn decode_rejects_corrupt_bytes_and_accepts_valid_png() {
        assert!(decode_and_scale_source(b"not-an-image").is_err());

        let mut png_bytes = Vec::new();
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([20, 120, 220, 255]));
        img.write_to(
            &mut std::io::Cursor::new(&mut png_bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
        let (w, h, rgba) = decode_and_scale_source(&png_bytes).unwrap();
        assert_eq!((w, h), (4, 4));
        assert_eq!(rgba.len(), 4 * 4 * 4);
    }
}
