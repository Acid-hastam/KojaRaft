use base64::Engine;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static ICON_CACHE: LazyLock<Mutex<HashMap<String, Option<String>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Debug, serde::Serialize)]
pub struct ProcessMetadata {
    pub pid: u32,
    pub name: String,
    pub exe_path: String,
    pub memory_bytes: u64,
    pub icon_base64: Option<String>,
}

/// Retrieve process name, full exe path, memory usage, and base64 icon for a PID.
pub fn get_process_metadata(pid: u32) -> ProcessMetadata {
    get_process_metadata_with_fallback(pid, None)
}

/// Retrieve process metadata using an optional toolhelp PID -> executable name fallback map
/// for protected/elevated processes where OpenProcess fails.
pub fn get_process_metadata_with_fallback(
    pid: u32,
    fallback_names: Option<&HashMap<u32, String>>,
) -> ProcessMetadata {
    if pid == 0 {
        return ProcessMetadata {
            pid: 0,
            name: "System Idle Process".to_string(),
            exe_path: "".to_string(),
            memory_bytes: 0,
            icon_base64: None,
        };
    }

    if pid == 4 {
        return ProcessMetadata {
            pid: 4,
            name: "System".to_string(),
            exe_path: "ntoskrnl.exe".to_string(),
            memory_bytes: 0,
            icon_base64: None,
        };
    }

    let mut exe_path = String::new();
    let mut memory_bytes = 0u64;

    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            if !handle.is_invalid() {
                let mut path_buf = [0u16; 1024];
                let mut path_len = path_buf.len() as u32;

                if QueryFullProcessImageNameW(
                    handle,
                    PROCESS_NAME_FORMAT(0),
                    PWSTR(path_buf.as_mut_ptr()),
                    &mut path_len,
                )
                .is_ok()
                {
                    exe_path = String::from_utf16_lossy(&path_buf[..path_len as usize]);
                }

                let mut mem_counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
                if K32GetProcessMemoryInfo(
                    handle,
                    &mut mem_counters,
                    std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                )
                .as_bool()
                {
                    memory_bytes = mem_counters.WorkingSetSize as u64;
                }

                let _ = CloseHandle(handle);
            }
        }
    }

    let name = if !exe_path.is_empty() {
        Path::new(&exe_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&exe_path)
            .to_string()
    } else if let Some(fb) = fallback_names.and_then(|m| m.get(&pid)) {
        fb.clone()
    } else {
        format!("PID:{}", pid)
    };

    let icon_base64 = if !exe_path.is_empty() {
        get_or_extract_icon(&exe_path)
    } else {
        None
    };

    ProcessMetadata {
        pid,
        name,
        exe_path,
        memory_bytes,
        icon_base64,
    }
}

/// Retrieve or extract process icon as base64 data URI PNG
fn get_or_extract_icon(exe_path: &str) -> Option<String> {
    {
        let cache = ICON_CACHE.lock();
        if let Some(cached) = cache.get(exe_path) {
            return cached.clone();
        }
    }

    let icon_data = extract_icon_as_base64(exe_path);
    let mut cache = ICON_CACHE.lock();
    cache.insert(exe_path.to_string(), icon_data.clone());
    icon_data
}

fn extract_icon_as_base64(exe_path: &str) -> Option<String> {
    if !Path::new(exe_path).exists() {
        return None;
    }

    unsafe {
        let wide_path: Vec<u16> = exe_path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut hicon_large: HICON = HICON::default();
        let mut hicon_small: HICON = HICON::default();

        let count = ExtractIconExW(
            PCWSTR(wide_path.as_ptr()),
            0,
            Some(&mut hicon_large),
            Some(&mut hicon_small),
            1,
        );

        if count == 0 {
            return None;
        }

        // Prefer 32x32 large icon so HiDPI UI rendering stays crisp instead of upscaling 16x16
        let icon = if !hicon_large.is_invalid() {
            hicon_large
        } else if !hicon_small.is_invalid() {
            hicon_small
        } else {
            return None;
        };

        let result = hicon_to_png_base64(icon);

        if !hicon_large.is_invalid() {
            let _ = DestroyIcon(hicon_large);
        }
        if !hicon_small.is_invalid() {
            let _ = DestroyIcon(hicon_small);
        }

        result
    }
}

fn hicon_to_png_base64(icon: HICON) -> Option<String> {
    let width = 32i32;
    let height = 32i32;

    unsafe {
        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return None;
        }
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        if hdc_mem.is_invalid() {
            let _ = ReleaseDC(None, hdc_screen);
            return None;
        }

        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = width;
        bmi.bmiHeader.biHeight = -height; // Top-down DIB
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;

        let mut p_bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let h_bitmap = CreateDIBSection(
            Some(hdc_mem),
            &bmi,
            DIB_RGB_COLORS,
            &mut p_bits,
            None,
            0,
        );

        if h_bitmap.is_err() || p_bits.is_null() {
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return None;
        }
        let h_bitmap = h_bitmap.unwrap();

        let old_bmp = SelectObject(hdc_mem, h_bitmap.into());

        // Clear background to transparent 0
        std::ptr::write_bytes(p_bits as *mut u8, 0, (width * height * 4) as usize);

        // Draw icon onto memory DC
        let _ = DrawIconEx(
            hdc_mem,
            0,
            0,
            icon,
            width,
            height,
            0,
            None,
            DI_NORMAL,
        );

        let raw_slice = std::slice::from_raw_parts(p_bits as *const u8, (width * height * 4) as usize);

        // Convert BGRA to RGBA and check if any pixel was drawn
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        let mut has_visible_pixels = false;
        for i in (0..rgba.len()).step_by(4) {
            let b = raw_slice[i];
            let g = raw_slice[i + 1];
            let r = raw_slice[i + 2];
            let mut a = raw_slice[i + 3];

            if a == 0 && (r > 0 || g > 0 || b > 0) {
                a = 255;
            }

            if a > 0 {
                has_visible_pixels = true;
            }

            rgba[i] = r;
            rgba[i + 1] = g;
            rgba[i + 2] = b;
            rgba[i + 3] = a;
        }

        // Cleanup GDI
        let _ = SelectObject(hdc_mem, old_bmp);
        let _ = DeleteObject(h_bitmap.into());
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);

        if !has_visible_pixels {
            return None;
        }

        // Encode to PNG using image crate
        let img = image::RgbaImage::from_raw(width as u32, height as u32, rgba)?;
        let mut png_bytes = std::io::Cursor::new(Vec::new());
        if img.write_to(&mut png_bytes, image::ImageFormat::Png).is_err() {
            return None;
        }

        let b64 = base64::engine::general_purpose::STANDARD.encode(png_bytes.into_inner());
        Some(format!("data:image/png;base64,{}", b64))
    }
}
