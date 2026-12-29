use crate::{enums::ImageMode, image::Image};

use anyhow::Result;

pub trait ImageSaver {
    // 16 bpp

    fn save_image_to_rgb_16bpp(&self, output_file_name: &str, image: &Image) -> Result<()>;
    fn save_image_to_rgba_16bpp(&self, output_file_name: &str, image: &Image) -> Result<()>;
    fn save_image_to_mono_16bpp(
        &self,
        output_file_name: &str,
        image: &Image,
        use_band: usize,
    ) -> Result<()>;

    // 8 bpp

    fn save_image_to_rgb_8bpp(&self, output_file_name: &str, image: &Image) -> Result<()>;
    fn save_image_to_rgba_8bpp(&self, output_file_name: &str, image: &Image) -> Result<()>;
    fn save_image_to_mono_8bpp(
        &self,
        output_file_name: &str,
        image: &Image,
        use_band: usize,
    ) -> Result<()>;

    fn save_image_rgb(&self, output_file_name: &str, image: &Image) -> Result<()> {
        match image.get_mode() {
            ImageMode::U8BIT => self.save_image_to_rgb_8bpp(output_file_name, image),
            ImageMode::U12BIT => todo!(),
            ImageMode::U16BIT => self.save_image_to_rgb_16bpp(output_file_name, image),
        }
    }

    fn save_image_rgba(&self, output_file_name: &str, image: &Image) -> Result<()> {
        match image.get_mode() {
            ImageMode::U8BIT => self.save_image_to_rgba_8bpp(output_file_name, image),
            ImageMode::U12BIT => todo!(),
            ImageMode::U16BIT => self.save_image_to_rgba_16bpp(output_file_name, image),
        }
    }

    fn save_image_mono(
        &self,
        output_file_name: &str,
        image: &Image,
        use_band: usize,
    ) -> Result<()> {
        match image.get_mode() {
            ImageMode::U8BIT => self.save_image_to_mono_8bpp(output_file_name, image, use_band),
            ImageMode::U12BIT => todo!(),
            ImageMode::U16BIT => self.save_image_to_mono_16bpp(output_file_name, image, use_band),
        }
    }

    fn save_image(&self, output_file_name: &str, image: &Image) -> Result<()> {
        if image.is_using_alpha() {
            self.save_image_rgba(output_file_name, image)
        } else if image.num_bands() == 1 {
            self.save_image_mono(output_file_name, image, 0)
        } else {
            self.save_image_rgb(output_file_name, image)
        }
    }
}
