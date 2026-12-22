use std::path::Path;

use crate::output;
use crate::output::OutputFormat;
use crate::resize::ResizeFilter;
use crate::{
    Mask, MaskVec, color, debayer, decompanding, enums, hotpixel, imagebuffer::ImageBuffer,
    imagebuffer::Offset, imagerot, inpaint, lowpass, max, min, noise, path, resize, vector::Vector,
};

use anyhow::{Result, anyhow};
use enums::ImageMode;
use image::{ColorType::*, DynamicImage, open};
use itertools::iproduct;

const GRAYSCALE_SCALAR_RED: f32 = 0.2125;
const GRAYSCALE_SCALAR_GREEN: f32 = 0.7154;
const GRAYSCALE_SCALAR_BLUE: f32 = 0.0721;

// A simple image raster buffer.
#[derive(Debug, Clone)]
pub struct Image {
    pub bands: Vec<ImageBuffer>,
    alpha: MaskVec, // Intended to work as an alpha transparency band
    uses_alpha: bool,
    pub width: usize,
    pub height: usize,
    mode: enums::ImageMode,
    empty: bool,
}

macro_rules! check_band_in_bounds {
    ($band:expr, $self:ident) => {
        if $band >= $self.bands.len() {
            panic!("Band index out of bounds: {}", $band);
        }
    };
}

impl Image {
    pub fn buffers(&self) -> &[ImageBuffer] {
        &self.bands
    }
}

fn image_uses_alpha(buffer: &DynamicImage) -> bool {
    matches!(buffer.color(), La8 | Rgba8 | La16 | Rgba16 | Rgba32F)
}

fn image_bitmode(buffer: &DynamicImage) -> enums::ImageMode {
    match buffer.color() {
        L8 | La8 | Rgb8 | Rgba8 => enums::ImageMode::U8BIT,
        L16 | La16 | Rgb16 | Rgba16 => enums::ImageMode::U16BIT,
        _ => panic!("Unsupported 32-bit image format"),
    }
}

macro_rules! load_image {
    ($image_data:expr, $has_alpha:ident, $image_mode:ident) => {{
        let dims = $image_data.dimensions();

        let width = dims.0 as usize;
        let height = dims.1 as usize;

        let mut rgbimage = if $has_alpha {
            Image::new_with_bands_masked(width, height, 3, $image_mode, true).unwrap()
        } else {
            Image::new_with_bands(width, height, 3, $image_mode).unwrap()
        };

        for y in 0..height {
            for x in 0..width {
                let pixel = $image_data.get_pixel(x as u32, y as u32);
                let red = pixel[0] as f32;
                let green = pixel[1] as f32;
                let blue = pixel[2] as f32;
                let alpha: f32 = pixel[3] as f32;

                rgbimage.put(x, y, red, 0);
                rgbimage.put(x, y, green, 1);
                rgbimage.put(x, y, blue, 2);

                if $has_alpha {
                    rgbimage.put_alpha(x, y, alpha > 0.0);
                }
            }
        }

        Ok(rgbimage)
    }};
}

#[allow(dead_code)]
impl Image {
    pub fn new(width: usize, height: usize, mode: enums::ImageMode) -> Result<Image> {
        Ok(Image {
            bands: vec![],
            alpha: MaskVec::new(),
            uses_alpha: false,
            width,
            height,
            mode,
            empty: false,
        })
    }

    pub fn new_with_bands(
        width: usize,
        height: usize,
        num_bands: usize,
        mode: enums::ImageMode,
    ) -> Result<Image> {
        let mut bands: Vec<ImageBuffer> = vec![];
        for _ in 0..num_bands {
            bands.push(ImageBuffer::new(width, height).unwrap());
        }
        Ok(Image {
            bands,
            alpha: MaskVec::new(),
            uses_alpha: false,
            width,
            height,
            mode,
            empty: false,
        })
    }

    pub fn new_with_bands_and_fill(
        width: usize,
        height: usize,
        num_bands: usize,
        mode: enums::ImageMode,
        fill_value: f32,
    ) -> Result<Image> {
        let mut bands: Vec<ImageBuffer> = vec![];
        for _ in 0..num_bands {
            bands.push(ImageBuffer::new_with_fill(width, height, fill_value).unwrap());
        }
        Ok(Image {
            bands,
            alpha: MaskVec::new(),
            uses_alpha: false,
            width,
            height,
            mode,
            empty: false,
        })
    }

    pub fn new_with_bands_masked(
        width: usize,
        height: usize,
        num_bands: usize,
        mode: enums::ImageMode,
        mask_value: bool,
    ) -> Result<Image> {
        let mut bands: Vec<ImageBuffer> = vec![];
        for _ in 0..num_bands {
            bands.push(ImageBuffer::new(width, height).unwrap());
        }

        Ok(Image {
            bands,
            alpha: MaskVec::fill_mask(width * height, mask_value),
            uses_alpha: true,
            width,
            height,
            mode,
            empty: false,
        })
    }

    pub fn new_empty() -> Result<Image> {
        Ok(Image {
            bands: vec![],
            alpha: MaskVec::new(),
            uses_alpha: false,
            width: 0,
            height: 0,
            mode: enums::ImageMode::U8BIT,
            empty: true,
        })
    }

