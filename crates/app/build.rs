//! Draws the icon and puts it into the program, with the manifest. No tools are needed for that but the linker.
use std::{env, fs, path::PathBuf};

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
  </windowsSettings></application>
</assembly>
"#;

/// How far a point is from a rectangle with round corners; negative inside.
fn round(x: f32, y: f32, [l, t, r, b]: [f32; 4], q: f32) -> f32 {
    let (dx, dy) = ((x - (l + r) / 2.0).abs() - (r - l) / 2.0 + q, (y - (t + b) / 2.0).abs() - (b - t) / 2.0 + q);
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - q
}
/// A folder in a square of one by one, as red, green, blue and alpha.
fn folder(x: f32, y: f32) -> [f32; 4] {
    let mix = |a: [f32; 3], b: [f32; 3], k: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k.clamp(0.0, 1.0));
    let with = |c: [f32; 3]| [c[0], c[1], c[2], 1.0];
    if round(x, y, [0.04, 0.34, 0.96, 0.88], 0.1) < 0.0 {
        with(mix([0.55, 0.50, 1.0], [0.30, 0.27, 0.86], (y - 0.34) / 0.54))
    } else if round(x, y, [0.13, 0.25, 0.87, 0.6], 0.05) < 0.0 {
        [0.95, 0.95, 1.0, 1.0]
    } else if round(x, y, [0.04, 0.12, 0.5, 0.6], 0.09) < 0.0 || round(x, y, [0.04, 0.2, 0.96, 0.7], 0.09) < 0.0 {
        with(mix([0.33, 0.29, 0.80], [0.24, 0.21, 0.68], y))
    } else {
        [0.0; 4]
    }
}
/// The picture as an icon wants it: from the bottom up, and with an empty mask after it.
fn dib(n: usize) -> Vec<u8> {
    let mut o = vec![];
    for v in [40, n as u32, n as u32 * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        o.extend(v.to_le_bytes());
    }
    for y in (0..n).rev() {
        for x in 0..n {
            let mut s = [0.0f32; 4];
            for k in 0..64 {
                let c = folder((x as f32 + ((k % 8) as f32 + 0.5) / 8.0) / n as f32, (y as f32 + ((k / 8) as f32 + 0.5) / 8.0) / n as f32);
                (0..3).for_each(|i| s[i] += c[i] * c[3]);
                s[3] += c[3];
            }
            let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
            let a = s[3].max(1.0);
            o.extend([byte(s[2] / a), byte(s[1] / a), byte(s[0] / a), byte(s[3] / 64.0)]);
        }
    }
    o.resize(o.len() + n.div_ceil(32) * 4 * n, 0);
    o
}
fn resource(o: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    for v in [data.len() as u32, 32, 0xffff | (kind as u32) << 16, 0xffff | (id as u32) << 16, 0, 0x1030, 0, 0] {
        o.extend(v.to_le_bytes());
    }
    o.extend(data);
    o.resize(o.len().next_multiple_of(4), 0);
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let sizes = [16, 20, 24, 32, 48, 64, 128];
    let mut res = vec![];
    // Every such file begins with an empty one.
    for v in [0u32, 32, 0xffff, 0xffff, 0, 0, 0, 0] {
        res.extend(v.to_le_bytes());
    }
    let mut group = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    for (i, n) in sizes.into_iter().enumerate() {
        let d = dib(n);
        group.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        group.extend((d.len() as u32).to_le_bytes());
        group.extend((i as u16 + 1).to_le_bytes());
        resource(&mut res, 3, i as u16 + 1, &d);
    }
    resource(&mut res, 14, 1, &group);
    let (r, m) = (out.join("brisk.res"), out.join("brisk.manifest"));
    fs::write(&r, res).unwrap();
    fs::write(&m, MANIFEST).unwrap();
    println!("cargo:rustc-link-arg-bins={}", r.display());
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", m.display());
}
