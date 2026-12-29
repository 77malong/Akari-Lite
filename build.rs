use image::{
    ImageEncoder,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

// Select existing ICO frames only. The window and launcher use the same images as before.
fn windows_resources(dir: &Path) -> PathBuf {
    let raw = fs::read("ui/akari/akari.ico").unwrap();
    assert_eq!(&raw[..4], &[0, 0, 1, 0]);
    let n = u16::from_le_bytes(raw[4..6].try_into().unwrap()) as usize;
    let frames = raw[6..6 + 16 * n]
        .chunks_exact(16)
        .filter_map(|entry| {
            let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
            let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
            let data = &raw[offset..offset + size];
            // PNG entries over 256px share ICO's 0x00 size marker with 256px entries.
            if data.starts_with(b"\x89PNG\r\n\x1a\n") {
                let w = u32::from_be_bytes(data[16..20].try_into().unwrap());
                let h = u32::from_be_bytes(data[20..24].try_into().unwrap());
                if w > 256 || h > 256 {
                    return None;
                }
            }
            Some((entry, data))
        })
        .collect::<Vec<_>>();
    assert!(!frames.is_empty());
    let mut ico = raw[..4].to_vec();
    ico.extend_from_slice(&(frames.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * frames.len();
    for (entry, data) in &frames {
        ico.extend_from_slice(&entry[..12]);
        ico.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += data.len();
    }
    for (_, data) in frames {
        ico.extend_from_slice(data);
    }
    fs::write(dir.join("windows.ico"), ico).unwrap();
    let rc = fs::read_to_string("ui/native.rc").unwrap();
    assert!(rc.contains("ui/akari/akari.ico"));
    let path = dir.join("native.rc");
    fs::write(&path, rc.replace("ui/akari/akari.ico", "windows.ico")).unwrap();
    path
}

// Slint tracks its generated inputs with cargo:rerun-if-changed. Rewriting
// identical files after Cargo's timestamp makes the next build perpetually dirty.
fn write_generated(path: &Path, data: impl AsRef<[u8]>) {
    let data = data.as_ref();
    if fs::read(path).as_deref().ok() != Some(data) {
        fs::write(path, data).unwrap();
    }
}

fn save_rgba(path: &Path, pixels: &image::RgbaImage) {
    let mut encoded = Vec::new();
    PngEncoder::new_with_quality(&mut encoded, CompressionType::Best, FilterType::Adaptive)
        .write_image(
            pixels.as_raw(),
            pixels.width(),
            pixels.height(),
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    assert_eq!(
        image::load_from_memory(&encoded)
            .unwrap()
            .to_rgba8()
            .as_raw(),
        pixels.as_raw()
    );
    write_generated(path, encoded);
}

fn main() {
    println!("cargo:rerun-if-changed=ui");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("native.res");
    let rc = env::var_os("AKARI_RC").unwrap_or_else(|| "rc.exe".into());
    let dir = out.parent().unwrap();
    let small = env::var_os("CARGO_FEATURE_SMALL_PACKAGE").is_some();
    // Keep the optional size report in Cargo's build directory, outside the release.
    println!("cargo:rerun-if-env-changed=AKARI_NATIVE_SIZE_MAP");
    if small
        && env::var_os("AKARI_NATIVE_SIZE_MAP").is_some()
        && env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        println!(
            "cargo:rustc-link-arg-bin=akari-native=/MAP:{}",
            dir.join("native.map").display()
        );
    }
    let mut compiler = Command::new(rc);
    let script = if small {
        compiler.current_dir(dir);
        windows_resources(dir)
    } else {
        PathBuf::from("ui/native.rc")
    };
    assert!(
        compiler
            .args(["/nologo", "/fo"])
            .arg(&out)
            .arg(script)
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-arg={}", out.display());
    // Embed only the display size of the original V6 rank artwork.
    println!("cargo:rerun-if-changed=vendor/ranks");
    let badges = [
        "unranked",
        "iron",
        "bronze",
        "silver",
        "gold",
        "platinum",
        "emerald",
        "diamond",
        "master",
        "grandmaster",
        "challenger",
    ];
    let mut icons = vec![];
    for badge in badges {
        let png = format!("{badge}.png");
        let img = image::open(format!("vendor/ranks/{png}")).unwrap();
        let thumb = img.resize(124, 124, image::imageops::FilterType::Lanczos3);
        save_rgba(&dir.join(&png), &thumb.to_rgba8());
        icons.push(format!("@image-url(\"{png}\")"));
    }
    let crests = format!(
        "export component Crest inherits Image {{in property<int> tier;private property<[image]> crests:[{}];source:crests[tier];image-fit:contain;}}",
        icons.join(",")
    );
    write_generated(&dir.join("crests.slint"), crests);
    let config =
        slint_build::CompilerConfiguration::new().with_include_paths(vec![dir.to_path_buf()]);
    slint_build::compile_with_config("ui/app.slint", config).unwrap()
}
