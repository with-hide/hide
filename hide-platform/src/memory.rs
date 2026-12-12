//! Memory: this process's own heap, giving the system back what it freed,
//! the machine's memory pressure as its operating system judges it, how
//! much memory the machine has, and how much of it a new program can have
//! now.
//!
//! An allocator keeps the pages of freed blocks for the next allocation, so
//! a burst of work leaves a resident process holding memory it no longer
//! uses: on macOS a pane holder held about 5 MB more after a 300 MB output
//! flood than before it, 87% of its malloc zone free (PRD
//! engine-bundle-2-pane-holder D-17, B15). [`return_freed`] asks the
//! allocator to hand those pages back, once, when the caller's work has gone
//! quiet; it costs a walk of the heap, so it is never for a per-input path.

use std::io;

/// How hard the machine is pressed for memory, as its operating system
/// judges it ([`pressure`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pressure {
    Normal,
    Warning,
    Critical,
}

/// The machine's memory pressure now, read once with no child process and
/// no wait. Each system answers in its own terms, and none is Hide's guess
/// from free memory:
///
/// - macOS: the kernel's level, the one Activity Monitor draws
///   (`kern.memorystatus_vm_pressure_level`: 1 normal, 2 warning, 4
///   critical).
/// - Linux: pressure stall information, `/proc/pressure/memory`'s ten-second
///   averages: critical when every running task stalled on memory for 10%
///   of them (`full avg10`), warning when some task did (`some avg10`).
///   A machine that is not short reads 0.00 on both; 10% is where waiting
///   on memory starts to be felt, and a ten-second average fits a reader
///   that asks every 15 seconds and holds no trigger open.
/// - Windows: the system's own low and high memory resource notifications:
///   low is critical, high is normal, and between the two is warning. The
///   system sets low at about 32 MB available per 4 GB (64 MB at most) and
///   high at three times that, so Windows says warning only under about
///   200 MB available, much later than macOS does.
///
/// A system without the signal (a Linux kernel built or booted without
/// pressure stall information, another system) answers an error, never
/// `Normal`.
pub fn pressure() -> io::Result<Pressure> {
    pressure::read()
}

/// The machine's physical memory in bytes, read once with no child process:
/// `hw.memsize` on macOS, `sysinfo`'s total RAM on Linux,
/// `GlobalMemoryStatusEx`'s total physical memory on Windows. Another
/// system answers `ErrorKind::Unsupported`, and a zero is an error, never a
/// size.
pub fn total() -> io::Result<u64> {
    let total = size::total()?;
    if total == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the system says the machine has no memory",
        ));
    }
    Ok(total)
}

/// The memory the system can give a new program now without swapping or
/// compressing, in bytes, read once with no child process:
///
/// - macOS: free pages (the kernel's free count, speculative pages included)
///   plus file-backed and purgeable pages, from `host_statistics64`
///   (`HOST_VM_INFO64`), which is Activity Monitor's free memory and cached
///   files; compressed and wired memory count as used.
/// - Linux: `/proc/meminfo`'s `MemAvailable`, the kernel's own estimate. A
///   kernel without it (before 3.14) is an error, never a guess. Inside a
///   container it is the host's figure, not the container's limit.
/// - Windows: `GlobalMemoryStatusEx`'s available physical memory.
///
/// Another system answers `ErrorKind::Unsupported`.
pub fn available() -> io::Result<u64> {
    usage::available()
}

