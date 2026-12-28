//! Zero-subprocess macOS input source switching via Carbon Text Input Sources API.

/// Preferred ASCII layout IDs when auto-detecting the default English input source.
const PREFERRED_ASCII_IDS: &[&str] = &["com.apple.keylayout.ABC", "com.apple.keylayout.US"];

/// Choose the best English input source ID from a list of ASCII-capable source IDs.
pub fn pick_preferred_ascii_id(candidates: &[String]) -> Option<String> {
    for preferred in PREFERRED_ASCII_IDS {
        if let Some(found) = candidates.iter().find(|id| id.as_str() == *preferred) {
            return Some(found.clone());
        }
    }
    candidates.first().cloned()
}

#[cfg(target_os = "macos")]
mod platform {
    use std::{
        ffi::{CStr, c_char, c_void},
        ptr,
    };

    type CFTypeRef = *const c_void;
    type CFArrayRef = *const c_void;
    type CFBooleanRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CFStringRef = *const c_void;
    type TISInputSourceRef = *const c_void;
    type CFIndex = isize;
    type CFStringEncoding = u32;
    type OSStatus = i32;

    const K_CF_STRING_ENCODING_UTF8: CFStringEncoding = 0x0800_0100;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFArrayGetCount(array: CFArrayRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(array: CFArrayRef, idx: CFIndex) -> CFTypeRef;
        fn CFBooleanGetValue(boolean: CFBooleanRef) -> bool;
        fn CFDictionaryCreate(
            allocator: CFTypeRef,
            keys: *const CFTypeRef,
            values: *const CFTypeRef,
            num_values: CFIndex,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> CFDictionaryRef;
        fn CFRelease(cf: CFTypeRef);
        fn CFStringCreateWithCString(
            alloc: CFTypeRef,
            c_str: *const c_char,
            encoding: CFStringEncoding,
        ) -> CFStringRef;
        fn CFStringGetCString(
            the_string: CFStringRef,
            buffer: *mut c_char,
            buffer_size: CFIndex,
            encoding: CFStringEncoding,
        ) -> bool;
        fn CFStringGetLength(the_string: CFStringRef) -> CFIndex;
        fn CFStringGetMaximumSizeForEncoding(
            length: CFIndex,
            encoding: CFStringEncoding,
        ) -> CFIndex;
        fn CFRunLoopRunInMode(
            mode: CFStringRef,
            seconds: f64,
            return_after_source_handled: bool,
        ) -> i32;

        static kCFBooleanTrue: CFBooleanRef;
        static kCFRunLoopDefaultMode: CFStringRef;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
    }

    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        fn TISCopyCurrentKeyboardInputSource() -> TISInputSourceRef;
        fn TISCreateInputSourceList(
            properties: CFDictionaryRef,
            include_all_installed: bool,
        ) -> CFArrayRef;
        fn TISGetInputSourceProperty(
            input_source: TISInputSourceRef,
            property_key: CFStringRef,
        ) -> CFTypeRef;
        fn TISSelectInputSource(input_source: TISInputSourceRef) -> OSStatus;

        static kTISPropertyInputSourceID: CFStringRef;
        static kTISPropertyInputSourceIsASCIICapable: CFStringRef;
        static kTISPropertyInputSourceIsSelectCapable: CFStringRef;
        static kTISPropertyInputSourceCategory: CFStringRef;
        static kTISCategoryKeyboardInputSource: CFStringRef;
    }

    struct CfOwned(CFTypeRef);