    pub fn open_str<P: AsRef<Path>>(file_path: P) -> Result<Image> {
        Image::open(file_path)
    }

    pub fn open<P: AsRef<Path>>(file_path: P) -> Result<Image> {
        if !path::file_exists(&file_path) {
            panic!("File not found: {:?}", file_path.as_ref());
        }

        let buffer = open(file_path).unwrap();

        let has_alpha = image_uses_alpha(&buffer);
        let image_mode = image_bitmode(&buffer);

        match image_mode {
            enums::ImageMode::U8BIT => {
                let image_data = buffer.into_rgba8();
                load_image!(image_data, has_alpha, image_mode)
            }
            _ => {
                let image_data = buffer.into_rgba16();
                load_image!(image_data, has_alpha, image_mode)
            }
        }
    }

    /// Opens a JPEG file with optional high-frequency AC coefficient zeroing.
    /// This is useful for loading grayscale JPEGs that still have a Bayer filter pattern,
    /// as it reduces compression artifacts that appear as green blocks after debayering.
    ///
    /// # Arguments
    /// * `file_path` - Path to the JPEG file
    /// * `zero_high_freq_ac` - If true, zeros out the 63rd AC coefficient in DCT blocks
    pub fn open_bayer_jpeg<P: AsRef<Path>>(file_path: P, zero_high_freq_ac: bool) -> Result<Image> {
        if !path::file_exists(&file_path) {
            return Err(anyhow!("File not found: {:?}", file_path.as_ref()));
        }

        let file = std::fs::File::open(file_path)?;
        let mut decoder = jpeg_decoder::Decoder::new(file);

        // Note: This requires a patched version of jpeg-decoder with the
        // zero_high_frequency_ac() method.
        decoder.zero_high_frequency_ac(zero_high_freq_ac);

        // Suppress unused variable warning when the patch isn't applied
        let _ = zero_high_freq_ac;

        let pixels = decoder
            .decode()
            .map_err(|e| anyhow!("Failed to decode JPEG: {:?}", e))?;
        let metadata = decoder
            .info()
            .ok_or_else(|| anyhow!("Failed to get JPEG metadata"))?;

        let width = metadata.width as usize;
        let height = metadata.height as usize;

        // Determine the image mode and number of bands based on pixel format
        let (num_bands, mode) = match metadata.pixel_format {
            jpeg_decoder::PixelFormat::L8 => (1, enums::ImageMode::U8BIT),
            jpeg_decoder::PixelFormat::RGB24 => (3, enums::ImageMode::U8BIT),
            jpeg_decoder::PixelFormat::L16 => (1, enums::ImageMode::U16BIT),
            _ => return Err(anyhow!("Unsupported JPEG pixel format")),
        };

        let mut img = Image::new_with_bands(width, height, num_bands, mode)?;

        // Copy pixel data into image bands
        match metadata.pixel_format {
            jpeg_decoder::PixelFormat::L8 => {
                for y in 0..height {
                    for x in 0..width {
                        let idx = y * width + x;
                        img.put(x, y, pixels[idx] as f32, 0);
                    }
                }
            }
            jpeg_decoder::PixelFormat::RGB24 => {
                for y in 0..height {
                    for x in 0..width {
                        let idx = (y * width + x) * 3;
                        img.put(x, y, pixels[idx] as f32, 0); // R
                        img.put(x, y, pixels[idx + 1] as f32, 1); // G
                        img.put(x, y, pixels[idx + 2] as f32, 2); // B
                    }
                }
            }
            jpeg_decoder::PixelFormat::L16 => {
                for y in 0..height {
                    for x in 0..width {
                        let idx = (y * width + x) * 2;
                        let value = u16::from_be_bytes([pixels[idx], pixels[idx + 1]]);
                        img.put(x, y, value as f32, 0);
                    }
                }
            }
            _ => unreachable!(),
        }

        Ok(img)
    }

    pub fn new_from_buffers_rgb(
        red: &ImageBuffer,
        green: &ImageBuffer,
        blue: &ImageBuffer,
        mode: enums::ImageMode,
    ) -> Result<Image> {
        Ok(Image {
            bands: vec![red.clone(), green.clone(), blue.clone()],
            alpha: MaskVec::new(),
            uses_alpha: false,
            width: red.width,
            height: red.height,
            mode,
            empty: false,
        })
    }

    pub fn new_from_buffer_mono(lum: &ImageBuffer) -> Result<Image> {
        Ok(Image {
            bands: vec![lum.clone()],
            alpha: MaskVec::new(),
            uses_alpha: false,
            width: lum.width,
            height: lum.height,
            mode: lum.mode,
            empty: false,
        })
    }

