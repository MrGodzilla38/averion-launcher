//! Read-only lookup of a Java Edition player's public skin.
use crate::api::{self, Https, cache as api_cache, mojang as mojang_api};
use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::{StatusCode, Url};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, io::Cursor, path::Path, time::Duration};

const SKIN_CACHE_AGE: Duration = Duration::from_secs(60 * 60);

pub(crate) struct Bitmap {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl Bitmap {
    pub(crate) fn new(width: u32, height: u32) -> Option<Self> {
        let len = usize::try_from(width)
            .ok()?
            .checked_mul(usize::try_from(height).ok()?)?
            .checked_mul(4)?;
        if width == 0 || height == 0 {
            return None;
        }
        Some(Self {
            width,
            height,
            data: vec![0; len],
        })
    }

    pub(crate) fn from_vec(data: Vec<u8>, width: u32, height: u32) -> Option<Self> {
        let len = usize::try_from(width)
            .ok()?
            .checked_mul(usize::try_from(height).ok()?)?
            .checked_mul(4)?;
        if width == 0 || height == 0 || data.len() != len {
            return None;
        }
        Some(Self {
            width,
            height,
            data,
        })
    }

    pub(crate) fn width(&self) -> u32 {
        self.width
    }

    pub(crate) fn height(&self) -> u32 {
        self.height
    }

    pub(crate) fn data(&self) -> &[u8] {
        &self.data
    }

    pub(crate) fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    pub(crate) fn fill(&mut self, rgba: [u8; 4]) {
        let [r, g, b, a] = rgba;
        let alpha = u16::from(a);
        let pixel = [
            ((u16::from(r) * alpha + 127) / 255) as u8,
            ((u16::from(g) * alpha + 127) / 255) as u8,
            ((u16::from(b) * alpha + 127) / 255) as u8,
            a,
        ];
        for chunk in self.data.as_chunks_mut::<4>().0 {
            chunk.copy_from_slice(&pixel);
        }
    }

