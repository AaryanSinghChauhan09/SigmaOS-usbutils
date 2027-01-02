#![forbid(unsafe_code)]

//! sigmaos-usbutils — lsusb(1)-compatible CLI.

use sigmaos_usbutils::{
    default_sysfs, filter, format_device, format_tree, scan, scan_drivers, UsbDevice,
};
use std::env;
use std::process::ExitCode;

const USAGE: &str = "lsusb [OPTIONS]
List USB devices.

Options:
  -t            show topology and drivers
  -v            verbose (all sysfs attributes)
  -s [[BUS]:][DEV]  select by bus/device
  -d [VENDOR]:[PRODUCT]  filter by IDs
  -h, --help    show this help
  -V, --version show version
";

fn verbose(d: &UsbDevice, dir: &std::path::Path) -> Vec<String> {
    let mut out = vec![
        format_device(d),
        format!("  Device path: {}", dir.display()),
    ];
    for attr in [
        "idVendor",
        "idProduct",
        "bcdDevice",
        "bDeviceClass",
        "bMaxPower",
        "speed",
        "product",
        "manufacturer",
        "serial",
        "version",
    ] {
        if let Ok(v) = std::fs::read_to_string(dir.join(attr)) {
            out.push(format!("  {:<16} {}", format!("{attr}:"), v.trim()));
        }
    }
    out
}

fn main() -> ExitCode {
    let mut tree = false;
    let mut verbose_flag = false;
    let mut sel: Option<(u32, u32)> = None;
    let mut vidpid: Option<(String, String)> = None;
    for a in env::args().skip(1) {
        match a.as_str() {
            "-t" => tree = true,
            "-v" => verbose_flag = true,
            "-h" | "--help" => {
                print!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("lsusb 0.1.0 (SigmaOS)");
                return ExitCode::SUCCESS;
            }
            _ if a.starts_with("-s") => {
                let spec = a[2..].trim_start_matches(':');
                let mut it = spec.split(':');
                let b = it.next().unwrap_or("").parse().unwrap_or(0);
                let n = it.next().unwrap_or("").parse().unwrap_or(0);
                sel = Some((b, n));
            }
            _ if a.starts_with("-d") => {
                let spec = a[2..].trim_start_matches(':');
                let mut it = spec.split(':');
                vidpid = Some((
                    it.next().unwrap_or("").to_string(),
                    it.next().unwrap_or("").to_string(),
                ));
            }
            _ if a.starts_with('-') => {
                eprintln!("lsusb: invalid option: {a}");
                return ExitCode::from(1);
            }
            _ => {}
        }
    }
    let root = default_sysfs();
    let devices = match scan(&root) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("lsusb: {e}");
            return ExitCode::from(1);
        }
    };
    let devices = filter(&devices, sel, vidpid);
    if tree {
        let drivers = scan_drivers(&root);
        for l in format_tree(&devices, &drivers) {
            println!("{l}");
        }
    } else if verbose_flag {
        for d in &devices {
            for l in verbose(d, &root.join(&d.name)) {
                println!("{l}");
            }
        }
    } else {
        for d in &devices {
            println!("{}", format_device(d));
        }
    }
    ExitCode::SUCCESS
}
