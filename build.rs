use std::{env, fs, path::PathBuf, process::Command};

// Emit a Win32 resource header with ordinal type and ID, aligned to a DWORD.
fn resource(res: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    res.extend((data.len() as u32).to_le_bytes());
    res.extend(32_u32.to_le_bytes());
    for word in [
        0xffff,
        kind,
        0xffff,
        id,
        0,
        0,
        if kind == 0 { 0 } else { 0x1030 },
        0,
        0,
        0,
        0,
        0,
    ] {
        res.extend(word.to_le_bytes());
    }
    res.extend(data);
    res.resize(res.len().next_multiple_of(4), 0);
}

fn main() {
    println!("cargo:rerun-if-changed=assets/traceview.ico");
    if env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let ico = include_bytes!("assets/traceview.ico");
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    let mut group = ico[..6].to_vec();
    let mut res = Vec::new();
    resource(&mut res, 0, 0, &[]);
    // RT_ICON entries contain the individual PNGs. RT_GROUP_ICON uses
    // resource IDs in place of the ICO directory's file offsets.
    for id in 1..=count {
        let entry = &ico[6 + usize::from(id - 1) * 16..];
        let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        resource(&mut res, 3, id, &ico[offset..offset + size]);
        group.extend(&entry[..12]);
        group.extend(id.to_le_bytes());
    }
    resource(&mut res, 14, 1, &group);
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut path = out.join("traceview.res");
    fs::write(&path, res).unwrap();
    if env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu" {
        let object = out.join("traceview-icon.o");
        let status = Command::new("windres")
            .args(["-J", "res", "-O", "coff"])
            .arg(path)
            .arg(&object)
            .status()
            .expect("MinGW windres is required");
        assert!(
            status.success(),
            "Failed to convert the Windows icon resource"
        );
        path = object;
    }
    println!("cargo:rustc-link-arg-bin=traceview={}", path.display());
}