    pub fn new_from_buffer_mono_use_mode(lum: &ImageBuffer, mode: ImageMode) -> Result<Image> {
        Ok(Image {
            bands: vec![lum.clone()],
            alpha: MaskVec::new(),
            uses_alpha: false,
            width: lum.width,
            height: lum.height,
            mode,
            empty: false,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.empty
    }

    pub fn get_mode(&self) -> enums::ImageMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: enums::ImageMode) {
        self.mode = mode;
    }

    pub fn num_bands(&self) -> usize {
        self.bands.len()
    }

    pub fn get_band(&self, band: usize) -> &ImageBuffer {
        check_band_in_bounds!(band, self);
        &self.bands[band]
    }

    pub fn set_band(&mut self, buffer: &ImageBuffer, band: usize) {
        if self.bands.len() <= band {
            panic!("Invalid band specified");
        }

        self.bands[band] = buffer.clone();
    }

    pub fn push_band(&mut self, buffer: &ImageBuffer) -> usize {
        self.bands.push(buffer.clone());
        self.num_bands()
    }

    pub fn divide_from_each(&mut self, other: &ImageBuffer) {
        if self.width != other.width || self.height != other.height {
            panic!("Array size mismatch");
        }

        for i in 0..self.bands.len() {
            self.bands[i].divide_mut(other);
        }
    }

    pub fn divide_into_each(&mut self, divisor: f32) {
        for i in 0..self.bands.len() {
            self.bands[i].divide_into_mut(divisor);
        }
    }

    pub fn add_to_each(&mut self, other: &ImageBuffer) {
        if self.width != other.width || self.height != other.height {
            panic!("Array size mismatch");
        }

        for i in 0..self.bands.len() {
            self.bands[i].add_mut(other);
        }
    }

    pub fn add(&mut self, other: &Image) {
        if self.width != other.width || self.height != other.height {
            panic!("Array size mismatch");
        }

        for i in 0..self.bands.len() {
            // Handle adding a mono 'other' to a multi-band self.
            let other_band = match other.num_bands() > i {
                true => i,
                false => 0,
            };
            self.bands[i].add_mut(other.get_band(other_band));
        }
    }

    pub fn gamma_band(&mut self, band: usize, gamma: f32) {
        check_band_in_bounds!(band, self);
        self.bands[band].power_mut(gamma);
    }

    pub fn gamma(&mut self, gamma: f32) {
        let (mn_all, mx_all) = self.get_min_max_all_channel();
        (0..self.bands.len()).for_each(|b| {
            self.gamma_band(b, gamma);
        });
        self.normalize_between(mn_all, mx_all);
    }

    pub fn levels(&mut self, black_level: f32, white_level: f32) {
        // (0..self.bands.len()).for_each(|b| {
        //     self.bands[b].levels_mut(black_level, white_level);
        // });
        let (mn_all, mx_all) = self.get_min_max_all_channel();
        let rng = match self.mode {
            enums::ImageMode::U8BIT => 256.0,
            enums::ImageMode::U16BIT => 65535.0,
            enums::ImageMode::U12BIT => 2033.0, // I know, not really. Will need to adjust later for NSYT ILT
        };

        let norm_min = (rng * black_level) + mn_all;
        let norm_max = (rng * white_level) + mn_all;

        (0..self.bands.len()).for_each(|b| {
            self.bands[b].clip_mut(norm_min, norm_max);
        });
        self.normalize_between(mn_all, mx_all);
    }

    pub fn levels_with_gamma(&mut self, black_level: f32, white_level: f32, gamma: f32) {
        self.levels(black_level, white_level);
        self.gamma(gamma);
    }

    pub fn put(&mut self, x: usize, y: usize, value: f32, band: usize) {
        if x < self.width && y < self.height {
            self.bands[band].put(x, y, value);
        } else {
            panic!("Invalid pixel coordinates");
        }
    }

    pub fn put_alpha(&mut self, x: usize, y: usize, value: bool) {
        if x < self.width && y < self.height {
            self.alpha.put_2d(self.width, self.height, x, y, value);
        } else {
            panic!("Invalid pixel coordinates");
        }
    }

    pub fn paste(&mut self, src: &Image, tl_x: usize, tl_y: usize) {
        for i in 0..self.bands.len() {
            self.bands[i].paste_mut(src.get_band(i), tl_x, tl_y);
        }
    }

    pub fn overlay(&mut self, other: &Image) -> Result<()> {
        if self.width != other.width || self.height != other.height {
            return Err(anyhow!(
                "Image overlay error: Image dimensions do not match"
            ));
        }

        // This works like using "Lighten Only in photoshop". For each pixel,
        // this will check whether the input image grayscale value is greater
        // than the composite image. If it is, it will set that value into the
        // composite image.
        iproduct!(0..self.height, 0..self.width).for_each(|(y, x)| {
            let self_gray = self.get_pixel_grayscale(x, y);
            let other_gray = other.get_pixel_grayscale(x, y);
            if other_gray > self_gray {
                for b in 0..self.num_bands() {
                    let other_pixel_value = other.get_band(b).get(x, y);
                    self.put(x, y, other_pixel_value, b);
                }
            }
        });

        Ok(())
    }

    pub fn get_pixel_grayscale(&self, x: usize, y: usize) -> f32 {
        if self.num_bands() == 1 {
            self.bands[0].get(x, y)
        } else if self.num_bands() == 3 {
            let r = self.bands[0].get(x, y);
            let g = self.bands[1].get(x, y);
            let b = self.bands[2].get(x, y);
            r * GRAYSCALE_SCALAR_RED + g * GRAYSCALE_SCALAR_GREEN + b * GRAYSCALE_SCALAR_BLUE
        } else {
            panic!("Unsupported number of iamge bands for grayscale calculation");
        }
    }

    pub fn get_alpha_at(&self, x: usize, y: usize) -> bool {
        if self.uses_alpha {
            self.alpha.get_2d(self.width, self.height, x, y)
        } else {
            true
        }
    }

    // Doesn't do anything if alpha is already enabled.
    pub fn init_alpha(&mut self) {
        if !self.uses_alpha {
            self.uses_alpha = true;
            self.alpha = MaskVec::new_mask(self.width * self.height);
        }
    }

    pub fn clear_alpha(&mut self) {
        if self.uses_alpha {
            self.alpha.clear_mask();
        }
    }

    pub fn is_using_alpha(&self) -> bool {
        self.uses_alpha
    }

    pub fn set_using_alpha(&mut self, uses_alpha: bool) {
        self.uses_alpha = uses_alpha;
    }

    pub fn apply_mask_to_band(&mut self, mask: &ImageBuffer, band: usize) {
        check_band_in_bounds!(band, self);
        self.bands[band].set_mask(mask);
    }

    pub fn clear_mask_on_band(&mut self, band: usize) {
        check_band_in_bounds!(band, self);
        self.bands[band].clear_mask();
    }

    pub fn copy_alpha_from(&mut self, src: &ImageBuffer) {
        self.alpha = ImageBuffer::buffer_to_mask(src);
    }

    #[deprecated]
    pub fn calibrate_band2(
        &mut self,
        band: usize,
        flat_field: &Option<Image>,
        dark_field: &Option<Image>,
        dark_flat_field: &Option<Image>,
        bias_field: &Option<Image>,
    ) {
        let flat = match flat_field {
            Some(b) => b.clone(),
            None => Image::new_with_bands_and_fill(
                self.width,
                self.height,
                self.num_bands(),
                self.mode,
                self.bands[band].mean(),
            )
            .unwrap(),
        };
        let dark = match dark_field {
            Some(b) => b.clone(),
            None => Image::new_with_bands_and_fill(
                self.width,
                self.height,
                self.num_bands(),
                self.mode,
                0.0,
            )
            .unwrap(),
        };
        let dark_flat = match dark_flat_field {
            Some(b) => b.clone(),
            None => Image::new_with_bands_and_fill(
                self.width,
                self.height,
                self.num_bands(),
                self.mode,
                0.0,
            )
            .unwrap(),
        };
        let bias = match bias_field {
            Some(b) => b.clone(),
            None => Image::new_with_bands_and_fill(
                self.width,
                self.height,
                self.num_bands(),
                self.mode,
                0.0,
            )
            .unwrap(),
        };

        let frame_minus_bias = self.bands[band].subtract(&bias.bands[band]).unwrap();
        let flat_minus_bias = flat.bands[band].subtract(&bias.bands[band]).unwrap();
        let flat_dark_minus_bias = dark_flat.bands[band].subtract(&bias.bands[band]).unwrap();
        let flat_minus_darkflat = flat_minus_bias.subtract(&flat_dark_minus_bias).unwrap();

        let dark_minus_bias = dark.bands[band].subtract(&bias.bands[band]).unwrap();

        let darkflat = flat_minus_darkflat.subtract(&dark_minus_bias).unwrap();
        let mean_flat = darkflat.mean();
        let frame_minus_dark = frame_minus_bias.subtract(&dark_minus_bias).unwrap();
        self.bands[band] = frame_minus_dark
            .scale(mean_flat)
            .unwrap()
            .divide(&flat_minus_darkflat)
            .unwrap();
    }

    #[deprecated]
    #[allow(deprecated)]
    pub fn calibrate2(
        &mut self,
        flat_field: &Option<Image>,
        dark_field: &Option<Image>,
        dark_flat_field: &Option<Image>,
        bias_field: &Option<Image>,
    ) {
        for i in 0..self.bands.len() {
            self.calibrate_band2(i, flat_field, dark_field, dark_flat_field, bias_field);
        }
    }

    #[deprecated]
    pub fn calibrate_band(
        &mut self,
        band: usize,
        flat_field: &Image,
        dark_field: &Image,
        dark_flat_field: &Image,
    ) {
        check_band_in_bounds!(band, self);

        if !flat_field.is_empty() && !dark_field.is_empty() && !dark_flat_field.is_empty() {
            let flat_minus_darkflat = flat_field.bands[band]
                .subtract(&dark_flat_field.bands[band])
                .unwrap();
            let darkflat = flat_minus_darkflat
                .subtract(&dark_field.bands[band])
                .unwrap();
            let mean_flat = darkflat.mean();
            let frame_minus_dark = self.bands[band].subtract(&dark_field.bands[band]).unwrap();
            self.bands[band] = frame_minus_dark
                .scale(mean_flat)
                .unwrap()
                .divide(&flat_minus_darkflat)
                .unwrap();
        } else if !flat_field.is_empty() && !dark_field.is_empty() {
            let darkflat = flat_field.bands[band]
                .subtract(&dark_field.bands[band])
                .unwrap();
            let mean_flat = darkflat.mean();
            let frame_minus_dark = self.bands[band].subtract(&dark_field.bands[band]).unwrap();
            self.bands[band] = frame_minus_dark
                .scale(mean_flat)
                .unwrap()
                .divide(&flat_field.bands[band])
                .unwrap();
        } else if !flat_field.is_empty() && dark_field.is_empty() {
            let mean_flat = flat_field.bands[band].mean();
            self.bands[band] = self.bands[band]
                .scale(mean_flat)
                .unwrap()
                .divide(&flat_field.bands[band])
                .unwrap();
        } else if flat_field.is_empty() && !dark_field.is_empty() {
            self.bands[band] = self.bands[band].subtract(&dark_field.bands[band]).unwrap();
        }
    }

    #[deprecated]
    #[allow(deprecated)]
    pub fn calibrate(&mut self, flat_field: &Image, dark_field: &Image, dark_flat_field: &Image) {
        for i in 0..self.bands.len() {
            self.calibrate_band(i, flat_field, dark_field, dark_flat_field);
        }
    }

    fn apply_flat_on_band(&mut self, band: usize, flat_buffer: &ImageBuffer) {
        let mean_flat = flat_buffer.mean();
        self.bands[band] = self.bands[band]
            .scale(mean_flat)
            .unwrap()
            .divide(flat_buffer)
            .unwrap();
    }

    pub fn apply_flat(&mut self, flat: &Image) {
        for i in 0..self.bands.len() {
            let flat_buffer = if flat.num_bands() > i {
                flat.get_band(i)
            } else {
                flat.get_band(0)
            };

            self.apply_flat_on_band(i, flat_buffer);
        }
    }

    pub fn flatfield(&mut self, flat: &Image) {
        self.apply_flat(flat);
    }

    pub fn apply_bias_subtraction(&mut self, bias: f32) {
        (0..self.bands.len()).for_each(|b| {
            self.bands[b].subtract_across_mut(bias);
        });
    }

    pub fn dark_signal_correction_with_ref_cols(&mut self, masked_col_index: usize) {
        (0..self.bands.len()).for_each(|b| {
            self.bands[b].dark_signal_correction_with_ref_cols(masked_col_index);
        });
    }

    pub fn desmear_ccd_image(&mut self, epsilon: f32) {
        (0..self.bands.len()).for_each(|b| {
            self.bands[b].desmear_ccd_image(epsilon);
        });
    }

    pub fn calc_center_of_mass_offset(&self, threshold: f32, band: usize) -> Offset {
        check_band_in_bounds!(band, self);

        self.bands[band].calc_center_of_mass_offset(threshold)
    }

    pub fn shift_band(&mut self, horiz: f32, vert: f32, band: usize) {
        check_band_in_bounds!(band, self);

        // Shifting using fractional amounts. It's not perfectly implemented yet, but I'll leave it until I think of how to improve it.
        self.bands[band] = self.bands[band].shift_interpolated(horiz, vert).unwrap();
    }

    pub fn shift(&mut self, horiz: f32, vert: f32) {
        for i in 0..self.bands.len() {
            self.shift_band(horiz, vert, i);
        }
    }

    pub fn compand(&mut self, ilt: &[u32; 256]) {
        for i in 0..self.bands.len() {
            decompanding::compand_buffer(&mut self.bands[i], ilt);
        }
        self.mode = enums::ImageMode::U8BIT;
    }

    pub fn decompand(&mut self, ilt: &[u32; 256]) {
        for i in 0..self.bands.len() {
            decompanding::decompand_buffer(&mut self.bands[i], ilt);
        }
        self.mode = enums::ImageMode::U12BIT;
    }

    pub fn debayer(&mut self) {
        self.debayer_with_method(debayer::DebayerMethod::AMaZE);
    }

    pub fn debayer_with_method(&mut self, method: debayer::DebayerMethod) {
        let use_band = 0;
        check_band_in_bounds!(use_band, self);

        let debayered = debayer::debayer(&self.bands[use_band], method).unwrap();
        self.bands = vec![
            debayered.bands[0].clone(),
            debayered.bands[1].clone(),
            debayered.bands[2].clone(),
        ];
    }

    pub fn reduce_color_noise(&mut self, amount: i32) {
        let orig_mode = self.mode;
        let (_, maxval) = self.get_min_max_all_channel();
        self.normalize_to_8bit_with_max(maxval);

        let result = noise::color_noise_reduction(&mut self.clone(), amount);
        for i in 0..self.bands.len() {
            self.bands[i] = result.bands[i].clone();
        }

        if orig_mode == enums::ImageMode::U12BIT {
            self.normalize_to_12bit_with_max(maxval, 255.0);
        } else if orig_mode == enums::ImageMode::U16BIT {
            self.normalize_to_16bit_with_max(255.0);
        }
    }

    pub fn apply_weight_on_band(&mut self, scalar: f32, band: usize) {
        check_band_in_bounds!(band, self);
        self.bands[band].scale_mut(scalar);
    }

    pub fn hot_pixel_correction_on_band(&mut self, window_size: i32, threshold: f32, band: usize) {
        check_band_in_bounds!(band, self);
        self.bands[band] = hotpixel::hot_pixel_detection(&self.bands[band], window_size, threshold)
            .unwrap()
            .buffer;
    }

    pub fn hot_pixel_correction(&mut self, window_size: i32, threshold: f32) {
        for i in 0..self.bands.len() {
            self.hot_pixel_correction_on_band(window_size, threshold, i);
        }
    }

    pub fn crop(&mut self, x: usize, y: usize, width: usize, height: usize) {
        for i in 0..self.bands.len() {
            self.bands[i] = self.bands[i].get_subframe(x, y, width, height).unwrap();
        }

        if !self.alpha.is_empty() {
            self.alpha = self
                .alpha
                .crop(self.width, self.height, x, y, width, height);
        }

        self.width = width;
        self.height = height;
    }

    pub fn rotate_band(&mut self, rotation_radians: f32, band: usize) {
        if band >= self.bands.len() {
            panic!("Band index {} out of bounds", band);
        }

        self.bands[band] =
            imagerot::rotate(&self.bands[band], rotation_radians).expect("Error rotating image");
    }

    pub fn rotate(&mut self, rotation_radians: f32) {
        for i in 0..self.bands.len() {
            self.rotate_band(rotation_radians, i);
        }
    }

    fn is_pixel_grayscale(&self, x: usize, y: usize) -> bool {
        if self.bands.len() <= 1 {
            return true;
        }

        let mut v = f32::MIN;

        for band in self.bands.iter().take(self.bands.len()) {
            let b = band.get(x, y);
            if v == f32::MIN {
                v = b;
            } else if v != b {
                return false;
            }
        }

        true
    }

    // This makes some assumptions and isn't perfect.
    pub fn is_grayscale(&self) -> bool {
        let tl = self.is_pixel_grayscale(30, 30);
        let bl = self.is_pixel_grayscale(30, self.height - 30);
        let tr = self.is_pixel_grayscale(self.width - 30, 30);
        let br = self.is_pixel_grayscale(self.width - 30, self.height - 30);

        let mid_x = self.width / 2;
        let mid_y = self.height / 2;

        let mtl = self.is_pixel_grayscale(mid_x - 20, mid_y - 20);
        let mbl = self.is_pixel_grayscale(mid_x - 20, mid_y + 20);
        let mtr = self.is_pixel_grayscale(mid_x + 20, mid_y - 20);
        let mbr = self.is_pixel_grayscale(mid_x + 20, mid_y + 20);

        tl && bl && tr && br && mtl && mbl && mtr && mbr
    }

    pub fn apply_inpaint_fix(&mut self, mask: &ImageBuffer) {
        let fixed = inpaint::apply_inpaint_to_buffer(self, mask).unwrap();
        self.bands = fixed.bands;

        // let mut new_r = fixed.red().clone();
        // self._red.copy_mask_to(&mut new_r);

        // let mut new_g = fixed.green().clone();
        // self._green.copy_mask_to(&mut new_g);

        // let mut new_b = fixed.blue().clone();
        // self._blue.copy_mask_to(&mut new_b);

        // self._red = new_r;
        // self._green = new_g;
        // self._blue = new_b;
    }

    pub fn get_min_max_all_channel(&self) -> (f32, f32) {
        let mut minval = f32::MAX;
        let mut maxval = f32::MIN;

        for band in self.bands.iter().take(self.bands.len()) {
            let mnmx = band.get_min_max();
            minval = min!(mnmx.min, minval);
            maxval = max!(mnmx.max, maxval);
        }

        (minval, maxval)
    }

    pub fn convert_colorspace(
        &mut self,
        from_colorspace: color::ColorSpaceType,
        to_colorspace: color::ColorSpaceType,
    ) -> Result<()> {
        if self.num_bands() != 3 {
            return Err(anyhow!(
                "Invalid image for three channel colorspace conversion"
            ));
        }

        let (_, prev_max) = self.get_min_max_all_channel();

        let converter = color::get_converter(from_colorspace, to_colorspace)?;

        iproduct!(0..self.height, 0..self.width).for_each(|(y, x)| {
            let c = color::Color {
                value: Vector::new(
                    self.bands[0].get(x, y) as f64,
                    self.bands[1].get(x, y) as f64,
                    self.bands[2].get(x, y) as f64,
                ),
                space: from_colorspace,
            };
            let converted = converter.convert(&c).unwrap();
            self.bands[0].put(x, y, converted.value.x as f32);
            self.bands[1].put(x, y, converted.value.y as f32);
            self.bands[2].put(x, y, converted.value.z as f32);
        });

        self.normalize_to_with_max(prev_max, prev_max.powf(1.0 / 2.2));

        Ok(())
    }

    fn color_range_determine_prep(&self) -> Image {
        let mut cloned = self.clone();

        // Here we need to correct for energetic particle hits, hot pixels, and outlier values.
        // To accomplish this, we perform a small-radius hot pixel correction and then a
        // low-pass blur. This is only for range determination, and not for the output image.
        // Testing will indicate whether this is more or less than we actually need to do to
        // accomplish this goal.
        cloned.hot_pixel_correction(4, 2.0);
        cloned = lowpass::lowpass(&cloned, 5);

        cloned
    }

    pub fn to_grayscale(&self) -> Result<Self> {
        if self.num_bands() == 1 {
            return Err(anyhow!("Cannot convert image to mono: Already mono"));
        } else if self.num_bands() != 3 {
            return Err(anyhow!(
                "Cannot convert image to mono: Needs a three band RGB image"
            ));
        }

        let mut band_0_scaled = match self.get_band(0).scale(0.2125) {
            Ok(b) => b,
            Err(why) => return Err(anyhow!("Failed to scale band values: {:?}", why)),
        };

        let band_1_scaled = match self.get_band(1).scale(0.7154) {
            Ok(b) => b,
            Err(why) => return Err(anyhow!("Failed to scale band values: {:?}", why)),
        };

        let band_2_scaled = match self.get_band(2).scale(0.0721) {
            Ok(b) => b,
            Err(why) => return Err(anyhow!("Failed to scale band values: {:?}", why)),
        };

        band_0_scaled.add_mut(&band_1_scaled);
        band_0_scaled.add_mut(&band_2_scaled);

        let mut new_mono_image = match Image::new_from_buffer_mono(&band_0_scaled) {
            Ok(mono) => mono,
            Err(why) => {
                return Err(anyhow!(
                    "Failed to create single band mono image: {:?}",
                    why
                ));
            }
        };

        new_mono_image.uses_alpha = self.uses_alpha;
        new_mono_image.alpha = self.alpha.clone();

        Ok(new_mono_image)
    }
}

pub trait SaveImage {
    fn save<P: AsRef<Path>>(&self, to_file: P) -> Result<()>;