/// Asks the allocator to return the pages its free blocks hold to the
/// system: `malloc_zone_pressure_relief` on macOS, glibc's `malloc_trim` on
/// Linux, `HeapCompact` on the process heap on Windows. What it returned is
/// not counted. A C library without such a call (musl) answers
/// `ErrorKind::Unsupported`.
pub fn return_freed() -> io::Result<()> {
    imp::return_freed()
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::c_void;
    use std::io;

    unsafe extern "C" {
        /// libmalloc: frees the pages of free blocks in `zone`, or every
        /// zone when it is null, until `goal` bytes (0: all it can), and
        /// answers how many bytes it freed.
        fn malloc_zone_pressure_relief(zone: *mut c_void, goal: usize) -> usize;
    }

    pub(super) fn return_freed() -> io::Result<()> {
        // SAFETY: a null zone names every zone; the call takes no lock the
        // caller holds and touches no allocation of the caller's.
        unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
        Ok(())
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod imp {
    use std::io;

    pub(super) fn return_freed() -> io::Result<()> {
        // SAFETY: plain call; 0 keeps no padding at the top of the heap. It
        // answers 1 when it returned memory and 0 when there was none.
        unsafe { libc::malloc_trim(0) };
        Ok(())
    }
}

#[cfg(windows)]
mod imp {
    use std::io;
    use windows_sys::Win32::System::Memory::{GetProcessHeap, HeapCompact};

    pub(super) fn return_freed() -> io::Result<()> {
        // SAFETY: plain calls on this process's own heap, which Rust's
        // allocator uses; `HeapCompact` coalesces its free blocks and
        // decommits the large ones. It answers the largest free block, and
        // 0 with an error only when it failed.
        unsafe {
            let heap = GetProcessHeap();
            if heap.is_null() {
                return Err(io::Error::last_os_error());
            }
            windows_sys::Win32::Foundation::SetLastError(0);
            if HeapCompact(heap, 0) == 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(0) {
                    return Err(error);
                }
            }
        }
        Ok(())
    }
}

#[cfg(not(any(
    target_os = "macos",
    all(target_os = "linux", target_env = "gnu"),
    windows
)))]
mod imp {
    use std::io;

    pub(super) fn return_freed() -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "this C library has no call that returns freed heap pages",
        ))
    }
}

#[cfg(target_os = "macos")]
mod size {
    use std::ffi::c_void;
    use std::io;

    pub(super) fn total() -> io::Result<u64> {
        let mut total: u64 = 0;
        let mut size = std::mem::size_of::<u64>();
        // SAFETY: the name is a NUL-terminated literal, `total` and `size`
        // outlive the call and `size` says how many bytes `total` holds; no
        // new value is written.
        let status = unsafe {
            libc::sysctlbyname(
                c"hw.memsize".as_ptr(),
                (&raw mut total).cast::<c_void>(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if status != 0 {
            return Err(io::Error::last_os_error());
        }
        if size != std::mem::size_of::<u64>() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the kernel answered {size} bytes for the machine's memory"),
            ));
        }
        Ok(total)
    }
}

#[cfg(target_os = "linux")]
mod size {
    use std::io;

    pub(super) fn total() -> io::Result<u64> {
        let mut info = std::mem::MaybeUninit::<libc::sysinfo>::zeroed();
        // SAFETY: `info` is a `sysinfo` the call fills whole.
        if unsafe { libc::sysinfo(info.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call succeeded, so every field is written.
        let info = unsafe { info.assume_init() };
        // `totalram` is a `c_ulong`: u64 on 64-bit Linux, where the
        // conversion does nothing, but u32 on 32-bit Linux, where it widens.
        #[allow(clippy::useless_conversion)]
        let total = u64::from(info.totalram);
        total.checked_mul(u64::from(info.mem_unit)).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "the machine's memory overflows")
        })
    }
}

#[cfg(windows)]
mod size {
    use std::io;
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    pub(super) fn total() -> io::Result<u64> {
        // SAFETY: a zeroed `MEMORYSTATUSEX` with its length set, as the
        // call requires; it fills the rest.
        let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        // SAFETY: `status` outlives the call and says its own length.
        if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(status.ullTotalPhys)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod size {
    use std::io;

    pub(super) fn total() -> io::Result<u64> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "this system has no reader of the machine's memory",
        ))
    }
}

#[cfg(target_os = "macos")]
mod pressure {
    use std::ffi::c_void;
    use std::io;

    use super::Pressure;

    /// `DISPATCH_MEMORYPRESSURE_NORMAL`, `_WARN` and `_CRITICAL`, which the
    /// sysctl answers.
    pub(super) fn from_level(level: i32) -> io::Result<Pressure> {
        match level {
            1 => Ok(Pressure::Normal),
            2 => Ok(Pressure::Warning),
            4 => Ok(Pressure::Critical),
            other => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the kernel's memory pressure level {other} is none of 1, 2 or 4"),
            )),
        }
    }

    pub(super) fn read() -> io::Result<Pressure> {
        let mut level: libc::c_int = 0;
        let mut size = std::mem::size_of::<libc::c_int>();
        // SAFETY: the name is a NUL-terminated literal, `level` and `size`
        // outlive the call and `size` says how many bytes `level` holds; no
        // new value is written.
        let status = unsafe {
            libc::sysctlbyname(
                c"kern.memorystatus_vm_pressure_level".as_ptr(),
                (&raw mut level).cast::<c_void>(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if status != 0 {
            return Err(io::Error::last_os_error());
        }
        if size != std::mem::size_of::<libc::c_int>() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the kernel answered {size} bytes for its memory pressure level"),
            ));
        }
        from_level(level)
    }
}

