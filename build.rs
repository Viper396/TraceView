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

fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

// VERSIONINFO nodes have three WORDs, a UTF-16 key and DWORD-aligned values and children.
fn block(key: &str, text: bool, value: &[u8], children: Vec<Vec<u8>>) -> Vec<u8> {
    let mut v = vec![0, 0];
    let units = if text { value.len() / 2 } else { value.len() };
    v.extend((units as u16).to_le_bytes());
    v.extend(u16::from(text).to_le_bytes());
    v.extend(wide(key));
    v.resize(v.len().next_multiple_of(4), 0);
    v.extend(value);
    for child in children {
        v.resize(v.len().next_multiple_of(4), 0);
        v.extend(child)
    }
    let size = v.len() as u16;
    v[..2].copy_from_slice(&size.to_le_bytes());
    v
}
fn version() -> Vec<u8> {
    let version = env!("CARGO_PKG_VERSION");
    let part = |i| version.split('.').nth(i).unwrap().parse::<u32>().unwrap();
    let hi = part(0) << 16 | part(1);
    let lo = part(2) << 16;
    let fixed = [
        0xfeef04bd, 0x10000, hi, lo, hi, lo, 0x3f, 0, 0x40004, 1, 0, 0, 0,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect::<Vec<_>>();
    let file_version = format!("{version}.0");
    let strings = [
        ("ProductName", "TraceView"),
        ("FileDescription", "TraceView log viewer"),
        ("OriginalFilename", "TraceView.exe"),
        ("ProductVersion", version),
        ("FileVersion", &file_version),
    ]
    .into_iter()
    .map(|(k, v)| block(k, true, &wide(v), vec![]))
    .collect();
    block(
        "VS_VERSION_INFO",
        false,
        &fixed,
        vec![
            block(
                "StringFileInfo",
                true,
                &[],
                vec![block("040904B0", true, &[], strings)],
            ),
            block(
                "VarFileInfo",
                true,
                &[],
                vec![block("Translation", false, &[9, 4, 176, 4], vec![])],
            ),
        ],
    )
}
fn main() {
    println!("cargo:rerun-if-changed=assets/TraceView.manifest");
    println!("cargo:rerun-if-changed=Cargo.toml");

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
    resource(&mut res, 16, 1, &version());
    resource(&mut res, 24, 1, include_bytes!("assets/TraceView.manifest"));
    if env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc" {
        println!("cargo:rustc-link-arg-bin=traceview=/MANIFEST:NO");
    }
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