    fn save_with_format<P: AsRef<Path>>(&self, to_file: P, format: OutputFormat) -> Result<()>;
}

impl SaveImage for Image {
    fn save<P: AsRef<Path>>(&self, to_file: P) -> Result<()> {
        match output::get_default_output_format() {
            Ok(format) => output::save_image_with_format(to_file, format, self),
            Err(why) => Err(why),
        }
    }

    fn save_with_format<P: AsRef<Path>>(&self, to_file: P, format: OutputFormat) -> Result<()> {
        output::save_image_with_format(to_file, format, self)
    }
}

pub trait ResizableImage {
    fn resize_to(&mut self, to_width: usize, to_height: usize) -> Result<()>;

    fn resize_to_with_filter(
        &mut self,
        to_width: usize,
        to_height: usize,
        filter: ResizeFilter,
    ) -> Result<()>;
}

impl ResizableImage for Image {
    fn resize_to(&mut self, to_width: usize, to_height: usize) -> Result<()> {
        self.resize_to_with_filter(to_width, to_height, ResizeFilter::Lanczos3)
    }

    fn resize_to_with_filter(
        &mut self,
        to_width: usize,
        to_height: usize,
        filter: ResizeFilter,
    ) -> Result<()> {
        self.bands = self
            .bands
            .iter()
            .map(|b| {
                resize::resize_to(b, to_width, to_height, filter).expect("Failed to resize image")
            })
            .collect();

        // If the alpha mask capacity is zero, then we're not using an alpha mask and there's
        // no need to resize it (indeed, you can't resize a zero-length array, so....)
        if !self.alpha.is_empty() {
            self.alpha = resize::resize_mask(
                &self.alpha,
                self.width,
                self.height,
                to_width,
                to_height,
                filter,
            )?;
        }

        self.width = to_width;
        self.height = to_height;

        Ok(())
    }
}

/// A predefined set of supported downsampling levels.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Default)]
pub enum DownsampleScale {
    #[default]
    ScaleFactor1,