    pub(crate) fn crop(&self, x: u32, y: u32, width: u32, height: u32) -> Option<Self> {
        let end_x = x.checked_add(width)?;
        let end_y = y.checked_add(height)?;
        if end_x > self.width || end_y > self.height {
            return None;
        }
        let mut out = Self::new(width, height)?;
        let src_stride = self.width as usize * 4;
        let dst_stride = width as usize * 4;
        let x_offset = x as usize * 4;
        for row in 0..height as usize {
            let src_start = (y as usize + row) * src_stride + x_offset;
            let dst_start = row * dst_stride;
            out.data[dst_start..dst_start + dst_stride]
                .copy_from_slice(&self.data[src_start..src_start + dst_stride]);
        }
        Some(out)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Missing,
    Unavailable,
}

pub(crate) struct Skin {
    pub texture: Bitmap,
    pub slim: bool,
}

#[derive(Deserialize)]
struct Player {
    id: String,
    name: String,
}

#[derive(Deserialize)]
struct Profile {
    id: String,
    properties: Vec<Property>,
}

#[derive(Deserialize)]
struct Property {
    name: String,
    value: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Textures {
    profile_id: String,
    textures: TextureEntries,
}

#[derive(Deserialize)]
struct TextureEntries {
    #[serde(rename = "SKIN")]
    skin: Option<Texture>,
}

#[derive(Deserialize)]
struct Texture {
    url: String,
    metadata: Option<TextureMetadata>,
}

#[derive(Deserialize)]
struct TextureMetadata {
    model: String,
}

#[derive(Serialize, Deserialize)]
struct CachedSkinMeta {
    digest: String,
    slim: bool,
}

pub(crate) async fn lookup_cached(
    https: &Https,
    cache_dir: Option<&Path>,
    name: &str,
) -> Result<Skin, Error> {
    super::validate_name(name).map_err(|_| Error::Missing)?;
    if let Some(dir) = cache_dir
        && let Some(cached) = read_cached_skin(dir, name)
    {
        return Ok(cached);
    }

    let url = mojang_api::player_lookup_url(name).ok_or(Error::Unavailable)?;
    let player: Player = match metadata(https, url, 4096).await {
        Ok(bytes) => json(&bytes)?,
        Err(Error::Missing) => {
            if let Some(dir) = cache_dir {
                clear_cached_skin(dir, name);
            }
            return Err(Error::Missing);
        }
        Err(error) => return Err(error),
    };
    if !player.name.eq_ignore_ascii_case(name) || !valid_hex(&player.id, 32) {
        return Err(Error::Unavailable);
    }

    let url = mojang_api::session_profile_url(&player.id).ok_or(Error::Unavailable)?;
    let session_bytes = metadata(https, url, 16 * 1024).await?;
    let (url, digest, slim) = match skin_texture(&session_bytes, &player.id) {
        Ok(parts) => parts,
        Err(Error::Missing) => {
            if let Some(dir) = cache_dir {
                clear_cached_skin(dir, name);
            }
            return Err(Error::Missing);
        }
        Err(error) => return Err(error),
    };
    let bytes = metadata(https, url, 64 * 1024).await?;
    if Sha256::digest(&bytes).as_slice() != digest {
        return Err(Error::Unavailable);
    }
    let texture = decode(&bytes)?;
    if let Some(dir) = cache_dir {
        let digest_hex = hex_sha256(&digest);
        let _ = write_cached_skin(dir, name, &digest_hex, slim, &bytes);
    }
    Ok(Skin {
        slim: slim && texture.height() == 64,
        texture,
    })
}

fn cache_paths(dir: &Path, name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let key = name.to_ascii_lowercase();
    (
        dir.join(format!("{key}.meta.cache")),
        dir.join(format!("{key}.png")),
    )
}

fn read_cached_skin(dir: &Path, name: &str) -> Option<Skin> {
    let (meta_path, image_path) = cache_paths(dir, name);
    let meta_bytes = api_cache::read(&meta_path, Some(SKIN_CACHE_AGE), 1024).ok()??;
    let meta: CachedSkinMeta = serde_json::from_slice(&meta_bytes).ok()?;
    let expected = parse_sha256(&meta.digest)?;
    let image_bytes =
        api_cache::read_image(&image_path, Some(SKIN_CACHE_AGE), 64 * 1024).ok()??;
    if Sha256::digest(&image_bytes).as_slice() != expected {
        return None;
    }
    let texture = decode(&image_bytes).ok()?;
    Some(Skin {
        slim: meta.slim && texture.height() == 64,
        texture,
    })
}

fn write_cached_skin(
    dir: &Path,
    name: &str,
    digest_hex: &str,
    slim: bool,
    png_bytes: &[u8],
) -> std::io::Result<()> {
    clear_cached_skin(dir, name);
    let (meta_path, image_path) = cache_paths(dir, name);
    let meta = serde_json::to_vec(&CachedSkinMeta {
        digest: digest_hex.to_owned(),
        slim,
    })
    .map_err(|_| std::io::ErrorKind::InvalidData)?;
    api_cache::write_image_replacing(&image_path, png_bytes)?;
    api_cache::write_replacing(&meta_path, &meta, &[])?;
    Ok(())
}

fn clear_cached_skin(dir: &Path, name: &str) {
    let (meta_path, image_path) = cache_paths(dir, name);
    if api_cache::open_owned(&meta_path).is_ok_and(|opened| opened.is_some()) {
        let _ = fs::remove_file(&meta_path);
    }
    if fs::symlink_metadata(&image_path)
        .is_ok_and(|metadata| metadata.is_file() && !crate::game_directory::is_link(&metadata))
    {
        let _ = fs::remove_file(&image_path);
    }
}

fn parse_sha256(value: &str) -> Option<[u8; 32]> {
    if !valid_hex(value, 64) {
        return None;
    }
    let mut hash = [0; 32];
    for (index, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&value[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(hash)
}

fn hex_sha256(bytes: &[u8; 32]) -> String {
    use std::fmt::Write;
    let mut value = String::with_capacity(64);
    for byte in bytes {
        write!(value, "{byte:02x}").expect("writing to a String cannot fail");
    }
    value
}

async fn metadata(https: &Https, url: Url, limit: usize) -> Result<Vec<u8>, Error> {
    mojang_api::fetch_metadata(https, url, limit)
        .await
        .map_err(|error| match error {
            api::Error::Status(StatusCode::NOT_FOUND | StatusCode::NO_CONTENT, _) => Error::Missing,
            _ => Error::Unavailable,
        })
}

fn json<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, Error> {
    serde_json::from_slice(bytes).map_err(|_| Error::Unavailable)
}

fn valid_hex(value: &str, length: usize) -> bool {
    value.len() == length && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn skin_texture(bytes: &[u8], expected_id: &str) -> Result<(Url, [u8; 32], bool), Error> {
    let profile: Profile = json(bytes)?;
    if !profile.id.eq_ignore_ascii_case(expected_id) {
        return Err(Error::Unavailable);
    }
    let property = profile
        .properties
        .into_iter()
        .find(|property| property.name == "textures")
        .ok_or(Error::Missing)?;
    let decoded = STANDARD
        .decode(property.value)
        .map_err(|_| Error::Unavailable)?;
    let textures: Textures = json(&decoded)?;
    if !textures.profile_id.eq_ignore_ascii_case(expected_id) {
        return Err(Error::Unavailable);
    }

    let skin = textures.textures.skin.ok_or(Error::Missing)?;
    let source = Url::parse(&skin.url).map_err(|_| Error::Unavailable)?;
    let trusted_host = Url::parse(crate::config::env::get("AVERION_SKIN_TEXTURE_URL"))
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned));
    if !matches!(source.scheme(), "http" | "https")
        || trusted_host.as_deref() != source.host_str()
        || source.port().is_some()
        || !source.username().is_empty()
        || source.password().is_some()
        || source.query().is_some()
        || source.fragment().is_some()
    {
        return Err(Error::Unavailable);
    }
    let digest = source
        .path()
        .strip_prefix("/texture/")
        .filter(|value| valid_hex(value, 64))
        .ok_or(Error::Unavailable)?;
    let url = mojang_api::skin_texture_url(digest).ok_or(Error::Unavailable)?;
    let mut hash = [0; 32];
    for (index, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&digest[index * 2..index * 2 + 2], 16)
            .map_err(|_| Error::Unavailable)?;
    }
    Ok((
        url,
        hash,
        skin.metadata
            .is_some_and(|metadata| metadata.model == "slim"),
    ))
}

fn decode(bytes: &[u8]) -> Result<Bitmap, Error> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_limits(png::Limits { bytes: 256 * 1024 });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let header = decoder.read_header_info().map_err(|_| Error::Unavailable)?;
    if header.width != 64 || !matches!(header.height, 32 | 64) {
        return Err(Error::Unavailable);
    }
    let mut reader = decoder.read_info().map_err(|_| Error::Unavailable)?;
    if reader.info().animation_control.is_some() {
        return Err(Error::Unavailable);
    }
    let mut decoded = vec![0; reader.output_buffer_size().ok_or(Error::Unavailable)?];
    let frame = reader
        .next_frame(&mut decoded)
        .map_err(|_| Error::Unavailable)?;
    use png::ColorType::*;
    let mut premultiplied = Vec::with_capacity(frame.width as usize * frame.height as usize * 4);
    for pixel in decoded[..frame.buffer_size()].chunks_exact(frame.color_type.samples()) {
        let [r, g, b, a] = match (frame.color_type, pixel) {
            (Rgba, [r, g, b, a]) => [*r, *g, *b, *a],
            (Rgb, [r, g, b]) => [*r, *g, *b, 255],
            (GrayscaleAlpha, [gray, a]) => [*gray, *gray, *gray, *a],
            (Grayscale, [gray]) => [*gray, *gray, *gray, 255],
            _ => return Err(Error::Unavailable),
        };
        premultiplied
            .extend([r, g, b].map(|ink| ((u16::from(ink) * u16::from(a) + 127) / 255) as u8));
        premultiplied.push(a);
    }
    Bitmap::from_vec(premultiplied, frame.width, frame.height).ok_or(Error::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "853c80ef3c3749fdaa49938b674adae6";
    const HASH: &str = "7fd9ba42a7c81eeea22f1524271ae85a8e045ce0af5a6ae16c6406ae917e68b5";

    fn profile(texture_id: &str, texture: serde_json::Value) -> Vec<u8> {
        let value = STANDARD.encode(
            serde_json::json!({ "profileId": texture_id, "textures": texture }).to_string(),
        );
        serde_json::json!({
            "id": ID, "properties": [{ "name": "textures", "value": value }]
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn uses_only_the_selected_players_mojang_texture() {
        let base = crate::config::env::get("AVERION_SKIN_TEXTURE_URL");
        let host = reqwest::Url::parse(base)
            .unwrap()
            .host_str()
            .unwrap()
            .to_owned();
        let untrusted_host = crate::config::env::get("AVERION_TEST_UNTRUSTED_HOST");
        // The profile may reference the texture over plain HTTP; the launcher
        // must still rebuild the trusted HTTPS URL from .env.
        let texture = |url: String| {
            serde_json::json!({
                "SKIN": {
                    "url": url,
                    "metadata": { "model": "slim" }
                }
            })
        };
        let http_url = http_url_rebuilt(base, HASH);
        let (url, digest, slim) = skin_texture(&profile(ID, texture(http_url)), ID).unwrap();
        assert_eq!(url.as_str(), format!("{}{HASH}", base));
        assert_eq!(&digest[..3], &[0x7f, 0xd9, 0xba]);
        assert!(slim);
        assert_eq!(
            skin_texture(
                &profile(
                    ID,
                    texture(format!("{}{HASH}", base.replacen(&host, untrusted_host, 1)))
                ),
                ID
            ),
            Err(Error::Unavailable)
        );
        assert_eq!(
            skin_texture(&profile("other", texture(http_url_rebuilt(base, HASH))), ID),
            Err(Error::Unavailable)
        );
        assert_eq!(
            skin_texture(&profile(ID, serde_json::json!({})), ID),
            Err(Error::Missing)
        );
    }

    fn http_url_rebuilt(base: &str, hash: &str) -> String {
        format!("{}{hash}", base.replacen("https", "http", 1))
    }

    #[test]
    fn skin_cache_reads_verified_entries_and_replaces_on_rewrite() {
        let dir = tempfile::tempdir().unwrap();
        let make_png = |rgba: [u8; 4]| {
            let mut bytes = Vec::new();
            let mut encoder = png::Encoder::new(&mut bytes, 64, 64);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_color(png::ColorType::Rgba);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&rgba.repeat(64 * 64)).unwrap();
            writer.finish().unwrap();
            bytes
        };

        let first = make_png([10, 20, 30, 255]);
        let first_digest = hex_sha256(&Sha256::digest(&first).into());
        write_cached_skin(dir.path(), "Steve", &first_digest, false, &first).unwrap();
        let loaded = read_cached_skin(dir.path(), "steve").unwrap();
        assert!(!loaded.slim);
        assert_eq!(&loaded.texture.data()[..4], &[10, 20, 30, 255]);

        let second = make_png([40, 50, 60, 255]);
        let second_digest = hex_sha256(&Sha256::digest(&second).into());
        write_cached_skin(dir.path(), "Steve", &second_digest, true, &second).unwrap();
        let updated = read_cached_skin(dir.path(), "STEVE").unwrap();
        assert!(updated.slim);
        assert_eq!(&updated.texture.data()[..4], &[40, 50, 60, 255]);

        clear_cached_skin(dir.path(), "steve");
        assert!(read_cached_skin(dir.path(), "steve").is_none());
    }

    #[test]
    fn decodes_java_skin_sizes_and_preserves_overlay_alpha() {
        for (width, height) in [(64, 32), (64, 64), (65, 64)] {
            let mut bytes = Vec::new();
            let mut encoder = png::Encoder::new(&mut bytes, width, height);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_color(png::ColorType::Rgba);
            let mut writer = encoder.write_header().unwrap();
            writer
                .write_image_data(&[255, 128, 0, 128].repeat((width * height) as usize))
                .unwrap();
            writer.finish().unwrap();
            if width == 64 {
                let skin = decode(&bytes).unwrap();
                assert_eq!((skin.width(), skin.height()), (width, height));
                assert_eq!(&skin.data()[..4], &[128, 64, 0, 128]);
            } else {
                assert!(matches!(decode(&bytes), Err(Error::Unavailable)));
            }
        }
    }
}
