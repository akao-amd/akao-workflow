//! What oaka reads from the machine: work year, GPUs, free ports.
//!
//! GPUs are AMD's (the KFD topology; archs `gfx*`) or NVIDIA's (`nvidia-smi`; archs `sm_*`,
//! from the compute capability: GB300's 10.3 is `sm_103`).

use chrono::Datelike;
use std::fs;
use std::net::TcpListener;

/// GPU architectures a profile's `arch` field may name: AMD's, then NVIDIA's (H100/H200,
/// B200, GB300).
pub const ARCHES: &[&str] = &["gfx942", "gfx950", "gfx1250", "sm_90", "sm_100", "sm_103"];

/// Whether an arch is NVIDIA's (`sm_*`).
pub fn is_nvidia(arch: &str) -> bool {
    arch.starts_with("sm_")
}

/// Candidate ports; avoid 30000 because it is sglang's default and commonly occupied.
pub const PORT_RANGE: std::ops::RangeInclusive<u16> = 29900..=30100;
pub const PORT_AVOID: u16 = 30000;

/// Work year from the worker's artifact root ($AKAO_ARTIFACT_ROOT=/2026/...),
/// whose /<year> is mounted in its container; otherwise today's ISO year (akao's rule).
pub fn work_year() -> String {
    artifact_root()
        .and_then(|r| root_year(&r))
        .unwrap_or_else(|| chrono::Local::now().iso_week().year().to_string())
}

/// "2026" from /2026/ww42/x.
fn root_year(root: &std::path::Path) -> Option<String> {
    let first = root.to_str()?.split('/').nth(1)?;
    (first.len() == 4 && first.chars().all(|c| c.is_ascii_digit())).then(|| first.to_string())
}

/// This worker's artifact root, the directory holding its numbered task dirs:
/// $AKAO_ARTIFACT_ROOT, which `akao init` pins into the container.  None when unset (a
/// container from before it) or not absolute.
pub fn artifact_root() -> Option<std::path::PathBuf> {
    let r = std::env::var("AKAO_ARTIFACT_ROOT").ok()?;
    let r = r.trim_end_matches('/');
    r.starts_with('/').then(|| std::path::PathBuf::from(r))
}

/// "0.1.0 (<git sha>)", stamped into every compiled script.
pub const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), " (", env!("OAKA_GIT_SHA"), ")");

/// Shell-quote one token.
pub fn q(s: &str) -> String {
    shlex::try_quote(s)
        .map(|c| c.into_owned())
        .unwrap_or_else(|_| s.to_string())
}

/// gfx name from a KFD `gfx_target_version` (major*10000 + minor*100 + stepping).
fn gfx_name(v: u32) -> String {
    format!("gfx{}{:x}{:x}", v / 10000, (v / 100) % 100, v % 100)
}

/// GPU architectures in device order: $OAKA_GPUS overrides detection (comma-separated archs;
/// empty = no GPUs).  Otherwise use KFD topology in HIP order, then nvidia-smi in PCI order.
/// Compiled scripts enforce that CUDA order with CUDA_DEVICE_ORDER=PCI_BUS_ID.
/// None means no detection source is available.
pub fn gpus() -> Option<Vec<String>> {
    if let Ok(v) = std::env::var("OAKA_GPUS") {
        return Some(
            v.split(',')
                .map(str::trim)
                .filter(|a| !a.is_empty())
                .map(String::from)
                .collect(),
        );
    }
    match kfd_gpus() {
        Some(g) if !g.is_empty() => Some(g.into_iter().map(|(_, a)| a).collect()),
        kfd => nvidia_gpus().or(kfd.map(|_| Vec::new())),
    }
}

/// `nvidia-smi`'s GPUs (index order = PCI order), as `sm_*` archs; None without nvidia-smi.
fn nvidia_gpus() -> Option<Vec<String>> {
    let out = std::process::Command::new("nvidia-smi")
        .args(["--query-gpu=compute_cap", "--format=csv,noheader"])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let caps = String::from_utf8_lossy(&out.stdout);
    let g: Vec<String> = caps.lines().filter_map(sm_name).collect();
    (!g.is_empty()).then_some(g)
}