    ScaleFactor2,

    ScaleFactor4,

    ScaleFactor8,
}

impl DownsampleScale {
    pub fn scalar(&self) -> usize {
        match self {
            Self::ScaleFactor1 => 1,
            Self::ScaleFactor2 => 2,
            Self::ScaleFactor4 => 4,
            Self::ScaleFactor8 => 8,
        }
    }

    pub fn from_scalar(scalar: usize) -> Result<Self> {
        match scalar {
            1 => Ok(Self::ScaleFactor1),
            2 => Ok(Self::ScaleFactor2),
            4 => Ok(Self::ScaleFactor4),
            8 => Ok(Self::ScaleFactor8),
            _ => Err(anyhow!("Invalid scale factor: {}", scalar)),
        }
    }
}

/// Similar to resizable but not.
pub trait DownsampleImage {
    fn downsample(&mut self, factor: DownsampleScale) -> Result<()>;
    fn downsample_with_filter(
        &mut self,
        factor: DownsampleScale,
        filter: ResizeFilter,
    ) -> Result<()>;
}

impl DownsampleImage for Image {
    fn downsample(&mut self, factor: DownsampleScale) -> Result<()> {
        self.downsample_with_filter(factor, ResizeFilter::Lanczos3)
    }

    fn downsample_with_filter(
        &mut self,
        factor: DownsampleScale,
        filter: ResizeFilter,
    ) -> Result<()> {
        if factor == DownsampleScale::ScaleFactor1 {
            return Ok(());
        }
        let d_w = self.width / factor.scalar();
        let d_h = self.height / factor.scalar();

        self.resize_to_with_filter(d_w, d_h, filter)?;

        Ok(())
    }
}

pub trait NormalizeImage {
    fn normalize_to_with_min_max(&mut self, to_min: f32, to_max: f32, from_min: f32, from_max: f32);

