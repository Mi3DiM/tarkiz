//! Real executable-icon extraction for the UI.
//!
//! Resolves an exe name to a running process path (cached), extracts its
//! associated icon via Shell/GDI, re-encodes it as a small PNG and returns
//! a `data:image/png;base64,…` URI. Results (including failures) are cached
//! per exe name for the process lifetime. Any failure returns None and the
//! UI falls back to a colored letter tile.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

fn cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn icon_data_uri_for_exe(exe_name: &str) -> Option<String> {
    let key = exe_name.to_lowercase();
    if let Ok(map) = cache().lock() {
        if let Some(hit) = map.get(&key) {
            return hit.clone();
        }
    }
    let uri = extract_for_exe(&key);
    if let Ok(mut map) = cache().lock() {
        map.insert(key, uri.clone());
    }
    uri
}

fn extract_for_exe(exe_lower: &str) -> Option<String> {
    #[cfg(windows)]
    {
        extract_windows(exe_lower)
    }
    #[cfg(not(windows))]
    {
        let _ = exe_lower;
        None
    }
}

#[cfg(windows)]
fn find_process_path(exe_lower: &str) -> Option<String> {
    let sys = sysinfo::System::new_all();
    for (_pid, proc) in sys.processes() {
        let name = proc.name().to_string_lossy();
        if name.eq_ignore_ascii_case(exe_lower) {
            if let Some(exe_path) = proc.exe() {
                let path = exe_path.to_string_lossy().to_string();
                if !path.is_empty() {
                    return Some(path);
                }
            }
        }
    }
    None
}

#[cfg(windows)]
fn extract_windows(exe_lower: &str) -> Option<String> {
    use windows::Win32::Graphics::Gdi::{
        GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
        DIB_RGB_COLORS, HGDIOBJ,
    };
    use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
    use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};
    use windows::core::PCWSTR;

    let path = find_process_path(exe_lower)?;
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();

    unsafe {
        let mut shfi = SHFILEINFOW::default();
        let ret = SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut shfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if ret == 0 || shfi.hIcon.is_invalid() {
            return None;
        }
        let hicon = shfi.hIcon;
        let mut info = ICONINFO::default();
        if GetIconInfo(hicon, &mut info).is_err() {
            let _ = DestroyIcon(hicon);
            return None;
        }
        let _ = DestroyIcon(hicon);
        let hbm_color = info.hbmColor;
        if hbm_color.is_invalid() {
            return None;
        }

        let mut bmp = BITMAP::default();
        let got = GetObjectW(
            HGDIOBJ(hbm_color.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bmp as *mut BITMAP as *mut std::ffi::c_void),
        );
        if got == 0 || bmp.bmWidth <= 0 || bmp.bmHeight == 0 {
            delete_bitmap(hbm_color);
            if !info.hbmMask.is_invalid() {
                delete_bitmap(info.hbmMask);
            }
            return None;
        }
        let width = bmp.bmWidth as u32;
        let height = bmp.bmHeight.unsigned_abs();

        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: height as i32, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: 0, // BI_RGB
            ..Default::default()
        };
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let hdc = GetDC(None);
        let lines = GetDIBits(
            hdc,
            hbm_color,
            0,
            height,
            Some(pixels.as_mut_ptr() as *mut std::ffi::c_void),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        let _ = ReleaseDC(None, hdc);
        if lines == 0 {
            delete_bitmap(hbm_color);
            if !info.hbmMask.is_invalid() {
                delete_bitmap(info.hbmMask);
            }
            return None;
        }
        delete_bitmap(hbm_color);
        if !info.hbmMask.is_invalid() {
            delete_bitmap(info.hbmMask);
        }

        // BGRA (top-down due to negative biHeight in request via positive
        // height here GetDIBits returns bottom-up rows for positive height
        // in the source bitmap — flip rows to top-down, swap B/R.
        let stride = (width * 4) as usize;
        let mut rgba = vec![0u8; pixels.len()];
        for y in 0..height as usize {
            let src_row = height as usize - 1 - y;
            for x in 0..width as usize {
                let s = src_row * stride + x * 4;
                let d = y * stride + x * 4;
                rgba[d] = pixels[s + 2]; // R
                rgba[d + 1] = pixels[s + 1]; // G
                rgba[d + 2] = pixels[s]; // B
                rgba[d + 3] = pixels[s + 3]; // A
            }
        }
        let png = encode_png_rgba(width, height, &rgba);
        Some(format!("data:image/png;base64,{}", base64_encode(&png)))
    }
}

#[cfg(windows)]
fn delete_bitmap(h: windows::Win32::Graphics::Gdi::HBITMAP) {
    use windows::Win32::Graphics::Gdi::{DeleteObject, HGDIOBJ};
    unsafe {
        let _ = DeleteObject(HGDIOBJ(h.0));
    }
}

// ---------------------------------------------------------------------------
// Minimal PNG encoder (stored DEFLATE blocks — no compression, no deps)
// ---------------------------------------------------------------------------

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for i in 0..256u32 {
        let mut c = i;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 };
        }
        table[i as usize] = c;
    }
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc = table[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

fn png_chunk(out: &mut Vec<u8>, typ: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(typ);
    out.extend_from_slice(data);
    let mut crc_data = Vec::with_capacity(4 + data.len());
    crc_data.extend_from_slice(typ);
    crc_data.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_data).to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5550) {
        for &x in chunk {
            a = (a + x as u32) % MOD;
            b = (b + a) % MOD;
        }
    }
    (b << 16) | a
}

fn zlib_store(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 6 + (data.len() / 65535 + 1) * 5);
    out.extend_from_slice(&[0x78, 0x01]); // zlib header, stored blocks
    if data.is_empty() {
        out.push(0x01);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(!0u16).to_le_bytes());
    }
    let mut offset = 0;
    while offset < data.len() {
        let take = std::cmp::min(65535, data.len() - offset);
        let is_final = offset + take >= data.len();
        out.push(if is_final { 0x01 } else { 0x00 });
        out.extend_from_slice(&(take as u16).to_le_bytes());
        out.extend_from_slice(&(!(take as u16)).to_le_bytes());
        out.extend_from_slice(&data[offset..offset + take]);
        offset += take;
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn encode_png_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((width * 4 + 1) as usize * height as usize);
    let stride = (width * 4) as usize;
    for y in 0..height as usize {
        raw.push(0); // filter: none
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
    }
    let compressed = zlib_store(&raw);
    let mut png = Vec::new();
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    png_chunk(&mut png, b"IHDR", &ihdr);
    png_chunk(&mut png, b"IDAT", &compressed);
    png_chunk(&mut png, b"IEND", &[]);
    png
}

fn base64_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { ALPHABET[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { ALPHABET[n as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_roundtrip_structure() {
        let rgba = vec![255u8, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 0, 0, 0, 255];
        let png = encode_png_rgba(2, 2, &rgba);
        assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");
        assert!(png.windows(4).any(|w| w == b"IHDR"));
        assert!(png.windows(4).any(|w| w == b"IDAT"));
        assert!(png.windows(4).any(|w| w == b"IEND"));
        assert!(png.len() > 60);
    }

    #[test]
    fn base64_known_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
    }
}
