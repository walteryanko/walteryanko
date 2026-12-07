//! Local hardware evidence. No network, telemetry or device identifiers.
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    time::{SystemTime, UNIX_EPOCH},
};
pub const ENGINE_REVISION: &str = "color-turbo-1";
// Scheduling policy changes must not invalidate deterministic cached audio.
pub const PROFILE_REVISION: u32 = 2;
pub const RESERVE_MB: u64 = 1408;
pub const WORKER_MB: u64 = 1152;
const MIB: u64 = 1024 * 1024;
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CpuFeatures {
    pub sse2: bool,
    pub avx2: bool,
    pub fma: bool,
    pub avx512: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HardwareProfile {
    pub profile_version: u32,
    pub engine_revision: String,
    pub measured_at: u64,
    pub os: String,
    pub architecture: String,
    pub cpu: String,
    pub vendor: String,
    pub physical_cores: Option<usize>,
    pub logical_cores: usize,
    pub effective_cores: usize,
    pub memory_total_mb: Option<u64>,
    pub memory_available_mb: Option<u64>,
    pub features: CpuFeatures,
    pub gpu_devices: Vec<String>,
    #[serde(default)]
    pub gpu_memory_mb: Option<u64>,
    pub gpu_backend_available: bool,
    pub recommended_worker_count: usize,
    pub recommended_internal_threads: usize,
    pub recommendation_source: String,
}
pub fn worker_budget(
    physical: Option<usize>,
    effective: usize,
    available_mb: Option<u64>,
) -> usize {
    let (cpu, memory) = worker_limits(physical, effective, available_mb);
    cpu.min(memory).clamp(1, 4)
}
/// One logical slot is reserved for the UI, while heavy workers never exceed
/// physical cores. A 2C/4T CPU can therefore use 2 workers instead of always 1.
/// This is admission capacity, not a claim that SMT doubles neural throughput.
pub fn worker_limits(physical: Option<usize>, effective: usize, available_mb: Option<u64>) -> (usize, usize) {
    let cpu = physical.unwrap_or(1).max(1).min(effective.saturating_sub(1).max(1)).min(4);
    let memory = (available_mb.unwrap_or(0).saturating_sub(RESERVE_MB) / WORKER_MB).clamp(1, 4) as usize;
    (cpu, memory)
}

pub fn cpu_features() -> CpuFeatures {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        CpuFeatures {
            sse2: std::is_x86_feature_detected!("sse2"),
            avx2: std::is_x86_feature_detected!("avx2"),
            fma: std::is_x86_feature_detected!("fma"),
            avx512: std::is_x86_feature_detected!("avx512f"),
        }
    }
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    {
        CpuFeatures::default()
    }
}
fn identity() -> (String, String) {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::x86_64::__cpuid;
        let v = __cpuid(0);
        let vendor = [
            v.ebx.to_le_bytes(),
            v.edx.to_le_bytes(),
            v.ecx.to_le_bytes(),
        ]
        .concat();
        let mut brand = vec![];
        if __cpuid(0x80000000).eax >= 0x80000004 {
            for leaf in 0x80000002..=0x80000004 {
                let c = __cpuid(leaf);
                for v in [c.eax, c.ebx, c.ecx, c.edx] {
                    brand.extend(v.to_le_bytes());
                }
            }
        }
        return (
            String::from_utf8_lossy(&brand)
                .trim_matches(char::from(0))
                .trim()
                .to_string(),
            String::from_utf8_lossy(&vendor).into(),
        );
    }
    #[allow(unreachable_code)]
    (std::env::consts::ARCH.into(), "unknown".into())
}
#[cfg(target_os = "linux")]
fn platform() -> (String, Option<usize>, usize, Option<u64>, Option<u64>) {
    let info = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let logical = info
        .lines()
        .filter(|l| l.starts_with("processor"))
        .count()
        .max(1);
    let mut cores = BTreeSet::new();
    if let Ok(entries) = fs::read_dir("/sys/devices/system/cpu") {
        for entry in entries.flatten() {
            let root = entry.path().join("topology");
            if let (Ok(p), Ok(c)) = (
                fs::read_to_string(root.join("physical_package_id")),
                fs::read_to_string(root.join("core_id")),
            ) {
                cores.insert((p, c));
            }
        }
    }
    let mem = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let get = |key: &str| {
        mem.lines()
            .find(|l| l.starts_with(key))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse::<u64>().ok())
            .map(|v| v * 1024)
    };
    let mut total = get("MemTotal:");
    let mut available = get("MemAvailable:");
    if let Ok(limit) = fs::read_to_string("/sys/fs/cgroup/memory.max")
        .unwrap_or_default()
        .trim()
        .parse::<u64>()
    {
        total = Some(total.unwrap_or(limit).min(limit));
        if let Ok(used) = fs::read_to_string("/sys/fs/cgroup/memory.current")
            .unwrap_or_default()
            .trim()
            .parse::<u64>()
        {
            let stats = fs::read_to_string("/sys/fs/cgroup/memory.stat").unwrap_or_default();
            available = Some(
                available
                    .unwrap_or(limit)
                    .min(cgroup_available(limit, used, &stats)),
            );
        }
    }
    (
        format!(
            "Linux {}",
            fs::read_to_string("/proc/sys/kernel/osrelease")
                .unwrap_or_default()
                .trim()
        ),
        (!cores.is_empty()).then_some(cores.len()),
        logical,
        total.map(|v| v / MIB),
        available.map(|v| v / MIB),
    )
}
// Account for reclaimable clean file cache, not just memory.current. Otherwise
// importing large WAVs incorrectly consumes the neural budget permanently.
#[cfg(any(target_os = "linux", test))]
fn cgroup_available(limit: u64, used: u64, stats: &str) -> u64 {
    let value = |key: &str| {
        stats
            .lines()
            .find_map(|line| {
                let mut it = line.split_whitespace();
                if it.next() == Some(key) {
                    it.next()?.parse::<u64>().ok()
                } else {
                    None
                }
            })
            .unwrap_or(0)
    };
    let clean_file = value("file")
        .saturating_sub(value("shmem"))
        .saturating_sub(value("file_dirty"))
        .saturating_sub(value("file_writeback"));
    limit
        .saturating_sub(used.saturating_sub(clean_file))
        .min(limit)
}
#[cfg(windows)]
fn platform() -> (String, Option<usize>, usize, Option<u64>, Option<u64>) {
    #[repr(C)]
    struct Memory {
        length: u32,
        load: u32,
        total: u64,
        available: u64,
        rest: [u64; 5],
    }
    #[repr(C)]
    struct Version {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        service: [u16; 128],
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(m: *mut Memory) -> i32;
        fn GetLogicalProcessorInformationEx(kind: i32, buffer: *mut u8, length: *mut u32) -> i32;
        fn GetActiveProcessorCount(group: u16) -> u32;
    }
    #[link(name = "ntdll")]
    extern "system" {
        fn RtlGetVersion(version: *mut Version) -> i32;
    }
    unsafe {
        let mut m: Memory = std::mem::zeroed();
        m.length = std::mem::size_of::<Memory>() as u32;
        let memory = GlobalMemoryStatusEx(&mut m) != 0;
        let mut n = 0;
        GetLogicalProcessorInformationEx(0, std::ptr::null_mut(), &mut n);
        let mut buf = vec![0u64; (n as usize).div_ceil(8)];
        let mut physical = None;
        if n > 0 && GetLogicalProcessorInformationEx(0, buf.as_mut_ptr().cast(), &mut n) != 0 {
            let bytes = std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), n as usize);
            let mut pos = 0;
            let mut count = 0;
            while pos + 8 <= bytes.len() {
                let size = u32::from_ne_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
                if size < 8 || pos + size > bytes.len() {
                    break;
                }
                count += 1;
                pos += size;
            }
            if count > 0 {
                physical = Some(count);
            }
        }
        let mut v: Version = std::mem::zeroed();
        v.size = std::mem::size_of::<Version>() as u32;
        let os = if RtlGetVersion(&mut v) == 0 {
            format!("Windows {}.{}.{}", v.major, v.minor, v.build)
        } else {
            "Windows".into()
        };
        (
            os,
            physical,
            GetActiveProcessorCount(0xffff).max(1) as usize,
            memory.then_some(m.total / MIB),
            memory.then_some(m.available / MIB),
        )
    }
}
#[cfg(not(any(windows, target_os = "linux")))]
fn platform() -> (String, Option<usize>, usize, Option<u64>, Option<u64>) {
    (
        std::env::consts::OS.into(),
        None,
        std::thread::available_parallelism()
            .map(|v| v.get())
            .unwrap_or(1),
        None,
        None,
    )
}
pub fn detect() -> HardwareProfile {
    let (os, physical, logical, total, available) = platform();
    let (cpu, vendor) = identity();
    let effective = std::thread::available_parallelism()
        .map(|v| v.get())
        .unwrap_or(1)
        .min(logical);
    HardwareProfile {
        profile_version: PROFILE_REVISION,
        engine_revision: ENGINE_REVISION.into(),
        measured_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        os,
        architecture: std::env::consts::ARCH.into(),
        cpu,
        vendor,
        physical_cores: physical,
        logical_cores: logical,
        effective_cores: effective,
        memory_total_mb: total,
        memory_available_mb: available,
        features: cpu_features(),
        gpu_devices: display_adapters(),
        gpu_memory_mb: None,
        gpu_backend_available: false,
        recommended_worker_count: worker_budget(physical, effective, available),
        recommended_internal_threads: 1,
        recommendation_source: "bounded hardware budget; calibration pending".into(),
    }
}
#[cfg(windows)]
fn display_adapters() -> Vec<String> {
    #[repr(C)]
    struct Device {
        size: u32,
        name: [u16; 32],
        description: [u16; 128],
        flags: u32,
        id: [u16; 128],
        key: [u16; 128],
    }
    #[link(name = "user32")]
    extern "system" {
        fn EnumDisplayDevicesW(
            name: *const u16,
            index: u32,
            device: *mut Device,
            flags: u32,
        ) -> i32;
    }
    let mut names = vec![];
    // Display adapter evidence only: finding an NVIDIA/AMD card does NOT make a
    // CUDA/DirectML neural backend available. No subprocess or driver loading.
    for index in 0..32 {
        unsafe {
            let mut d: Device = std::mem::zeroed();
            d.size = std::mem::size_of::<Device>() as u32;
            if EnumDisplayDevicesW(std::ptr::null(), index, &mut d, 0) == 0 {
                break;
            }
            if d.flags & 8 == 0 {
                let n = d
                    .description
                    .iter()
                    .position(|&v| v == 0)
                    .unwrap_or(d.description.len());
                let name = String::from_utf16_lossy(&d.description[..n]);
                if !name.is_empty() && !names.contains(&name) {
                    names.push(name);
                }
            }
        }
    }
    names
}
#[cfg(target_os = "linux")]
fn display_adapters() -> Vec<String> {
    let mut names = vec![];
    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name
                .strip_prefix("card")
                .is_some_and(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
            {
                continue;
            }
            let dev = entry.path().join("device");
            if let (Ok(vendor), Ok(device)) = (
                fs::read_to_string(dev.join("vendor")),
                fs::read_to_string(dev.join("device")),
            ) {
                names.push(format!("PCI display {}:{}", vendor.trim(), device.trim()));
            }
        }
    }
    names
}
#[cfg(not(any(windows, target_os = "linux")))]
fn display_adapters() -> Vec<String> {
    vec![]
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cgroup_cache_is_reclaimable_but_dirty_or_shared_memory_is_not() {
        assert_eq!(
            cgroup_available(
                8000,
                7000,
                "file 6000\nshmem 1000\nfile_dirty 500\nfile_writeback 500"
            ),
            5000
        );
        assert_eq!(cgroup_available(8000, 9000, "bad stat"), 0);
        assert_eq!(cgroup_available(8000, 1000, "file 99999"), 8000);
    }
    #[test]
    fn no_oversubscription_or_unbounded_memory() {
        assert_eq!(worker_budget(Some(16), 32, Some(16384)), 4);
        assert_eq!(worker_budget(Some(4), 8, Some(8192)), 4);
        assert_eq!(worker_budget(Some(16), 8, Some(1900)), 1);
        assert_eq!(worker_budget(None, 32, None), 1);
        assert_eq!(worker_budget(Some(8), 2, Some(16000)), 1);
    }
    #[test]
    fn small_smt_cpu_uses_physical_cores_without_spending_extra_ram() {
        assert_eq!(worker_budget(Some(2), 4, Some(4096)), 2);
        assert_eq!(worker_budget(Some(2), 2, Some(4096)), 1);
        assert_eq!(worker_budget(Some(2), 4, Some(3000)), 1);
        assert_eq!(worker_budget(Some(4), 8, Some(4864)), 3);
        assert_eq!(worker_budget(Some(4), 8, Some(6016)), 4);
        assert_eq!(worker_budget(None, 8, Some(9000)), 1);
        assert_eq!(worker_budget(Some(8), 1, Some(9000)), 1);
        assert_eq!(worker_limits(Some(2), 4, Some(8192)), (2,4));
    }
    #[test]
    fn hardware_profile_is_finite_and_serializable() {
        let h = detect();
        assert!(h.effective_cores > 0);
        assert!((1..=4).contains(&h.recommended_worker_count));
        assert!(!h.gpu_backend_available);
        serde_json::to_string(&h).unwrap();
    }
}