    fn normalize_band_to_with_min_max(
        &mut self,
        band: usize,
        to_min: f32,
        to_max: f32,
        from_min: f32,
        from_max: f32,
    );

    fn normalize_decorrelated(&mut self, max: f32);

    fn normalize_to_with_max(&mut self, to_max: f32, max: f32);

    fn normalize_to_16bit_decorrelated(&mut self);

    fn normalize_to_16bit_with_max(&mut self, max: f32);

    fn normalize_band_to_12bit(&mut self, band: usize, max12bit: f32);

    fn normalize_to_12bit(&mut self, max12bit: f32);

    fn normalize_to_8bit(&mut self);

    fn normalize_to_16bit(&mut self);

    fn normalize_16bit_to_8bit(&mut self);

    fn normalize_8bit_to_16bit(&mut self);

    fn normalize_between(&mut self, min: f32, max: f32);

    fn normalize_to_8bit_with_max(&mut self, max: f32);

    fn normalize_to_8bit_decorrelated(&mut self);

    fn normalize_to_12bit_with_max(&mut self, max12bit: f32, max: f32);
}

impl NormalizeImage for Image {
    fn normalize_to_with_min_max(
        &mut self,
        to_min: f32,
        to_max: f32,
        from_min: f32,
        from_max: f32,
    ) {
        (0..self.bands.len()).for_each(|b| {
            self.normalize_band_to_with_min_max(b, to_min, to_max, from_min, from_max);
        })
    }