#[cfg(any(target_os = "linux", test))]
mod meminfo {
    use std::io;

    /// One `/proc/meminfo` field in bytes: `<name>: <n> kB`. A file without
    /// it, or with another unit, is an error.
    fn field(text: &str, name: &str) -> io::Result<u64> {
        let invalid = |what: String| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("/proc/meminfo has {what}"),
            )
        };
        let line = text
            .lines()
            .find(|line| line.split(':').next() == Some(name))
            .ok_or_else(|| invalid(format!("no {name}")))?;
        let mut words = line[name.len() + 1..].split_whitespace();
        let (Some(count), Some("kB"), None) = (words.next(), words.next(), words.next()) else {
            return Err(invalid(format!("{name} not in kB: {line:?}")));
        };
        count
            .parse::<u64>()
            .ok()
            .and_then(|kib| kib.checked_mul(1024))
            .ok_or_else(|| invalid(format!("{name} is {count:?}")))
    }

    /// `MemAvailable`.
    pub(super) fn available(text: &str) -> io::Result<u64> {
        field(text, "MemAvailable")
    }
}

#[cfg(target_os = "linux")]
mod usage {
    use std::io;

    fn meminfo() -> io::Result<String> {
        std::fs::read_to_string("/proc/meminfo")
            .map_err(|error| io::Error::new(error.kind(), format!("/proc/meminfo: {error}")))
    }

    pub(super) fn available() -> io::Result<u64> {
        super::meminfo::available(&meminfo()?)
    }
}

#[cfg(target_os = "macos")]
mod usage {
    use std::io;

    fn page_size() -> io::Result<u64> {
        // SAFETY: plain call.
        let size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        u64::try_from(size)
            .ok()
            .filter(|size| *size > 0)
            .ok_or_else(io::Error::last_os_error)
    }

    unsafe extern "C" {
        /// libSystem: drops one user reference of `name`'s right in `task`.
        fn mach_port_deallocate(
            task: libc::mach_port_t,
            name: libc::mach_port_t,
        ) -> libc::kern_return_t;
    }

    /// This task's send right to the host port: `mach_host_self` adds a
    /// user reference on each call, which the right gives back when it
    /// drops, on every path out of a read.
    pub(super) struct HostPort(pub(super) libc::mach_port_t);

    impl HostPort {
        #[allow(deprecated)] // libc's mach_host_self, which the mach2 crate would only repeat
        pub(super) fn take() -> Self {
            // SAFETY: plain call; it answers a send right this value owns.
            Self(unsafe { libc::mach_host_self() })
        }
    }

    impl Drop for HostPort {
        #[allow(deprecated)] // libc's mach_task_self, which the mach2 crate would only repeat
        fn drop(&mut self) {
            // SAFETY: the right came from `mach_host_self` and is given back
            // once, here; a failure leaves one reference and nothing else.
            unsafe { mach_port_deallocate(libc::mach_task_self(), self.0) };
        }
    }

    pub(super) fn available() -> io::Result<u64> {
        // SAFETY: zeroed is a valid `vm_statistics64`, which the call fills.
        let mut stats: libc::vm_statistics64 = unsafe { std::mem::zeroed() };
        let mut count = libc::HOST_VM_INFO64_COUNT;
        let host = HostPort::take();
        // SAFETY: `stats` and `count` outlive the call and `count` says how
        // many integers `stats` holds; `host` holds the port until it drops.
        let status = unsafe {
            libc::host_statistics64(
                host.0,
                libc::HOST_VM_INFO64,
                (&raw mut stats).cast(),
                &mut count,
            )
        };
        if status != libc::KERN_SUCCESS {
            return Err(io::Error::other(format!(
                "host_statistics64 answered {status}"
            )));
        }
        // The kernel's free count holds the speculative pages already
        // (`vm_stat` prints free as free_count - speculative_count).
        let pages = u64::from(stats.free_count)
            + u64::from(stats.external_page_count)
            + u64::from(stats.purgeable_count);
        pages
            .checked_mul(page_size()?)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "available memory overflows"))
    }
}

