//! 零新增依赖的主机资源占用采样：CPU、内存与磁盘。
//! Linux 优先读取 /proc，Windows 通过系统自带 PowerShell 获取性能计数器；
//! 采样失败时返回 null，不影响仪表盘其他信息。

use serde_json::{json, Value};
use std::process::Command;

#[derive(Debug, Clone, Copy, Default)]
pub struct ResourceUsage {
    pub cpu_percent: Option<f64>,
    pub memory_used_bytes: Option<u64>,
    pub memory_total_bytes: Option<u64>,
    pub disk_used_bytes: Option<u64>,
    pub disk_total_bytes: Option<u64>,
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn sample_windows() -> ResourceUsage {
    let mut usage = ResourceUsage::default();
    // 只输出固定顺序的 5 行数值，避免 Windows 命令行中的引号转义问题。
    let script = r#"$cpu=(Get-CimInstance Win32_Processor | Measure-Object -Property LoadPercentage -Average).Average; $os=Get-CimInstance Win32_OperatingSystem; $d=Get-PSDrive -Name ($(Get-Location).Drive.Name) -ErrorAction SilentlyContinue; if ($null -eq $cpu) { 0 } else { $cpu }; $os.TotalVisibleMemorySize * 1024; $os.FreePhysicalMemory * 1024; if ($d) { $d.Used + 0 } else { 0 }; if ($d) { $d.Free + 0 } else { 0 }"#;
    if let Ok(out) = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            let nums: Vec<f64> = text.lines().filter_map(|l| l.trim().parse().ok()).collect();
            if nums.len() >= 5 {
                usage.cpu_percent = Some(round1(nums[0]));
                let mem_total = nums[1] as u64;
                let mem_free = nums[2] as u64;
                usage.memory_total_bytes = Some(mem_total);
                usage.memory_used_bytes = Some(mem_total.saturating_sub(mem_free));
                let disk_used = nums[3] as u64;
                let disk_free = nums[4] as u64;
                if disk_used > 0 && disk_free > 0 {
                    usage.disk_used_bytes = Some(disk_used);
                    usage.disk_total_bytes = Some(disk_used.saturating_add(disk_free));
                }
            }
        }
    }
    usage
}

fn sample_linux() -> ResourceUsage {
    let mut usage = ResourceUsage::default();
    if let Ok(stat) = std::fs::read_to_string("/proc/stat") {
        if let Some(line) = stat.lines().find(|l| l.starts_with("cpu ")) {
            let nums: Vec<u64> = line
                .split_whitespace()
                .skip(1)
                .filter_map(|v| v.parse().ok())
                .collect();
            if nums.len() >= 4 {
                let idle = nums[3] + nums.get(4).copied().unwrap_or(0);
                let total: u64 = nums.iter().sum();
                let prev = CPU_PREV.load(std::sync::atomic::Ordering::Relaxed);
                let prev_idle = CPU_PREV_IDLE.load(std::sync::atomic::Ordering::Relaxed);
                let (d_total, d_idle) =
                    (total.saturating_sub(prev), idle.saturating_sub(prev_idle));
                CPU_PREV.store(total, std::sync::atomic::Ordering::Relaxed);
                CPU_PREV_IDLE.store(idle, std::sync::atomic::Ordering::Relaxed);
                if d_total > 0 {
                    usage.cpu_percent =
                        Some(round1((1.0 - d_idle as f64 / d_total as f64) * 100.0));
                }
            }
        }
    }
    if let Ok(mem) = std::fs::read_to_string("/proc/meminfo") {
        let kv: Vec<(&str, u64)> = mem
            .lines()
            .filter_map(|line| {
                let (k, v) = line.split_once(':')?;
                let kb: u64 = v.split_whitespace().next()?.parse().ok()?;
                Some((k, kb * 1024))
            })
            .collect();
        let total = kv.iter().find(|(k, _)| *k == "MemTotal").map(|(_, v)| *v);
        let avail = kv
            .iter()
            .find(|(k, _)| *k == "MemAvailable")
            .map(|(_, v)| *v);
        usage.memory_total_bytes = total;
        usage.memory_used_bytes = total.zip(avail).map(|(t, a)| t.saturating_sub(a));
    }
    if let Ok(out) = Command::new("df")
        .args(["-PB1", "--output=used,size", "."])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            let lines: Vec<&str> = text.lines().collect();
            if let Some(data) = lines.get(1) {
                let mut parts = data
                    .split_whitespace()
                    .filter_map(|v| v.parse::<u64>().ok());
                usage.disk_used_bytes = parts.next();
                usage.disk_total_bytes = parts.next();
            }
        }
    }
    usage
}

static CPU_PREV: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static CPU_PREV_IDLE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn sample() -> ResourceUsage {
    #[cfg(target_os = "linux")]
    {
        sample_linux()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = sample_linux;
        sample_windows()
    }
}

pub fn json_value() -> Value {
    let u = sample();
    json!({
        "cpu_percent": u.cpu_percent,
        "memory_used_bytes": u.memory_used_bytes,
        "memory_total_bytes": u.memory_total_bytes,
        "disk_used_bytes": u.disk_used_bytes,
        "disk_total_bytes": u.disk_total_bytes,
    })
}