/// "sm_103" from a compute capability "10.3".
pub fn sm_name(cap: &str) -> Option<String> {
    let (major, minor) = cap.trim().split_once('.')?;
    let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    (ok(major) && ok(minor)).then(|| format!("sm_{major}{minor}"))
}

/// The KFD node of each GPU (AMD only), in HIP device order (what plans and HIP_VISIBLE_DEVICES
/// number); None without a KFD topology.
pub fn gpu_nodes() -> Option<Vec<u32>> {
    Some(kfd_gpus()?.into_iter().map(|(n, _)| n).collect())
}

/// (KFD node, arch) of every GPU node, sorted by node: HIP's device order.
fn kfd_gpus() -> Option<Vec<(u32, String)>> {
    let dir = fs::read_dir("/sys/class/kfd/kfd/topology/nodes").ok()?;
    let mut nodes: Vec<(u32, String)> = Vec::new();
    for entry in dir.flatten() {
        let Ok(idx) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let Ok(props) = fs::read_to_string(entry.path().join("properties")) else {
            continue;
        };
        let v = props
            .lines()
            .find_map(|l| l.strip_prefix("gfx_target_version "))
            .and_then(|v| v.trim().parse::<u32>().ok())
            .unwrap_or(0);
        if v != 0 {
            nodes.push((idx, gfx_name(v)));
        }
    }
    nodes.sort();
    Some(nodes)
}

/// `amd-smi list`'s (GPU index, KFD node) pairs.
pub fn amd_smi_nodes(list: &str) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mut gpu = None;
    for line in list.lines().map(str::trim) {
        if let Some(g) = line.strip_prefix("GPU:") {
            gpu = g.trim().parse().ok();
        } else if let (Some(n), Some(g)) = (line.strip_prefix("NODE_ID:"), gpu) {
            if let Ok(n) = n.trim().parse() {
                out.push((g, n));
            }
        }
    }
    out
}

/// For each HIP device (by its KFD node), amd-smi's index of the same GPU, if amd-smi lists it.
pub fn amd_smi_index(hip_nodes: &[u32], amd: &[(u32, u32)]) -> Vec<Option<u32>> {
    hip_nodes
        .iter()
        .map(|n| amd.iter().find(|(_, node)| node == n).map(|(g, _)| *g))
        .collect()
}

/// The one architecture of this machine's GPUs, if they all agree.
pub fn arch() -> Option<String> {
    let g = gpus()?;
    let first = g.first()?.clone();
    g.iter().all(|a| *a == first).then_some(first)
}

