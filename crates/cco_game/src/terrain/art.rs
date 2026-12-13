//! Optional original artwork. Filenames come from the client, never from a map.
use super::Material;
use image::{
    ImageReader, RgbaImage,
    imageops::{FilterType, resize},
};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, BufReader},
    path::Path,
};

/// The file and the decoded image have independent limits.
fn decode(path: &Path) -> io::Result<RgbaImage> {
    let file = File::open(path)?;
    if file.metadata()?.len() > 8 * 1024 * 1024 {
        return Err(io::Error::other("PNG exceeds 8 MiB"));
    }
    let mut reader = ImageReader::with_format(BufReader::new(file), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(1024);
    limits.max_image_height = Some(1024);
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    let source = reader.decode().map_err(io::Error::other)?;
    if source.width() != source.height() || source.width() < 8 {
        return Err(io::Error::other(
            "expected a square PNG from 8 to 1024 pixels",
        ));
    }
    Ok(source.into_rgba8())
}

/// Keep original texels for map switches and a small filtered version
/// matching four tiles at the current ground resolution.
#[derive(Default)]
pub(super) struct Art {
    sources: BTreeMap<Material, RgbaImage>,
    samples: BTreeMap<Material, RgbaImage>,
    pitch: usize,
}

impl Art {
    /// An absent or damaged material leaves every other override usable.
    pub(super) fn load(dir: &Path) -> Self {
        let mut art = Self::default();
        for (material, name) in Material::FILES {
            let path = dir.join(name);
            match decode(&path) {
                Ok(image) => {
                    bevy::log::info!("Loaded terrain {}", path.display());
                    art.sources.insert(material, image);
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(e) => bevy::log::warn!("Using generated terrain for {}: {e}", path.display()),
            }
        }
        art
    }

    /// Downsample at most once per pitch change, outside the drawing loop.
    pub(super) fn prepare(&mut self, pitch: usize) {
        if self.pitch != pitch {
            self.pitch = pitch;
            let size = (pitch * 4) as u32;
            self.samples = self
                .sources
                .iter()
                .map(|(&m, img)| (m, resize(img, size, size, FilterType::Triangle)))
                .collect();
        }
    }

    pub(super) fn get(&self, m: Material) -> Option<&RgbaImage> {
        self.samples.get(&m)
    }
}
