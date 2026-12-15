//! SigmaOS-usbutils — lsusb(1)-compatible USB device lister.
//!
//! Reads the Linux sysfs USB tree (`/sys/bus/usb/devices`) and renders
//! `lsusb`-style output: `Bus NNN Device NNN: ID vvvv:pppp ...`,
//! with `-t` topology/driver view, `-v` verbose attributes, `-s` and
//! `-d` filters.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::fs;
use std::path::{Path, PathBuf};

/// Errors raised by this component.
#[derive(Debug, thiserror::Error)]
pub enum ComponentError {
    /// I/O failure.
    #[error("{0}")]
    Io(#[from] std::io::Error),
    /// Sysfs layout unexpected.
    #[error("{0}")]
    Malformed(&'static str),
}

/// Result alias.
pub type ComponentResult<T> = Result<T, ComponentError>;

/// One USB device parsed from sysfs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbDevice {
    /// sysfs directory name (e.g. "1-2", "usb1").
    pub name: String,
    /// Bus number.
    pub bus: u32,
    /// Device number.
    pub devnum: u32,
    /// Vendor ID (hex).
    pub id_vendor: String,
    /// Product ID (hex).
    pub id_product: String,
    /// Product string, if present.
    pub product: Option<String>,
    /// Manufacturer string, if present.
    pub manufacturer: Option<String>,
    /// Serial string, if present.
    pub serial: Option<String>,
    /// bcdDevice value.
    pub bcd_device: Option<String>,
    /// Speed in Mbps (from sysfs `speed`).
    pub speed: Option<String>,
    /// Whether this is a root hub (`usbN` dir).
    pub is_root_hub: bool,
}

/// Read a sysfs attribute file, trimmed.
fn attr(dir: &Path, name: &str) -> Option<String> {
    fs::read_to_string(dir.join(name))
        .ok()
        .map(|s| s.trim().to_string())
}

/// Parse one device directory under sysfs.
pub fn parse_device_dir(dir: &Path) -> ComponentResult<Option<UsbDevice>> {
    let name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    if name.is_empty() || name.contains('.') && !name.contains('-') {
        // Interface dirs like "1-2:1.0" contain ':' — skip those too.
    }
    if name.contains(':') {
        return Ok(None); // interface directory
    }
    let is_root_hub = name.starts_with("usb") && name[3..].chars().all(|c| c.is_ascii_digit());
    let bus: u32 = if is_root_hub {
        name[3..]
            .parse()
            .map_err(|_| ComponentError::Malformed("bus num"))?
    } else {
        name.split('-')
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or(ComponentError::Malformed("bus num"))?
    };
    let id_vendor = attr(dir, "idVendor").ok_or(ComponentError::Malformed("idVendor"))?;
    let id_product = attr(dir, "idProduct").ok_or(ComponentError::Malformed("idProduct"))?;
    let devnum = attr(dir, "devnum")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    Ok(Some(UsbDevice {
        name,
        bus,
        devnum,
        id_vendor,
        id_product,
        product: attr(dir, "product"),
        manufacturer: attr(dir, "manufacturer"),
        serial: attr(dir, "serial"),
        bcd_device: attr(dir, "bcdDevice"),
        speed: attr(dir, "speed"),
        is_root_hub,
    }))
}

/// Scan a sysfs USB devices root (default `/sys/bus/usb/devices`).
pub fn scan(root: &Path) -> ComponentResult<Vec<UsbDevice>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if let Some(dev) = parse_device_dir(&entry.path())? {
            out.push(dev);
        }
    }
    out.sort_by(|a, b| (a.bus, a.devnum).cmp(&(b.bus, b.devnum)));
    Ok(out)
}

/// Default sysfs path.
pub fn default_sysfs() -> PathBuf {
    PathBuf::from("/sys/bus/usb/devices")
}

/// Render one device in `lsusb` default format.
pub fn format_device(d: &UsbDevice) -> String {
    let mut desc = String::new();
    if let Some(p) = &d.product {
        desc.push_str(p);
    }
    if let Some(m) = &d.manufacturer {
        if !desc.is_empty() {
            desc.push(' ');
        }
        desc.push_str(m);
    }
    if let Some(s) = &d.serial {
        if !desc.is_empty() {
            desc.push(' ');
        }
        desc.push_str(s);
    }
    let base = format!(
        "Bus {:03} Device {:03}: ID {}:{}",
        d.bus, d.devnum, d.id_vendor, d.id_product
    );
    if desc.is_empty() {
        base
    } else {
        format!("{base} {desc}")
    }
}

/// `-t` topology: bus → devices with driver names.
/// `drivers` maps sysfs dir name → driver name (from `driver` symlink).
pub fn format_tree(
    devices: &[UsbDevice],
    drivers: &std::collections::BTreeMap<String, String>,
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut by_bus: std::collections::BTreeMap<u32, Vec<&UsbDevice>> = Default::default();
    for d in devices {
        by_bus.entry(d.bus).or_default().push(d);
    }
    for (bus, devs) in by_bus {
        lines.push(format!("/:  Bus {:02}.{}", bus, "/"));
        for d in devs {
            let drv = drivers.get(&d.name).cloned().unwrap_or_else(|| "?".into());
            let cls = if d.is_root_hub {
                "root hub".to_string()
            } else {
                format!("{}:{}", d.id_vendor, d.id_product)
            };
            let _ = cls;
            lines.push(format!(
                "    |__ Port {:03}: Dev {}, If 0, Class={}, Driver={}",
                d.devnum, d.devnum, cls, drv
            ));
        }
    }
    // collapse the odd first line
    let fixed: Vec<String> = lines
        .into_iter()
        .map(|l| {
            if l.starts_with("/:  Bus") {
                l.replacen("/:  Bus", "/:", 1)
            } else {
                l
            }
        })
        .collect();
    fixed
}

/// Collect driver names for each device dir (interface driver symlink).
pub fn scan_drivers(root: &Path) -> std::collections::BTreeMap<String, String> {
    let mut map = std::collections::BTreeMap::new();
    if let Ok(entries) = fs::read_dir(root) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            // Look for first interface dir's driver symlink.
            if let Ok(subs) = fs::read_dir(e.path()) {
                for s in subs.flatten() {
                    let sn = s.file_name().to_string_lossy().to_string();
                    if sn.contains(':') {
                        if let Ok(target) = fs::read_link(s.path().join("driver")) {
                            if let Some(last) = target.file_name() {
                                map.insert(name.clone(), last.to_string_lossy().to_string());
                            }
                        }
                        break;
                    }
                }
            }
        }
    }
    map
}

/// Apply `-s`/`-d` filters.
pub fn filter(
    devices: &[UsbDevice],
    bus_dev: Option<(u32, u32)>,
    vid_pid: Option<(String, String)>,
) -> Vec<UsbDevice> {
    devices
        .iter()
        .filter(|d| {
            if let Some((b, n)) = bus_dev {
                if d.bus != b || (n != 0 && d.devnum != n) {
                    return false;
                }
            }
            if let Some((v, p)) = &vid_pid {
                if !v.is_empty() && d.id_vendor != *v {
                    return false;
                }
                if !p.is_empty() && d.id_product != *p {
                    return false;
                }
            }
            true
        })
        .cloned()
        .collect()
}