#[cfg(windows)]
mod usage {
    use std::io;

    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    pub(super) fn available() -> io::Result<u64> {
        // SAFETY: a zeroed `MEMORYSTATUSEX` with its length set, as the
        // call requires; it fills the rest.
        let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        // SAFETY: `status` outlives the call and says its own length.
        if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(status.ullAvailPhys)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod usage {
    use std::io;

    pub(super) fn available() -> io::Result<u64> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "this system has no reader of its available memory",
        ))
    }
}

#[cfg(any(target_os = "linux", test))]
mod psi {
    use std::io;

    use super::Pressure;

    /// The share of the last ten seconds, in percent, past which a stall
    /// counts (see [`super::pressure`]).
    const STALLED_PERCENT: f64 = 10.0;

    /// The level `/proc/pressure/memory` says: its `some` and `full` lines'
    /// `avg10`. A file without both is an error, not a calm machine.
    pub(super) fn level(text: &str) -> io::Result<Pressure> {
        let average = |kind: &str| -> io::Result<f64> {
            let line = text
                .lines()
                .find(|line| line.split_whitespace().next() == Some(kind))
                .ok_or_else(|| invalid(format!("no `{kind}` line")))?;
            let value = line
                .split_whitespace()
                .find_map(|field| field.strip_prefix("avg10="))
                .ok_or_else(|| invalid(format!("no avg10 on the `{kind}` line")))?;
            value
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite() && *value >= 0.0)
                .ok_or_else(|| invalid(format!("`{kind}` avg10 is {value:?}")))
        };
        let (some, full) = (average("some")?, average("full")?);
        Ok(if full >= STALLED_PERCENT {
            Pressure::Critical
        } else if some >= STALLED_PERCENT {
            Pressure::Warning
        } else {
            Pressure::Normal
        })
    }

    fn invalid(what: String) -> io::Error {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("/proc/pressure/memory has {what}"),
        )
    }
}

#[cfg(target_os = "linux")]
mod pressure {
    use std::io;

    use super::Pressure;

    pub(super) fn read() -> io::Result<Pressure> {
        // A kernel built without pressure stall information has no file; one
        // booted with `psi=0` answers the read with EOPNOTSUPP. Either is the
        // caller's error.
        let text = std::fs::read_to_string("/proc/pressure/memory").map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("this kernel reports no memory pressure (/proc/pressure/memory: {error})"),
            )
        })?;
        super::psi::level(&text)
    }
}

#[cfg(windows)]
mod pressure {
    use std::io;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::Memory::{
        CreateMemoryResourceNotification, HighMemoryResourceNotification,
        LowMemoryResourceNotification, MEMORY_RESOURCE_NOTIFICATION_TYPE,
        QueryMemoryResourceNotification,
    };

    use super::Pressure;

    /// One notification object, closed when the read ends.
    struct Notification(HANDLE);

