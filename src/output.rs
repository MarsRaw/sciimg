pub mod dng;
pub mod saver;
pub mod standard;

use crate::image::Image;
use crate::output::dng::Dng;
use crate::output::saver::ImageSaver;
use crate::output::standard::StandardFormats;

use anyhow::{Result, anyhow};
use std::env;

use std::ffi::OsStr;
use std::path::Path;

#[derive(Debug, Copy, Clone, Eq, PartialEq, Default)]
pub enum OutputFormat {
    PNG,
    JPEG,
    #[default]
    TIFF,
    DNG,
}

impl OutputFormat {
    pub fn from_string(s: &str) -> Result<OutputFormat> {
        match s.to_uppercase().as_str() {
            "PNG" => Ok(OutputFormat::PNG),
            "JPG" | "JPEG" => Ok(OutputFormat::JPEG),
            "TIF" | "TIFF" => Ok(OutputFormat::TIFF),
            "DNG" => Ok(OutputFormat::DNG),
            _ => Err(anyhow!("Invalid output format specified: {}", s)),
        }
    }
}

pub fn get_default_output_format() -> Result<OutputFormat> {
    if let Ok(output_format_str) = env::var("MARS_OUTPUT_FORMAT") {
        OutputFormat::from_string(&output_format_str)
    } else {
        Ok(OutputFormat::default())
    }
}

pub fn determine_output_format_from_filename<P: AsRef<Path>>(filename: P) -> Result<OutputFormat> {
    if let Some(extension) = filename.as_ref().extension().and_then(OsStr::to_str) {
        match extension.to_string().to_uppercase().as_str() {
            "DNG" => Ok(OutputFormat::DNG),
            "PNG" => Ok(OutputFormat::PNG),
            "TIF" | "TIFF" => Ok(OutputFormat::TIFF),
            "JPG" | "JPEG" => Ok(OutputFormat::JPEG),
            _ => Err(anyhow!(
                "Unable to determine output format or is an unsupported format: {}",
                extension
            )),
        }
    } else {
        Err(anyhow!("Unable to isolate filename extension"))
    }
}

pub fn replace_extension_with<P: AsRef<Path>>(filename: P, new_extension: &str) -> Result<String> {
    if let Some(new_filename) = filename.as_ref().with_extension(new_extension).to_str() {
        Ok(new_filename.to_string())
    } else {
        Err(anyhow!("Unable to replace filename"))
    }
}

pub fn replace_extension_for<P: AsRef<Path>>(filename: P, format: OutputFormat) -> Result<String> {
    match format {
        OutputFormat::DNG => replace_extension_with(filename, "dng"),
        OutputFormat::PNG => replace_extension_with(filename, "png"),
        OutputFormat::TIFF => replace_extension_with(filename, "tif"),
        OutputFormat::JPEG => replace_extension_with(filename, "jpg"),
    }
}

/// Saves an image to the specified path. The format (png, tiff, dng, etc) is determined from the
/// filename extension.
pub fn save_image_to<P: AsRef<Path>>(output_file_name: P, image: &Image) -> Result<()> {
    match determine_output_format_from_filename(&output_file_name) {
        Ok(format) => save_image_with_format(output_file_name, format, image),
        Err(why) => Err(why),
    }
}

/// Saves an image to the specified path. Forces an output format
pub fn save_image_with_format<P: AsRef<Path>>(
    output_file_name: P,
    format: OutputFormat,
    image: &Image,
) -> Result<()> {
    let corrected_output_file_name =
        if let Ok(filename) = replace_extension_for(output_file_name, format) {
            filename
        } else {
            return Err(anyhow!("Unexpected error with filename"));
        };

    let saver: Box<dyn ImageSaver> = match format {
        OutputFormat::DNG => Box::new(Dng {}),
        _ => Box::new(StandardFormats {}),
    };

    saver.save_image(&corrected_output_file_name, image)
}

pub fn save_image_mono_using_band<P: AsRef<Path>>(
    output_file_name: P,
    image: &Image,
    use_band: usize,
) -> Result<()> {
    match determine_output_format_from_filename(&output_file_name) {
        Ok(format) => {
            save_image_mono_using_band_with_format(output_file_name, format, image, use_band)
        }
        Err(why) => Err(why),
    }
}

pub fn save_image_mono_using_band_with_format<P: AsRef<Path>>(
    output_file_name: P,
    format: OutputFormat,
    image: &Image,
    use_band: usize,
) -> Result<()> {
    let corrected_output_file_name =
        if let Ok(filename) = replace_extension_for(output_file_name, format) {
            filename
        } else {
            return Err(anyhow!("Unexpected error with filename"));
        };

    let saver: Box<dyn ImageSaver> = match format {
        OutputFormat::DNG => Box::new(Dng {}),
        _ => Box::new(StandardFormats {}),
    };

    saver.save_image_mono(&corrected_output_file_name, image, use_band)
}
