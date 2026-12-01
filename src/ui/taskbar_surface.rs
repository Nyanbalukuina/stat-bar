use super::{Canvas, Draw};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, SIZE},
    Graphics::Gdi::*,
    System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
    UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow},
};

pub fn foreground() -> u8 {
    let mut light = 0u32;
    let mut size = size_of::<u32>() as u32;
    let path = windows::core::w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let key = windows::core::w!("SystemUsesLightTheme");
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            path.as_ptr(),
            key.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut light).cast(),
            &mut size,
        )
    };
    if status == 0 && light != 0 { 24 } else { 255 }
}

pub fn draw(window: HWND, canvas: &Canvas, size: SIZE, lines: &[Draw], foreground: u8) -> bool {
    let Some(surface) = Surface::new(canvas.dc, size) else {
        return false;
    };
    let pixels =
        unsafe { std::slice::from_raw_parts_mut(surface.bits, (size.cx * size.cy) as usize) };
    pixels.fill(0);
    canvas.draw_lines(surface.dc, lines);
    unsafe { GdiFlush() };
    for pixel in pixels {
        *pixel = alpha_pixel(*pixel, foreground);
    }
    let origin = POINT::default();
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    unsafe {
        UpdateLayeredWindow(
            window,
            null_mut(),
            null(),
            &size,
            surface.dc,
            &origin,
            0,
            &blend,
            ULW_ALPHA,
        ) != 0
    }
}

fn alpha_pixel(mask: u32, foreground: u8) -> u32 {
    let [blue, green, red, _] = mask.to_le_bytes();
    let alpha = (u32::from(red) + u32::from(green) + u32::from(blue)).div_ceil(3);
    let color = (u32::from(foreground) * alpha + 127) / 255;
    (alpha << 24) | (color * 0x00010101)
}

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u32,
}

impl Surface {
    fn new(compatible: HDC, size: SIZE) -> Option<Self> {
        let width = size.cx;
        let height = size.cy;
        if width <= 0 || height <= 0 || width.checked_mul(height).is_none() {
            return None;
        }
        let dc = unsafe { CreateCompatibleDC(compatible) };
        if dc.is_null() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bitmap =
            unsafe { CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
        if bitmap.is_null() || bits.is_null() {
            unsafe {
                DeleteObject(bitmap);
                DeleteDC(dc);
            }
            return None;
        }
        let previous = unsafe { SelectObject(dc, bitmap) };
        if previous.is_null() {
            unsafe {
                DeleteObject(bitmap);
                DeleteDC(dc);
            }
            return None;
        }
        Some(Self {
            dc,
            bitmap,
            previous,
            bits: bits.cast(),
        })
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_mask_preserves_transparent_background_and_edge_alpha() {
        assert_eq!(alpha_pixel(0, 255), 0);
        assert_eq!(alpha_pixel(0x00ffffff, 255), 0xffffffff);
        assert_eq!(alpha_pixel(0x00808080, 255), 0x80808080);
        assert_eq!(alpha_pixel(0x00808080, 24), 0x800c0c0c);
    }
}
