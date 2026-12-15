use resvg::{tiny_skia, usvg};
use std::{env, fs, path::PathBuf};
fn render(source: &str, width: u32) -> Vec<u8> {
    let doc = usvg::Tree::from_data(&fs::read(source).unwrap(), &usvg::Options::default()).unwrap();
    let scale = width as f32 / doc.size().width();
    let mut surface =
        tiny_skia::Pixmap::new(width, (doc.size().height() * scale).round() as u32).unwrap();
    resvg::render(
        &doc,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut surface.as_mut(),
    );
    surface.encode_png().unwrap()
}

fn main() {
    println!("cargo:rerun-if-changed=assets/mark.svg");
    println!("cargo:rerun-if-changed=assets/drop.svg");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for (source, name) in [
        ("LICENSE", "license.txt"),
        ("THIRD_PARTY_NOTICES.txt", "notices.txt"),
    ] {
        println!("cargo:rerun-if-changed={source}");
        fs::copy(source, out.join(name)).unwrap();
    }
    println!("cargo:rerun-if-changed=assets/tools");
    for entry in fs::read_dir("assets/tools").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|s| s == "svg") {
            let name = path.with_extension("png");
            fs::write(
                out.join(name.file_name().unwrap()),
                render(path.to_str().unwrap(), 120),
            )
            .unwrap();
        }
    }
    fs::write(out.join("drop.png"), render("assets/drop.svg", 948)).unwrap();
    fs::write(out.join("mark.png"), render("assets/mark.svg", 128)).unwrap();
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut icon = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = Vec::new();
    for size in sizes {
        let png = render("assets/mark.svg", size);
        let offset = 6 + 16 * sizes.len() + images.len();
        icon.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        icon.extend((png.len() as u32).to_le_bytes());
        icon.extend((offset as u32).to_le_bytes());
        images.extend(png);
    }
    icon.extend(images);
    fs::write(out.join("zipturn.ico"), icon).unwrap();
    let rc = out.join("zipturn.rc");
    let version = env!("CARGO_PKG_VERSION");
    let numbers = format!(
        "{},{},{},0",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH")
    );
    let resources = format!(
        r#"1 ICON "zipturn.ico"
101 RCDATA "license.txt"
102 RCDATA "notices.txt"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904b0"
  BEGIN
   VALUE "FileDescription", "Zipturn\0"
   VALUE "FileVersion", "{version}\0"
   VALUE "LegalCopyright", "Copyright (c) 2026 ShiroKSH\0"
   VALUE "ProductName", "Zipturn\0"
   VALUE "ProductVersion", "{version}\0"
   VALUE "OriginalFilename", "Zipturn.exe\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x409, 1200
 END
END
"#
    );
    fs::write(&rc, resources).unwrap();
    embed_resource::compile(
        rc,
        embed_resource::ParamsIncludeDirs([out.to_str().unwrap()]),
    )
    .manifest_required()
    .unwrap();
}