/// This container's ROCm version ("10.0.0") and where it was read: $OAKA_ROCM, else the
/// first `.info/version` under $ROCM_PATH, $ROCM_HOME, /opt/rocm.  ROCm-10 images keep
/// ROCm in site-packages, with /opt/rocm a link; HIP's own version (7.15) is not it.
pub fn rocm() -> Option<(String, String)> {
    if let Ok(v) = std::env::var("OAKA_ROCM") {
        return Some((v.trim().to_string(), "OAKA_ROCM".into())).filter(|(v, _)| !v.is_empty());
    }
    let roots = ["ROCM_PATH", "ROCM_HOME"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .chain(["/opt/rocm".to_string()]);
    for root in roots {
        let path = format!("{}/.info/version", root.trim_end_matches('/'));
        if let Some(v) = fs::read_to_string(&path).ok().and_then(|t| leading_version(&t)) {
            return Some((v, path));
        }
    }
    None
}

/// "7.2.0-43" -> "7.2.0": the leading dotted number.
fn leading_version(text: &str) -> Option<String> {
    let v: String = text
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let v = v.trim_end_matches('.');
    (!v.is_empty()).then(|| v.to_string())
}

/// A ROCm version pattern: dotted components, each a number or `*`, matched as a prefix:
/// "10.0" is any 10.0.x, "10.*.1" any 10.y.1, "*" anything.
pub fn valid_rocm_pattern(p: &str) -> bool {
    !p.is_empty()
        && p.split('.')
            .all(|c| c == "*" || (!c.is_empty() && c.chars().all(|d| d.is_ascii_digit())))
}

/// Whether `version` (e.g. "10.0.0") matches `pattern` (see valid_rocm_pattern).
pub fn rocm_matches(pattern: &str, version: &str) -> bool {
    let have: Vec<&str> = version.split('.').collect();
    pattern.split('.').enumerate().all(|(i, want)| {
        let got = have.get(i).copied().unwrap_or("0");
        want == "*" || want.parse::<u64>().ok() == got.parse::<u64>().ok()
    })
}

pub fn port_free(port: u16) -> bool {
    TcpListener::bind(("0.0.0.0", port)).is_ok()
}

/// A random free port in PORT_RANGE that is not in `taken`.
pub fn pick_port(taken: &[u16]) -> Option<u16> {
    let mut ports: Vec<u16> = PORT_RANGE.filter(|p| *p != PORT_AVOID && !taken.contains(p)).collect();
    fastrand::shuffle(&mut ports);
    ports.into_iter().find(|p| port_free(*p))
}

/// Directory names under /model, for draft's comments.
pub fn models() -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir("/model")
        .map(|d| {
            d.flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| !n.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picked_ports_stay_in_range() {
        for _ in 0..50 {
            let p = pick_port(&[29900]).unwrap();
            assert!((29901..=30100).contains(&p) && p != PORT_AVOID, "{p}");
        }
    }

    #[test]
    fn rocm_patterns() {
        assert!(rocm_matches("10.0", "10.0.0") && rocm_matches("10.0", "10.0.3") && !rocm_matches("10.0", "10.1.0"));
        assert!(rocm_matches("*", "7.2.0") && rocm_matches("10.*.1", "10.4.1") && !rocm_matches("10.*.1", "10.4.2"));
        assert!(rocm_matches("10.0.0", "10.0") && !rocm_matches("10", "1.0"));
        assert!(valid_rocm_pattern("10.1") && valid_rocm_pattern("*") && valid_rocm_pattern("10.*"));
        assert!(!valid_rocm_pattern(">=10.1") && !valid_rocm_pattern("10..1") && !valid_rocm_pattern(""));
        assert_eq!(leading_version("7.2.0-43\n").as_deref(), Some("7.2.0"));
        assert_eq!(leading_version("10.0.0\n").as_deref(), Some("10.0.0"));
        assert_eq!(leading_version("unknown"), None);
    }

    #[test]
    fn the_year_comes_from_the_artifact_root() {
        use std::path::Path;
        assert_eq!(root_year(Path::new("/2026/ww42/exp")).as_deref(), Some("2026"));
        assert_eq!(root_year(Path::new("/2026")).as_deref(), Some("2026"));
        assert_eq!(root_year(Path::new("/work/exp")), None);
        assert_eq!(root_year(Path::new("/20261/x")), None);
    }

    #[test]
    fn amd_smi_numbers_gpus_its_own_way() {
        // n10-17, 2026-10-13: amd-smi orders by PCI address, HIP by KFD node.
        let list = "GPU: 0\n    BDF: 0000:05:00.0\n    NODE_ID: 3\n    PARTITION_ID: 0\n\nGPU: 1\n    NODE_ID: 5\n\n\
                    GPU: 2\n    NODE_ID: 4\nGPU: 3\n    NODE_ID: 2\n";
        let amd = amd_smi_nodes(list);
        assert_eq!(amd, [(0, 3), (1, 5), (2, 4), (3, 2)]);
        assert_eq!(
            amd_smi_index(&[2, 3, 4, 5, 9], &amd),
            [Some(3), Some(0), Some(2), Some(1), None]
        );
    }

    #[test]
    fn sm_names() {
        assert_eq!(sm_name("10.3").as_deref(), Some("sm_103"));
        assert_eq!(sm_name(" 9.0\n").as_deref(), Some("sm_90"));
        assert_eq!(sm_name("10.0").as_deref(), Some("sm_100"));
        assert_eq!(sm_name("[N/A]"), None);
        assert!(is_nvidia("sm_103") && !is_nvidia("gfx950"));
        assert!(ARCHES.contains(&"sm_103"));
    }

    #[test]
    fn gfx_names() {
        assert_eq!(gfx_name(90402), "gfx942");
        assert_eq!(gfx_name(90500), "gfx950");
        assert_eq!(gfx_name(120500), "gfx1250");
        assert_eq!(gfx_name(90010), "gfx90a");
    }
}
