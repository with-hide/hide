//! Whether the machine is awake for its user, and if not, how long it has
//! been up since it last slept.
//!
//! A sleeping machine wakes by itself: a Mac for maintenance, for seconds at
//! a time and with its screen off (a dark wake), a Windows PC for a wake
//! timer or the network. Programs run in such a moment as at any other, and
//! work begun in it stops with the next sleep, often before it reached the
//! network. The system marks a machine that stays up with nobody there the
//! same way, a Mac kept from sleep with its lid closed or a PC that goes on
//! after such a wake: only the time it has been up tells the two apart.

use std::io;
use std::time::Duration;

/// How the machine is awake now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Awake {
    /// For its user.
    ForUser,
    /// With nobody it is awake for, and up this long since it last slept, or
    /// since it started if it never did.
    Unattended { up: Duration },
}

/// How the machine is awake now, read once with no child process and no
/// wait. Each system answers in its own terms:
///
/// - macOS: the kernel's power root says what the system runs with now
///   (`System Capabilities`, the figure `pmset -g systemstate` words). A dark
///   wake has no graphics; a full wake keeps them while the display sleeps,
///   and with no display at all. The kernel notes the time as it leaves each
///   sleep, a dark wake's too (`kern.wake_abs_time`).
/// - Windows: the PC woke by itself and nobody has used it since
///   (`IsSystemResumeAutomatic`), and when it last woke (`LastWakeTime`).
/// - Linux: always for its user, since a resume there is the whole system's.
///   The moments systemd wakes a machine for on its way from suspend to
///   hibernation run nothing of a user's (systemd 256 and later keep the
///   user's sessions frozen through them).
///
/// A Mac whose power root does not say, and another system, is an error,
/// never a guess.
pub fn awake() -> io::Result<Awake> {
    imp::awake()
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::{CStr, c_char, c_void};
    use std::io;
    use std::time::Duration;

    use super::Awake;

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

    /// `mach_timebase_info_data_t` (`mach/mach_time.h`): a tick of
    /// `mach_absolute_time` is `numer / denom` nanoseconds.
    #[repr(C)]
    pub(super) struct Timebase {
        pub(super) numer: u32,
        pub(super) denom: u32,
    }

    unsafe extern "C" {
        /// The ticks the machine has been up, which stand still while it
        /// sleeps.
        fn mach_absolute_time() -> u64;
        fn mach_timebase_info(info: *mut Timebase) -> i32;
    }

    pub(super) fn awake() -> io::Result<Awake> {
        if for_user(capabilities()?) {
            return Ok(Awake::ForUser);
        }
        let mut base = Timebase { numer: 0, denom: 0 };
        // SAFETY: the call fills the one structure it is handed.
        if unsafe { mach_timebase_info(&raw mut base) } != 0 || base.denom == 0 {
            return Err(io::Error::other(
                "the system does not say how long a tick is",
            ));
        }
        let woke = woke_at()?;
        // SAFETY: the call takes nothing and only reads.
        let now = unsafe { mach_absolute_time() };
        Ok(Awake::Unattended {
            up: up(now, woke, &base),
        })
    }

    pub(super) fn for_user(capabilities: i64) -> bool {
        capabilities & GRAPHICS != 0
    }

    pub(super) fn up(now: u64, woke: u64, base: &Timebase) -> Duration {
        let ticks = u128::from(now.saturating_sub(woke));
        let nanoseconds = ticks * u128::from(base.numer) / u128::from(base.denom);
        Duration::from_nanos(u64::try_from(nanoseconds).unwrap_or(u64::MAX))
    }

    /// When the machine last left a sleep, in ticks; zero if it never slept.
    pub(super) fn woke_at() -> io::Result<u64> {
        let mut woke = 0_u64;
        let mut size = std::mem::size_of_val(&woke);
        // SAFETY: the name is NUL-terminated and `woke` holds the `size`
        // bytes the kernel may write.
        let read = unsafe {
            libc::sysctlbyname(
                c"kern.wake_abs_time".as_ptr(),
                (&raw mut woke).cast(),
                &raw mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if read == 0 {
            Ok(woke)
        } else {
            Err(io::Error::last_os_error())
        }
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
        use std::time::Duration;

        use super::{Timebase, for_user, mach_absolute_time, up, woke_at};

        /// The figures macOS publishes (`pmset -g log` letters them): a
        /// full wake has the processor, graphics, audio and the network
        /// (`[CDNVA]`), a dark wake the processor and mostly the network
        /// (`[CDN]`).
        #[test]
        fn a_dark_wake_is_no_wake_for_the_user() {
            assert!(for_user(0b1111));
            assert!(!for_user(0b1001));
            assert!(!for_user(0b0001));
        }

        /// The kernel's ticks on an Apple silicon Mac are 125/3 ns, and it
        /// says when it last woke on the clock its time up is read from,
        /// whether or not it ever slept.
        #[test]
        fn the_time_up_counts_from_the_last_wake() {
            let base = Timebase {
                numer: 125,
                denom: 3,
            };
            assert_eq!(up(96_000_000, 24_000_000, &base), Duration::from_secs(3));
            assert_eq!(up(24_000_000, 24_000_001, &base), Duration::ZERO);
            let woke = woke_at().expect("the kernel notes its last wake");
            // SAFETY: the call takes nothing and only reads.
            assert!(woke <= unsafe { mach_absolute_time() });
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::io;
    use std::time::Duration;

    use windows_sys::Win32::System::Power::{
        CallNtPowerInformation, IsSystemResumeAutomatic, LastWakeTime,
    };
    use windows_sys::Win32::System::WindowsProgramming::QueryInterruptTime;

    use super::Awake;

    pub(super) fn awake() -> io::Result<Awake> {
        // SAFETY: the call takes nothing and only reads.
        if unsafe { IsSystemResumeAutomatic() } == 0 {
            return Ok(Awake::ForUser);
        }
        up().map(|up| Awake::Unattended { up })
    }

    /// The time since the PC last woke, or since it started if it never
    /// slept: both figures count 100 ns from the start, sleep included.
    pub(super) fn up() -> io::Result<Duration> {
        let mut woke = 0_u64;
        let mut now = 0_u64;
        // SAFETY: this level takes no input and writes one `u64`, whose size
        // the call is told; the clock's read writes one too.
        let status = unsafe {
            QueryInterruptTime(&raw mut now);
            CallNtPowerInformation(
                LastWakeTime,
                std::ptr::null(),
                0,
                (&raw mut woke).cast(),
                size_of::<u64>() as u32,
            )
        };
        if status != 0 {
            return Err(io::Error::other(format!(
                "Windows does not say when it last woke ({status:#x})"
            )));
        }
        Ok(Duration::from_micros(now.saturating_sub(woke) / 10))
    }

    #[cfg(test)]
    mod tests {
        /// Windows says when it last woke whether or not it ever slept, on
        /// the clock its time up is read from.
        #[test]
        fn the_time_up_is_read_from_the_last_wake() {
            assert!(!super::up().expect("Windows says when it woke").is_zero());
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::io;

    pub(super) fn awake() -> io::Result<super::Awake> {
        Ok(super::Awake::ForUser)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod imp {
    use std::io;

    pub(super) fn awake() -> io::Result<super::Awake> {
        Err(io::ErrorKind::Unsupported.into())
    }
}
