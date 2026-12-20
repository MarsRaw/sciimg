use crate::{Mask, MaskVec};
use crate::{enums::ImageMode, imagebuffer};
use anyhow::Result;
use image::imageops::FilterType;
use image::imageops::resize;
use image::{DynamicImage, Rgb};
use itertools::iproduct;

/// These directly translate to the image crates FilterType enum
#[derive(Debug, Copy, Clone)]
pub enum ResizeFilter {
    Nearest,
    Triangle,
    CatmullRom,
    Gaussian,
    Lanczos3,
}

impl ResizeFilter {
    pub fn to_filter_type(&self) -> FilterType {
        match self {
            Self::Nearest => FilterType::Nearest,
            Self::Triangle => FilterType::Triangle,
            Self::CatmullRom => FilterType::CatmullRom,
            Self::Gaussian => FilterType::Gaussian,
            Self::Lanczos3 => FilterType::Lanczos3,
        }
    }
}

pub fn resize_to_8(
    buffer: &imagebuffer::ImageBuffer,
    to_width: usize,
    to_height: usize,
    filter: ResizeFilter,
) -> Result<imagebuffer::ImageBuffer> {
    let image = buffer.buffer_to_image_8bit();
    let result = resize(
        &image,
        to_width as u32,
        to_height as u32,
        filter.to_filter_type(),
    );
    imagebuffer::ImageBuffer::from_image_u8(&result)
}

pub fn resize_to_16(
    buffer: &imagebuffer::ImageBuffer,
    to_width: usize,
    to_height: usize,
    filter: ResizeFilter,
) -> Result<imagebuffer::ImageBuffer> {
    let image = buffer.buffer_to_image_16bit();
    let result = resize(
        &image,
        to_width as u32,
        to_height as u32,
        filter.to_filter_type(),
    );
    imagebuffer::ImageBuffer::from_image_u16(&result)
}

pub fn resize_to(
    buffer: &imagebuffer::ImageBuffer,
    to_width: usize,
    to_height: usize,
    filter: ResizeFilter,
) -> Result<imagebuffer::ImageBuffer> {
    match buffer.mode {
        ImageMode::U8BIT => resize_to_8(buffer, to_width, to_height, filter),
        ImageMode::U12BIT => resize_to_16(buffer, to_width, to_height, filter),
        ImageMode::U16BIT => resize_to_16(buffer, to_width, to_height, filter),
    }
}

pub fn resize_mask(
    mask: &MaskVec,
    from_width: usize,
    from_height: usize,
    to_width: usize,
    to_height: usize,
    filter: ResizeFilter,
) -> Result<MaskVec> {
    let mask_as_image = mask_to_image_16bit(mask, from_width, from_height);
    let result = resize(
        &mask_as_image,
        to_width as u32,
        to_height as u32,
        filter.to_filter_type(),
    );
    Ok(image_to_mask(&result, to_width, to_height))
}

pub fn mask_to_image_16bit(
    mask: &MaskVec,
    from_width: usize,
    from_height: usize,
) -> image::ImageBuffer<image::Rgb<u16>, std::vec::Vec<u16>> {
    let mut out_img = DynamicImage::new_rgb16(from_width as u32, from_height as u32).into_rgb16();

    iproduct!(0..from_height, 0..from_width).for_each(|(y, x)| {
        let val = match mask.get_2d(from_width, from_height, x, y) {
            true => u16::MAX,
            false => u16::MIN,
        };
        out_img.put_pixel(x as u32, y as u32, Rgb([val, val, val]));
    });

    out_img
}

pub fn image_to_mask(
    image: &image::ImageBuffer<image::Rgb<u16>, std::vec::Vec<u16>>,
    to_width: usize,
    to_height: usize,
) -> MaskVec {
    let mut mask = MaskVec::new_mask(to_width * to_height);
    iproduct!(0..to_height, 0..to_width).for_each(|(y, x)| {
        let pixel_value = image.get_pixel(x as u32, y as u32)[0];
        let mask_val = pixel_value > u16::MAX / 2;
        mask.put_2d(to_width, to_height, x, y, mask_val);
    });

    mask
}
