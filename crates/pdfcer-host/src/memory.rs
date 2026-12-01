//! Physical memory per platform.

/// This machine's physical memory in bytes, or `None` where it cannot be
/// read. On Linux a cgroup memory limit (v2 `memory.max`, v1
/// `memory.limit_in_bytes`) lowers it, so a container's budget follows the
/// container rather than the host.
#[must_use]
pub fn physical_memory_bytes() -> Option<u64> {
    platform()
}

/// `MemTotal` from `/proc/meminfo` text, in bytes.
///
/// ```
/// let text = "MemTotal:       16314820 kB\nMemFree: 1 kB\n";
/// assert_eq!(pdfcer_host::parse_meminfo_total(text), Some(16_314_820 * 1024));
/// ```
#[must_use]
pub fn parse_meminfo_total(text: &str) -> Option<u64> {
    let line = text.lines().find_map(|l| l.strip_prefix("MemTotal:"))?;
    let mut words = line.split_whitespace();
    let n: u64 = words.next()?.parse().ok()?;
    match words.next() {
        Some("kB") => n.checked_mul(1024),
        None => Some(n),
        Some(_) => None,
    }
}

/// A cgroup memory limit file's contents in bytes; `None` for `max` (no
/// limit), zero, or anything unreadable.
///
/// ```
/// assert_eq!(pdfcer_host::parse_cgroup_limit("2147483648\n"), Some(2 << 30));
/// assert_eq!(pdfcer_host::parse_cgroup_limit("max\n"), None);
/// ```
#[must_use]
pub fn parse_cgroup_limit(text: &str) -> Option<u64> {
    text.trim().parse().ok().filter(|&n| n > 0)
}

#[cfg(target_os = "linux")]
fn platform() -> Option<u64> {
    let read = |p: &str| std::fs::read_to_string(p).ok();
    let total = parse_meminfo_total(&read("/proc/meminfo")?)?;
    let cgroup = [
        "/sys/fs/cgroup/memory.max",
        "/sys/fs/cgroup/memory/memory.limit_in_bytes",
    ]
    .iter()
    .find_map(|p| read(p).as_deref().and_then(parse_cgroup_limit));
    Some(cgroup.map_or(total, |c| c.min(total)))
}

#[cfg(windows)]
#[allow(unsafe_code)] // One Win32 call over a stack struct.
fn platform() -> Option<u64> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: u32::try_from(std::mem::size_of::<MEMORYSTATUSEX>()).ok()?,
        ..MEMORYSTATUSEX::default()
    };
    // SAFETY: `status` is a live, correctly sized MEMORYSTATUSEX with
    // `dwLength` set, as GlobalMemoryStatusEx requires.
    unsafe { GlobalMemoryStatusEx(&raw mut status) }.ok()?;
    Some(status.ullTotalPhys).filter(|&n| n > 0)
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)] // One sysctl call into a stack u64.
fn platform() -> Option<u64> {
    let mut bytes: u64 = 0;
    let mut len = std::mem::size_of::<u64>();
    // SAFETY: the name is NUL-terminated; `bytes` and `len` are live and
    // `len` is the size of the buffer `bytes` points to.
    let rc = unsafe {
        libc::sysctlbyname(
            c"hw.memsize".as_ptr(),
            (&raw mut bytes).cast(),
            &raw mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    (rc == 0 && bytes > 0).then_some(bytes)
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
fn platform() -> Option<u64> {
    None
}
