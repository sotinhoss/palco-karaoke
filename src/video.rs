use slint::Image;

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod native {
    use super::*;
    use slint::{Rgb8Pixel, SharedPixelBuffer};
    use std::{
        ffi::{c_char, c_void, CString},
        ptr::NonNull,
    };

    extern "C" {
        fn palco_open() -> *mut c_void;
        fn palco_close(p: *mut c_void);
        fn palco_command(p: *mut c_void, args: *const *const c_char) -> i32;
        fn palco_number(p: *mut c_void, key: *const c_char) -> f64;
        fn palco_end(p: *mut c_void) -> i32;
        fn palco_frame(p: *mut c_void, pixels: *mut u32, w: i32, h: i32) -> i32;
    }

    pub struct Video {
        handle: NonNull<c_void>,
        pixels: Vec<u32>,
    }

    impl Video {
        const WIDTH: u32 = 960;
        const HEIGHT: u32 = 540;

        pub fn new() -> Option<Self> {
            Some(Self {
                handle: NonNull::new(unsafe { palco_open() })?,
                pixels: vec![0; (Self::WIDTH * Self::HEIGHT) as usize],
            })
        }

        pub fn command(&self, arguments: &[&str]) -> bool {
            let Ok(strings) = arguments
                .iter()
                .map(|s| CString::new(*s))
                .collect::<Result<Vec<_>, _>>()
            else {
                return false;
            };
            let pointers: Vec<_> = strings
                .iter()
                .map(|s| s.as_ptr())
                .chain([std::ptr::null()])
                .collect();
            unsafe { palco_command(self.handle.as_ptr(), pointers.as_ptr()) >= 0 }
        }

        pub fn number(&self, key: &str) -> f64 {
            let key = CString::new(key).expect("nome de propriedade interno");
            unsafe { palco_number(self.handle.as_ptr(), key.as_ptr()) }
        }

        pub fn end(&self) -> i32 {
            unsafe { palco_end(self.handle.as_ptr()) }
        }

        pub fn frame(&mut self) -> Option<Image> {
            let rendered = unsafe {
                palco_frame(
                    self.handle.as_ptr(),
                    self.pixels.as_mut_ptr(),
                    Self::WIDTH as i32,
                    Self::HEIGHT as i32,
                )
            };
            if rendered == 0 {
                return None;
            }
            let mut buffer = SharedPixelBuffer::<Rgb8Pixel>::new(Self::WIDTH, Self::HEIGHT);
            for (dest, source) in buffer.make_mut_slice().iter_mut().zip(&self.pixels) {
                let [r, g, b, _] = source.to_ne_bytes();
                *dest = Rgb8Pixel { r, g, b };
            }
            Some(Image::from_rgb8(buffer))
        }
    }

    impl Drop for Video {
        fn drop(&mut self) {
            unsafe { palco_close(self.handle.as_ptr()) }
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub use native::Video;

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub struct Video;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
impl Video {
    pub fn new() -> Option<Self> {
        None
    }
    pub fn command(&self, _: &[&str]) -> bool {
        false
    }
    pub fn number(&self, _: &str) -> f64 {
        -1.0
    }
    pub fn end(&self) -> i32 {
        0
    }
    pub fn frame(&mut self) -> Option<Image> {
        None
    }
}
