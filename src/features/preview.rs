use crate::{entities::Archive, shared::Job};
use anyhow::{Context, Result, ensure};
use image::{ImageFormat, ImageReader, Limits};
use std::io::{Cursor, Read};

pub enum Preview {
    Text(String),
    Photo {
        png: Vec<u8>,
        width: u32,
        height: u32,
    },
    Info {
        method: String,
        crc: Option<u32>,
    },
}

pub fn preview(archive: &Archive, id: usize, job: &Job) -> Result<Preview> {
    let item = archive.items.get(id).context("No such entry")?;
    let info = Preview::Info {
        method: archive.format.clone(),
        crc: item.crc,
    };
    let ext = item
        .path
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let format = match ext.as_str() {
        "png" => Some(ImageFormat::Png),
        "jpg" | "jpeg" => Some(ImageFormat::Jpeg),
        "webp" => Some(ImageFormat::WebP),
        _ => None,
    };
    if item.folder
        || item.bytes
            > if format.is_some() {
                12 * 1024 * 1024
            } else {
                256 * 1024
            }
    {
        return Ok(info);
    }
    let mut data = Vec::new();
    archive.read_many(&[id], job, |_, entry| {
        entry.take(item.bytes + 1).read_to_end(&mut data)?;
        ensure!(data.len() as u64 == item.bytes, "Invalid entry size");
        Ok(())
    })?;
    job.check()?;
    if let Some(format) = format {
        let mut decoder = ImageReader::with_format(Cursor::new(data), format);
        let mut limits = Limits::default();
        limits.max_image_width = Some(6000);
        limits.max_image_height = Some(6000);
        limits.max_alloc = Some(96 * 1024 * 1024);
        decoder.limits(limits);
        let img = decoder.decode()?;
        let (width, height) = (img.width(), img.height());
        let pic = if width > 1350 || height > 840 {
            img.thumbnail(1350, 840)
        } else {
            img
        };
        let mut buf = Cursor::new(Vec::new());
        pic.write_to(&mut buf, ImageFormat::Png)?;
        job.check()?;
        return Ok(Preview::Photo {
            png: buf.into_inner(),
            width,
            height,
        });
    }
    if !data.contains(&0)
        && let Ok(text) = String::from_utf8(data)
    {
        let mut content = text.chars().take(16_384).collect::<String>();
        if content.len() < text.len() {
            content.push_str("\n…");
        }
        return Ok(Preview::Text(content));
    }
    Ok(info)
}
