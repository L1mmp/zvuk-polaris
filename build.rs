use image::codecs::ico::{IcoEncoder, IcoFrame};
fn main() {
    println!("cargo:rerun-if-changed=assets/mobius.png");
    let dir = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let icon = dir.join("mobius.ico");
    let original = image::open("assets/mobius.png").unwrap().into_luma8();
    let mut frames = Vec::new();
    for size in [16, 24, 32, 48, 64, 128, 256] {
        let gray =
            image::imageops::resize(&original, size, size, image::imageops::FilterType::Lanczos3);
        let mut pixels = Vec::new();
        for p in gray.pixels() {
            // Compensate for small dots merging when Windows scales down the emblem.
            let intensity = (p[0] as f32 * if size <= 64 { 1.86 } else { 1.15 }).min(255.) as u8;
            let alpha = intensity.saturating_mul(7);
            let ink = intensity.saturating_mul(2);
            pixels.extend_from_slice(&[ink, ink, ink, alpha]);
        }
        if size == 32 {
            std::fs::write(dir.join("mobius.rgba"), &pixels).unwrap();
        }
        frames
            .push(IcoFrame::as_png(&pixels, size, size, image::ExtendedColorType::Rgba8).unwrap());
    }
    IcoEncoder::new(std::fs::File::create(&icon).unwrap())
        .encode_images(&frames)
        .unwrap();
    winresource::WindowsResource::new()
        .set_icon(icon.to_str().unwrap())
        .set("ProductName", "Звук")
        .compile()
        .unwrap();
}
