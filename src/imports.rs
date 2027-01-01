//! Imported GIFs use the same 320 × 192 canvas as the procedural scenes.
//! Preserve source RGB. Achromatic frames use just one byte per sample.
//! Frame end times are exclusive and measured in seconds from the loop start.
use image::{
    AnimationDecoder, ImageDecoder, Limits, Rgb, RgbImage, RgbaImage, codecs::gif::GifDecoder,
    imageops,
};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 192;
const MAX_BYTES: u64 = 16 * 1024 * 1024;
const MAX_EDGE: u32 = 1280;
const MAX_FRAMES: usize = 240;
const MAX_MS: u32 = 30_000;

pub struct Animation {
    pub frames: Vec<Frame>,
    pub duration: f64,
}

pub struct Frame {
    pub until: f64,
    pixels: Pixels,
}

#[derive(Debug, PartialEq)]
enum Pixels {
    Gray(Vec<u8>),
    Rgb(Vec<u8>),
}

impl Frame {
    pub fn rgb(&self, index: usize) -> [u8; 3] {
        match &self.pixels {
            Pixels::Gray(p) => [p[index]; 3],
            Pixels::Rgb(p) => p.as_chunks::<3>().0[index],
        }
    }
}

impl Animation {
    pub fn frame(&self, seconds: f64) -> &Frame {
        // Avoid losing a frame at decimal boundaries such as 0.30 % 0.26.
        // GIF time is quantized to 10 ms, so a nanosecond is immaterial.
        let t = (seconds.max(0.) + 1e-9).rem_euclid(self.duration);
        let i = self.frames.partition_point(|f| f.until <= t);
        &self.frames[i]
    }
}

pub fn decode(path: &Path) -> Result<Animation, String> {
    let file = File::open(path).map_err(|_| "Не удалось открыть GIF. Проверьте доступ к файлу.")?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Не удалось прочитать GIF.")?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Размер GIF превышает 16 МиБ.".into());
    }
    decode_bytes(&bytes)
}

