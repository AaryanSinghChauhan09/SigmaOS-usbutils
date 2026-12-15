use sigmaos_usbutils::*;
use std::fs;

fn mkdev(root: &std::path::Path, name: &str, vid: &str, pid: &str, product: Option<&str>) {
    let d = root.join(name);
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("idVendor"), vid).unwrap();
    fs::write(d.join("idProduct"), pid).unwrap();
    fs::write(d.join("devnum"), "2").unwrap();
    fs::write(d.join("speed"), "480").unwrap();
    if let Some(p) = product {
        fs::write(d.join("product"), p).unwrap();
    }
}

#[test]
fn scans_sysfs_tree() {
    let dir = std::env::temp_dir().join(format!("usb{}", std::process::id()));
    let root = dir.join("devices");
    fs::create_dir_all(&root).unwrap();
    mkdev(&root, "usb1", "1d6b", "0002", Some("root hub"));
    mkdev(&root, "1-2", "8087", "0024", Some("Bluetooth"));
    fs::create_dir_all(root.join("1-2:1.0")).unwrap(); // interface — must be skipped
    fs::write(root.join("1-2:1.0/idVendor"), "x").unwrap();
    let devs = scan(&root).unwrap();
    assert_eq!(devs.len(), 2);
    assert!(devs.iter().any(|d| d.is_root_hub && d.bus == 1));
    assert!(devs
        .iter()
        .any(|d| d.name == "1-2" && d.id_vendor == "8087"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn formats_device_line() {
    let d = UsbDevice {
        name: "1-2".into(),
        bus: 1,
        devnum: 2,
        id_vendor: "8087".into(),
        id_product: "0024".into(),
        product: Some("Bluetooth".into()),
        manufacturer: None,
        serial: None,
        bcd_device: None,
        speed: Some("480".into()),
        is_root_hub: false,
    };
    let s = format_device(&d);
    assert!(s.contains("Bus 001 Device 002"));
    assert!(s.contains("ID 8087:0024"));
    assert!(s.contains("Bluetooth"));
}

#[test]
fn filters_by_vid_pid() {
    let devs = vec![
        UsbDevice {
            name: "a".into(),
            bus: 1,
            devnum: 1,
            id_vendor: "1111".into(),
            id_product: "2222".into(),
            product: None,
            manufacturer: None,
            serial: None,
            bcd_device: None,
            speed: None,
            is_root_hub: false,
        },
        UsbDevice {
            name: "b".into(),
            bus: 1,
            devnum: 2,
            id_vendor: "3333".into(),
            id_product: "4444".into(),
            product: None,
            manufacturer: None,
            serial: None,
            bcd_device: None,
            speed: None,
            is_root_hub: false,
        },
    ];
    let f = filter(&devs, None, Some(("3333".into(), "4444".into())));
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].name, "b");
}

#[test]
fn tree_output_has_ports() {
    let devs = vec![UsbDevice {
        name: "1-1".into(),
        bus: 1,
        devnum: 3,
        id_vendor: "046d".into(),
        id_product: "c52b".into(),
        product: Some("Receiver".into()),
        manufacturer: None,
        serial: None,
        bcd_device: None,
        speed: Some("12".into()),
        is_root_hub: false,
    }];
    let lines = format_tree(&devs, &Default::default());
    assert!(lines.iter().any(|l| l.contains("Port 003")));
    assert!(lines.iter().any(|l| l.contains("046d:c52b")));
}
