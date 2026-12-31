//! Whether the machine is awake for its user, or only up for a moment of its
//! own while it sleeps.
//!
//! A sleeping machine wakes by itself: a Mac for maintenance, for seconds at
//! a time and with its screen off (a dark wake), a Windows PC for a wake
//! timer or the network. Programs run in such a moment as at any other, and
//! work begun in it stops with the next sleep, often before it reached the
//! network.

use std::io;

/// Whether the machine is awake for its user now, read once with no child
/// process and no wait. Each system answers in its own terms:
///
/// - macOS: the kernel's power root says which capabilities the system woke
///   with (`System Capabilities`, the figure `pmset -g systemstate` words).
///   A dark wake has no graphics; a full wake keeps them while the display
///   sleeps, and with no display at all.
/// - Windows: the PC woke by itself and nobody has used it since
///   (`IsSystemResumeAutomatic`).
/// - Linux: always, since a resume there is the whole system's. The moments
///   systemd wakes a machine for on its way from suspend to hibernation run
///   nothing of a user's (systemd 256 and later keep the user's sessions
///   frozen through them).
///
/// A Mac whose power root does not say, and another system, is an error,
/// never a guess.
pub fn awake_for_user() -> io::Result<bool> {
    imp::awake_for_user()
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::{CStr, c_char, c_void};
    use std::io;

    /// `kIOPMSystemCapabilityGraphics` (`IOKit/pwr_mgt/IOPM.h`).
    const GRAPHICS: i64 = 0x02;
    /// `kCFStringEncodingUTF8` and `kCFNumberSInt64Type`.
    const UTF8: u32 = 0x0800_0100;
    const SINT64: isize = 4;

    type CfRef = *const c_void;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(allocator: CfRef, text: *const c_char, encoding: u32)
        -> CfRef;
        fn CFGetTypeID(value: CfRef) -> usize;
        fn CFNumberGetTypeID() -> usize;
        fn CFNumberGetValue(number: CfRef, kind: isize, value: *mut c_void) -> u8;
        fn CFRelease(value: CfRef);
    }

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOServiceMatching(name: *const c_char) -> CfRef;
        /// Takes over the reference to `matching`.
        fn IOServiceGetMatchingService(port: u32, matching: CfRef) -> u32;
        fn IORegistryEntryCreateCFProperty(
            entry: u32,
            key: CfRef,
            allocator: CfRef,
            options: u32,
        ) -> CfRef;
        fn IOObjectRelease(object: u32) -> i32;
    }

    pub(super) fn awake_for_user() -> io::Result<bool> {
        capabilities().map(awake)
    }

    pub(super) fn awake(capabilities: i64) -> bool {
        capabilities & GRAPHICS != 0
    }

    fn capabilities() -> io::Result<i64> {
        const ROOT: &CStr = c"IOPMrootDomain";
        const KEY: &CStr = c"System Capabilities";
        let unread = |what: &str| io::Error::new(io::ErrorKind::NotFound, what.to_owned());
        // SAFETY: both names are NUL-terminated; a null allocator is the
        // default one; `IOServiceGetMatchingService` takes the matching
        // dictionary's reference whatever it answers; and every other
        // reference made here is released once.
        unsafe {
            let matching = IOServiceMatching(ROOT.as_ptr());
            if matching.is_null() {
                return Err(unread("the power root cannot be asked for"));
            }
            let root = IOServiceGetMatchingService(0, matching);
            if root == 0 {
                return Err(unread("the system has no power root"));
            }
            let key = CFStringCreateWithCString(std::ptr::null(), KEY.as_ptr(), UTF8);
            let value = if key.is_null() {
                std::ptr::null()
            } else {
                let value = IORegistryEntryCreateCFProperty(root, key, std::ptr::null(), 0);
                CFRelease(key);
                value
            };
            IOObjectRelease(root);
            if value.is_null() {
                return Err(unread(
                    "the power root does not say what the system woke with",
                ));
            }
            let mut read = 0i64;
            let number = CFGetTypeID(value) == CFNumberGetTypeID()
                && CFNumberGetValue(value, SINT64, (&raw mut read).cast()) != 0;
            CFRelease(value);
            if number {
                Ok(read)
            } else {
                Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "what the system woke with is not a number",
                ))
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::awake;

        /// The figures macOS publishes (`pmset -g log` letters them): a
        /// full wake has the processor, graphics, audio and the network
        /// (`[CDNVA]`), a dark wake the processor and mostly the network
        /// (`[CDN]`).
        #[test]
        fn a_dark_wake_is_no_wake_for_the_user() {
            assert!(awake(0b1111));
            assert!(!awake(0b1001));
            assert!(!awake(0b0001));
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::io;

    pub(super) fn awake_for_user() -> io::Result<bool> {
        // SAFETY: the call takes nothing and only reads.
        let by_itself = unsafe { windows_sys::Win32::System::Power::IsSystemResumeAutomatic() };
        Ok(by_itself == 0)
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::io;

    pub(super) fn awake_for_user() -> io::Result<bool> {
        Ok(true)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod imp {
    use std::io;

    pub(super) fn awake_for_user() -> io::Result<bool> {
        Err(io::ErrorKind::Unsupported.into())
    }
}