fn decode_bytes(bytes: &[u8]) -> Result<Animation, String> {
    let mut decoder =
        GifDecoder::new(Cursor::new(bytes)).map_err(|_| "Выберите анимированный файл GIF.")?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || w > MAX_EDGE || h > MAX_EDGE {
        return Err("Ширина и высота GIF должны быть от 1 до 1280 пикселей.".into());
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(24 * 1024 * 1024);
    decoder
        .set_limits(limits)
        .map_err(|_| "Размер кадра GIF слишком большой.")?;
    let mut frames = Vec::new();
    let mut elapsed_ms = 0;
    // The iterator composites partial frames and applies GIF disposal. Retain
    // only the downsampled result, never a stack of full-resolution images.
    for frame in decoder.into_frames() {
        if frames.len() >= MAX_FRAMES {
            return Err(
                "В GIF больше 240 кадров. Уменьшите частоту кадров или длину ролика.".into(),
            );
        }
        let frame = frame.map_err(|_| "Не удалось прочитать кадр GIF. Проверьте файл.")?;
        let (num, den) = frame.delay().numer_denom_ms();
        elapsed_ms += if num == 0 { 100 } else { num / den };
        if elapsed_ms > MAX_MS {
            return Err("GIF длиннее 30 секунд. Обрежьте анимацию.".into());
        }
        frames.push(Frame {
            until: f64::from(elapsed_ms) / 1000.,
            pixels: fit(frame.buffer()),
        });
    }
    if frames.len() < 2 {
        return Err("Для заставки нужен GIF хотя бы с двумя кадрами.".into());
    }
    Ok(Animation {
        frames,
        duration: f64::from(elapsed_ms) / 1000.,
    })
}

fn fit(image: &RgbaImage) -> Pixels {
    let (w, h) = image.dimensions();
    // Composite onto black before filtering so transparent pixels cannot bleed.
    let rgb = RgbImage::from_fn(w, h, |x, y| {
        let [r, g, b, a] = image.get_pixel(x, y).0.map(u32::from);
        Rgb([r, g, b].map(|v| ((v * a + 127) / 255) as u8))
    });
    let scale = (WIDTH as f32 / w as f32).min(HEIGHT as f32 / h as f32);
    let width = ((w as f32 * scale).round() as u32).max(1);
    let height = ((h as f32 * scale).round() as u32).max(1);
    let frame = imageops::resize(&rgb, width, height, imageops::FilterType::Triangle);
    let canvas = if (width, height) == (WIDTH, HEIGHT) {
        frame
    } else {
        let mut canvas = RgbImage::new(WIDTH, HEIGHT);
        imageops::replace(
            &mut canvas,
            &frame,
            i64::from((WIDTH - width) / 2),
            i64::from((HEIGHT - height) / 2),
        );
        canvas
    };
    if canvas.pixels().all(|c| c[0] == c[1] && c[1] == c[2]) {
        Pixels::Gray(canvas.pixels().map(|c| c[0]).collect())
    } else {
        Pixels::Rgb(canvas.into_raw())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use image::{Delay, Rgba, codecs::gif::GifEncoder};

    pub(crate) fn gif(frames: &[(u32, [u8; 4])]) -> Vec<u8> {
        let mut bytes = Vec::new();
        GifEncoder::new(&mut bytes)
            .encode_frames(frames.iter().map(|&(ms, color)| {
                image::Frame::from_parts(
                    RgbaImage::from_pixel(2, 2, Rgba(color)),
                    0,
                    0,
                    Delay::from_numer_denom_ms(ms, 1),
                )
            }))
            .unwrap();
        bytes
    }

    #[test]
    fn unequal_delays_disposal_and_loop_boundary() {
        let bytes = gif(&[
            (40, [255; 4]),
            (120, [255, 255, 255, 0]),
            (0, [255, 0, 0, 255]),
        ]);
        let animation = decode_bytes(&bytes).unwrap();
        assert_eq!(animation.duration, 0.26);
        let first = animation.frame(0.);
        assert_eq!(first.rgb(63), [0; 3]);
        assert_eq!(first.rgb(64), [255; 3]);
        assert_eq!(first.rgb(255), [255; 3]);
        assert_eq!(first.rgb(256), [0; 3]);
        assert_eq!(animation.frame(0.039).rgb(160), [255; 3]);
        assert_eq!(animation.frame(0.04).rgb(160), [0; 3]);
        assert_eq!(animation.frame(0.159).rgb(160), [0; 3]);
        assert_eq!(animation.frame(0.16).rgb(160), [255, 0, 0]);
        assert_eq!(animation.frame(0.26).pixels, first.pixels);
        assert_eq!(animation.frame(0.30).rgb(160), [0; 3]);
    }

    #[test]
    fn blue_survives_as_braille_and_transparency_stays_empty() {
        let bytes = gif(&[(100, [0, 0, 255, 255]), (100, [0, 255, 0, 255])]);
        let animation = decode_bytes(&bytes).unwrap();
        assert_eq!(animation.frame(0.1).rgb(160), [0, 255, 0]);
        let thumb = crate::artwork::thumbnail(
            crate::custom::FIRST,
            Some(std::sync::Arc::new(animation)),
            Default::default(),
        );
        assert!(
            thumb
                .pixels
                .iter()
                .any(|c| c.b() == 255 && c.r() == 0 && c.g() == 0)
        );
        assert!(thumb.pixels.iter().all(|c| c.r() == 0 && c.g() == 0));
        assert_eq!(thumb[(0, 0)].a(), 0);
    }

    #[test]
    fn filtering_thumbnail_preserves_decoded_source() {
        use crate::gif_color::{Filter, Mode};
        let bytes = gif(&[(100, [245, 245, 245, 255]), (100, [0, 0, 255, 255])]);
        let source = std::sync::Arc::new(decode_bytes(&bytes).unwrap());
        let thumb = |f| crate::artwork::thumbnail(crate::custom::FIRST, Some(source.clone()), f);
        let filter = Filter {
            mode: Mode::Selective,
            ..Default::default()
        };
        assert!(thumb(filter).pixels.iter().all(|p| p.a() == 0));
        let gray = thumb(Filter {
            mode: Mode::Grayscale,
            ..filter
        });
        assert!(gray.pixels.iter().any(|p| p.a() != 0));
        assert!(gray.pixels.iter().all(|p| p.r() == p.g() && p.g() == p.b()));
        assert_eq!(source.frame(0.).rgb(160), [245; 3]);
        assert_eq!(source.frame(0.1).rgb(160), [0, 0, 255]);
    }

    #[test]
    fn rejects_non_gif_static_oversized_and_long_inputs() {
        assert!(decode_bytes(b"not an animation").is_err());
        assert!(decode_bytes(&gif(&[(40, [255; 4])])).is_err());
        let mut bytes = gif(&[(20_000, [255; 4]), (11_000, [0; 4])]);
        assert!(decode_bytes(&bytes).err().unwrap().contains("30 секунд"));
        bytes[6..8].copy_from_slice(&1281u16.to_le_bytes());
        assert!(decode_bytes(&bytes).err().unwrap().contains("1280"));
    }
}