    fn normalize_band_to_with_min_max(
        &mut self,
        band: usize,
        to_min: f32,
        to_max: f32,
        from_min: f32,
        from_max: f32,
    ) {
        self.set_band(
            &self
                .get_band(band)
                .normalize_force_minmax(to_min, to_max, from_min, from_max)
                .unwrap(),
            band,
        );
    }

    fn normalize_decorrelated(&mut self, max: f32) {
        let prepped = self.color_range_determine_prep();
        for b in 0..3 {
            let mm = prepped.get_band(b).get_min_max();
            self.normalize_band_to_with_min_max(b, 0.0, max, mm.min, mm.max);
        }

        self.set_mode(enums::ImageMode::U16BIT);
    }

    fn normalize_to_with_max(&mut self, to_max: f32, max: f32) {
        for i in 0..self.bands.len() {
            self.bands[i] = self.bands[i]
                .normalize_force_minmax(0.0, to_max, 0.0, max)
                .unwrap();
            self.bands[i].clip_mut(0.0, to_max);
        }
        self.mode = enums::ImageMode::U16BIT;
    }

    fn normalize_to_16bit_decorrelated(&mut self) {
        self.normalize_decorrelated(65535.0);
        self.mode = enums::ImageMode::U16BIT;
    }

    fn normalize_to_16bit_with_max(&mut self, max: f32) {
        for i in 0..self.bands.len() {
            self.bands[i] = self.bands[i]
                .normalize_force_minmax(0.0, 65535.0, 0.0, max)
                .unwrap();
            self.bands[i].clip_mut(0.0, 65535.0);
        }
        self.mode = enums::ImageMode::U16BIT;
    }