    impl Drop for Notification {
        fn drop(&mut self) {
            // SAFETY: the handle came from `CreateMemoryResourceNotification`
            // and is closed once, here.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// Whether the system's notification of this kind is signaled now.
    fn signaled(kind: MEMORY_RESOURCE_NOTIFICATION_TYPE) -> io::Result<bool> {
        // SAFETY: plain call; it answers a handle or null with the error set.
        let handle = unsafe { CreateMemoryResourceNotification(kind) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let notification = Notification(handle);
        let mut state = 0;
        // SAFETY: the handle is open for the call and `state` outlives it.
        if unsafe { QueryMemoryResourceNotification(notification.0, &mut state) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(state != 0)
    }

    pub(super) fn read() -> io::Result<Pressure> {
        if signaled(LowMemoryResourceNotification)? {
            return Ok(Pressure::Critical);
        }
        Ok(if signaled(HighMemoryResourceNotification)? {
            Pressure::Normal
        } else {
            Pressure::Warning
        })
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod pressure {
    use std::io;

    use super::Pressure;

    pub(super) fn read() -> io::Result<Pressure> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "this system reports no memory pressure Hide reads",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::Pressure;

    const CALM: &str = "some avg10=0.00 avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n";

    #[test]
    fn linux_pressure_rises_with_the_share_of_time_tasks_stalled_on_memory() {
        let read = |some: &str, full: &str| {
            super::psi::level(&format!(
                "some avg10={some} avg60=1.00 avg300=0.50 total=12345\nfull avg10={full} avg60=0.20 avg300=0.10 total=678\n"
            ))
            .unwrap()
        };
        assert_eq!(super::psi::level(CALM).unwrap(), Pressure::Normal);
        assert_eq!(read("9.99", "0.00"), Pressure::Normal);
        assert_eq!(read("10.00", "0.00"), Pressure::Warning);
        assert_eq!(read("55.20", "9.99"), Pressure::Warning);
        assert_eq!(read("55.20", "10.00"), Pressure::Critical);
    }

    #[test]
    fn a_linux_pressure_file_without_both_averages_is_an_error_not_normal() {
        for text in [
            "",
            "some avg10=0.00 avg60=0.00 avg300=0.00 total=0\n",
            "some avg60=0.00\nfull avg10=0.00\n",
            "some avg10=nan\nfull avg10=0.00\n",
            "some avg10=-1\nfull avg10=0.00\n",
        ] {
            let error = super::psi::level(text).unwrap_err();
            assert_eq!(error.kind(), std::io::ErrorKind::InvalidData, "{text:?}");
        }
    }

    const MEMINFO: &str = "MemTotal:       16303340 kB\nMemFree:          412300 kB\nMemAvailable:    9876544 kB\nBuffers:          102400 kB\nSwapTotal:       2097148 kB\nSwapFree:        1048572 kB\n";

    #[test]
    fn linux_available_memory_comes_from_meminfo_in_bytes() {
        assert_eq!(
            super::meminfo::available(MEMINFO).unwrap(),
            9_876_544 * 1024
        );
    }

    #[test]
    fn a_meminfo_without_mem_available_or_in_another_unit_is_an_error_not_a_guess() {
        // A kernel before 3.14 has no MemAvailable: never estimated from MemFree.
        for text in [
            "MemTotal: 2048 kB\nMemFree: 1024 kB\n",
            "MemAvailable: 12 MB\n",
            "MemAvailable: lots kB\n",
            "MemAvailable:\n",
        ] {
            let error = super::meminfo::available(text).unwrap_err();
            assert_eq!(error.kind(), std::io::ErrorKind::InvalidData, "{text:?}");
        }
    }

    /// Each read takes the host port and gives it back: the task's count of
    /// send references to it stays where it was however often it reads.
    #[cfg(target_os = "macos")]
    #[test]
    #[allow(deprecated)] // libc's mach_task_self, which the mach2 crate would only repeat
    fn reading_available_memory_on_macos_keeps_no_host_port_reference() {
        unsafe extern "C" {
            fn mach_port_get_refs(
                task: libc::mach_port_t,
                name: libc::mach_port_t,
                right: u32,
                refs: *mut u32,
            ) -> libc::kern_return_t;
        }
        // MACH_PORT_RIGHT_SEND.
        const SEND: u32 = 0;
        let refs = || {
            let host = super::usage::HostPort::take();
            let mut refs = 0;
            // SAFETY: `refs` outlives the call; the port is held by `host`.
            let status =
                unsafe { mach_port_get_refs(libc::mach_task_self(), host.0, SEND, &mut refs) };
            assert_eq!(status, libc::KERN_SUCCESS);
            refs
        };
        let before = refs();
        for _ in 0..8 {
            super::available().unwrap();
        }
        assert_eq!(refs(), before);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_macos_level_the_kernel_does_not_define_is_an_error_not_normal() {
        assert_eq!(super::pressure::from_level(1).unwrap(), Pressure::Normal);
        assert_eq!(super::pressure::from_level(2).unwrap(), Pressure::Warning);
        assert_eq!(super::pressure::from_level(4).unwrap(), Pressure::Critical);
        for level in [0, 3, 8, -1] {
            assert!(super::pressure::from_level(level).is_err(), "{level}");
        }
    }
}