    impl Drop for CfOwned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) };
            }
        }
    }

    unsafe fn cf_string_to_rust(cf_str: CFStringRef) -> Option<String> {
        if cf_str.is_null() {
            return None;
        }
        let len = unsafe { CFStringGetLength(cf_str) };
        let max_bytes =
            unsafe { CFStringGetMaximumSizeForEncoding(len, K_CF_STRING_ENCODING_UTF8) };
        let cap = usize::try_from(max_bytes).ok()?.saturating_add(1);
        let mut buf: Vec<u8> = vec![0; cap];
        let ok = unsafe {
            CFStringGetCString(
                cf_str,
                buf.as_mut_ptr().cast::<c_char>(),
                CFIndex::try_from(buf.len()).ok()?,
                K_CF_STRING_ENCODING_UTF8,
            )
        };
        if !ok {
            return None;
        }
        let cstr = CStr::from_bytes_until_nul(&buf).ok()?;
        cstr.to_str().ok().map(str::to_string)
    }

    unsafe fn cf_bool_prop(source: TISInputSourceRef, key: CFStringRef) -> bool {
        let val = unsafe { TISGetInputSourceProperty(source, key) };
        if val.is_null() {
            return false;
        }
        unsafe { CFBooleanGetValue(val) }
    }

    unsafe fn source_id(source: TISInputSourceRef) -> Option<String> {
        let val = unsafe { TISGetInputSourceProperty(source, kTISPropertyInputSourceID) };
        unsafe { cf_string_to_rust(val) }
    }

    fn pump_run_loop(seconds: f64) {
        unsafe {
            let _ = CFRunLoopRunInMode(kCFRunLoopDefaultMode, seconds, false);
        }
    }

    pub fn current_source_id() -> Option<String> {
        // Flush pending HIToolbox/TIS IPC messages so the returned source is not stale.
        pump_run_loop(0.0);
        let current = CfOwned(unsafe { TISCopyCurrentKeyboardInputSource() });
        if current.0.is_null() {
            return None;
        }
        unsafe { source_id(current.0) }
    }

    pub fn list_ascii_source_ids() -> Vec<String> {
        let keys = [unsafe { kTISPropertyInputSourceCategory }];
        let values = [unsafe { kTISCategoryKeyboardInputSource }];
        let dict = CfOwned(unsafe {
            CFDictionaryCreate(
                ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                1,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            )
        });
        if dict.0.is_null() {
            return Vec::new();
        }
        let list = CfOwned(unsafe { TISCreateInputSourceList(dict.0, false) });
        if list.0.is_null() {
            return Vec::new();
        }
        let count = unsafe { CFArrayGetCount(list.0) };
        let mut ids = Vec::new();
        for idx in 0..count {
            let src = unsafe { CFArrayGetValueAtIndex(list.0, idx) };
            if src.is_null() {
                continue;
            }
            let selectable = unsafe { cf_bool_prop(src, kTISPropertyInputSourceIsSelectCapable) };
            let ascii = unsafe { cf_bool_prop(src, kTISPropertyInputSourceIsASCIICapable) };
            if selectable && ascii {
                if let Some(id) = unsafe { source_id(src) } {
                    ids.push(id);
                }
            }
        }
        ids
    }

    pub fn select_source_by_id(id: &str) -> bool {
        let Ok(c_id) = std::ffi::CString::new(id) else {
            return false;
        };
        let cf_id = CfOwned(unsafe {
            CFStringCreateWithCString(ptr::null(), c_id.as_ptr(), K_CF_STRING_ENCODING_UTF8)
        });
        if cf_id.0.is_null() {
            return false;
        }
        let keys = [unsafe { kTISPropertyInputSourceID }];
        let values = [cf_id.0];
        let dict = CfOwned(unsafe {
            CFDictionaryCreate(
                ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                1,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            )
        });
        if dict.0.is_null() {
            return false;
        }
        let list = CfOwned(unsafe { TISCreateInputSourceList(dict.0, false) });
        if list.0.is_null() || unsafe { CFArrayGetCount(list.0) } == 0 {
            return false;
        }
        let src = unsafe { CFArrayGetValueAtIndex(list.0, 0) };
        if src.is_null() {
            return false;
        }
        let _ = unsafe { kCFBooleanTrue };
        let status = unsafe { TISSelectInputSource(src) };
        pump_run_loop(0.0);
        status == 0
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    pub fn current_source_id() -> Option<String> {
        None
    }

    pub fn list_ascii_source_ids() -> Vec<String> {
        Vec::new()
    }

    pub fn select_source_by_id(_id: &str) -> bool {
        false
    }
}

pub fn current_source_id() -> Option<String> {
    platform::current_source_id()
}

pub fn detect_ascii_source_id() -> Option<String> {
    let candidates = platform::list_ascii_source_ids();
    pick_preferred_ascii_id(&candidates)
}

pub fn select_source_by_id(id: &str) -> bool {
    platform::select_source_by_id(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_preferred_ascii_id_prefers_abc_then_us_then_first() {
        let with_abc = vec![
            "com.apple.keylayout.US".into(),
            "com.apple.keylayout.ABC".into(),
        ];
        assert_eq!(
            pick_preferred_ascii_id(&with_abc).as_deref(),
            Some("com.apple.keylayout.ABC")
        );

        let with_us = vec![
            "com.apple.keylayout.British".into(),
            "com.apple.keylayout.US".into(),
        ];
        assert_eq!(
            pick_preferred_ascii_id(&with_us).as_deref(),
            Some("com.apple.keylayout.US")
        );

        let other = vec!["com.apple.keylayout.British".into()];
        assert_eq!(
            pick_preferred_ascii_id(&other).as_deref(),
            Some("com.apple.keylayout.British")
        );

        assert_eq!(pick_preferred_ascii_id(&[]), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_queries_current_and_ascii_source() {
        let _ = current_source_id();
        let _ = detect_ascii_source_id();
    }
}