    fn normalize_band_to_12bit(&mut self, band: usize, max12bit: f32) {
        check_band_in_bounds!(band, self);
        let mnmx = self.bands[band].get_min_max();
        self.normalize_to_12bit_with_max(max12bit, mnmx.max);
    }

    fn normalize_to_12bit(&mut self, max12bit: f32) {
        let (_, maxval) = self.get_min_max_all_channel();
        self.normalize_to_12bit_with_max(max12bit, maxval);
    }

    fn normalize_to_8bit(&mut self) {
        let (_, maxval) = self.get_min_max_all_channel();
        self.normalize_to_8bit_with_max(maxval);
    }

    fn normalize_to_16bit(&mut self) {
        let (_, maxval) = self.get_min_max_all_channel();
        self.normalize_to_16bit_with_max(maxval);
    }

    fn normalize_16bit_to_8bit(&mut self) {
        self.normalize_to_8bit_with_max(65535.0);
    }

    fn normalize_8bit_to_16bit(&mut self) {
        self.normalize_to_16bit_with_max(255.0);
    }

    fn normalize_between(&mut self, min: f32, max: f32) {
        for i in 0..self.bands.len() {
            self.bands[i] = self.bands[i].normalize(min, max).unwrap();
        }
    }

    fn normalize_to_8bit_with_max(&mut self, max: f32) {
        for i in 0..self.bands.len() {
            self.bands[i] = self.bands[i]
                .normalize_force_minmax(0.0, 255.0, 0.0, max)
                .unwrap();
            self.bands[i].clip_mut(0.0, 255.0);
        }
        self.mode = enums::ImageMode::U8BIT;
    }

    fn normalize_to_8bit_decorrelated(&mut self) {
        self.normalize_decorrelated(255.0);
        self.mode = enums::ImageMode::U8BIT;
    }

    fn normalize_to_12bit_with_max(&mut self, max12bit: f32, max: f32) {
        for i in 0..self.bands.len() {
            self.bands[i] = self.bands[i]
                .normalize_force_minmax(0.0, max12bit, 0.0, max)
                .unwrap();
        }
        self.mode = enums::ImageMode::U12BIT;
    }
}
