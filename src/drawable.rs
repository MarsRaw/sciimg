use crate::{max, min, prelude::*};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Channels {
    Mono,
    RGB,
}

#[derive(Debug, Clone)]
pub struct Color {
    pub channels: Channels,
    pub values: Vec<f64>,
}

impl Default for Color {
    fn default() -> Self {
        Color {
            channels: Channels::Mono,
            values: vec![0.0],
        }
    }
}

impl Color {
    pub fn new_rgb(r: f64, g: f64, b: f64) -> Color {
        Color {
            channels: Channels::RGB,
            values: vec![r, g, b],
        }
    }
    pub fn new_mono(v: f64) -> Color {
        Color {
            channels: Channels::Mono,
            values: vec![v],
        }
    }
    pub fn get_channel_value(&self, c: usize) -> f64 {
        if c >= self.values.len() {
            panic!("Invalid color channel index: {}", c);
        } else {
            self.values[c]
        }
    }

    pub fn is_nonzero(&self) -> bool {
        match self.channels {
            Channels::Mono => self.get_channel_value(0) > 0.0,
            Channels::RGB => {
                self.get_channel_value(0) > 0.0
                    || self.get_channel_value(1) > 0.0
                    || self.get_channel_value(2) > 0.0
            }
        }
    }
}

/// A single two-dimensional point on a raster. Contains the x/y coordinate and the RGB values to be placed
/// into the buffer.
#[derive(Debug, Clone)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    pub color: Color,
}

impl Default for Point {
    fn default() -> Self {
        Point {
            x: 0.0,
            y: 0.0,
            color: Color::default(),
        }
    }
}

impl Point {
    pub fn default_rgb() -> Self {
        Point {
            x: 0.0,
            y: 0.0,
            color: Color::new_rgb(0.0, 0.0, 0.0),
        }
    }

    pub fn reuse_rgb(&mut self, x: f64, y: f64, r: f64, g: f64, b: f64) -> &Self {
        self.x = x;
        self.y = y;
        self.color.values[0] = r;
        self.color.values[1] = g;
        self.color.values[2] = b;
        self
    }

    /// Simple creation for a Point.
    pub fn create_rgb(x: f64, y: f64, r: f64, g: f64, b: f64) -> Self {
        Point {
            x,
            y,
            color: Color::new_rgb(r, g, b),
        }
    }

    pub fn reuse_mono(&mut self, x: f64, y: f64, v: f64) -> &Self {
        self.x = x;
        self.y = y;
        self.color.values[0] = v;
        self
    }

    pub fn create_mono(x: f64, y: f64, v: f64) -> Self {
        Point {
            x,
            y,
            color: Color::new_mono(v),
        }
    }

    pub fn create(x: f64, y: f64) -> Self {
        Point {
            x,
            y,
            color: Color::default(),
        }
    }
}

#[inline]
pub fn tri_sign2(p0_x: f64, p0_y: f64, p1: &Point, p2: &Point) -> f64 {
    (p0_x - p2.x) * (p1.y - p2.y) - (p1.x - p2.x) * (p0_y - p2.y)
}

#[inline]
pub fn tri_sign(p0: &Point, p1: &Point, p2: &Point) -> f64 {
    (p0.x - p2.x) * (p1.y - p2.y) - (p1.x - p2.x) * (p0.y - p2.y)
}

#[inline]
pub fn tri_contains(p0: &Point, p1: &Point, p2: &Point, x: f64, y: f64) -> bool {
    let b0 = tri_sign2(x, y, p0, p1) <= 0.0;
    let b1 = tri_sign2(x, y, p1, p2) <= 0.0;
    let b2 = tri_sign2(x, y, p2, p0) <= 0.0;

    (b0 == b1) && (b1 == b2)
}

#[inline]
#[allow(clippy::too_many_arguments)]
pub fn tri_interpolate_color_channel(
    p0: &Point,
    p1: &Point,
    p2: &Point,
    x: f64,
    y: f64,
    c0: f64,
    c1: f64,
    c2: f64,
) -> f64 {
    let det = p0.x * p1.y - p1.x * p0.y + p1.x * p2.y - p2.x * p1.y + p2.x * p0.y - p0.x * p2.y;
    let a = ((p1.y - p2.y) * c0 + (p2.y - p0.y) * c1 + (p0.y - p1.y) * c2) / det;
    let b = ((p2.x - p1.x) * c0 + (p0.x - p2.x) * c1 + (p1.x - p0.x) * c2) / det;
    let c = ((p1.x * p2.y - p2.x * p1.y) * c0
        + (p2.x * p0.y - p0.x * p2.y) * c1
        + (p0.x * p1.y - p1.x * p0.y) * c2)
        / det;

    a * x + b * y + c
}

#[inline]
pub fn tri_interpolate_color_rgb(
    p0: &Point,
    p1: &Point,
    p2: &Point,
    x: f64,
    y: f64,
) -> (f64, f64, f64) {
    (
        tri_interpolate_color_channel(
            p0,
            p1,
            p2,
            x,
            y,
            p0.color.get_channel_value(0),
            p1.color.get_channel_value(0),
            p2.color.get_channel_value(0),
        ),
        tri_interpolate_color_channel(
            p0,
            p1,
            p2,
            x,
            y,
            p0.color.get_channel_value(1),
            p1.color.get_channel_value(1),
            p2.color.get_channel_value(1),
        ),
        tri_interpolate_color_channel(
            p0,
            p1,
            p2,
            x,
            y,
            p0.color.get_channel_value(2),
            p1.color.get_channel_value(2),
            p2.color.get_channel_value(2),
        ),
    )
}

#[inline]
pub fn tri_interpolate_color_for_channel(
    p0: &Point,
    p1: &Point,
    p2: &Point,
    x: f64,
    y: f64,
    channel: usize,
) -> f64 {
    let v0 = p0.color.get_channel_value(channel);
    let v1 = p1.color.get_channel_value(channel);
    let v2 = p2.color.get_channel_value(channel);
    tri_interpolate_color_channel(p0, p1, p2, x, y, v0, v1, v2)
}

#[inline]
pub fn tri_interpolate_color_mono(p0: &Point, p1: &Point, p2: &Point, x: f64, y: f64) -> f64 {
    let v0 = p0.color.get_channel_value(0);
    let v1 = p1.color.get_channel_value(0);
    let v2 = p2.color.get_channel_value(0);
    tri_interpolate_color_channel(p0, p1, p2, x, y, v0, v1, v2)
}

/// Defines a buffer that can be drawn on using triangle or square polygons.
pub trait Drawable {
    /// Create a simple three-channel image buffer
    fn create(width: usize, height: usize) -> Self;

    /// Create a simple three-channel image buffer
    fn create_masked(width: usize, height: usize, mask_value: bool) -> Self;

    /// Create a simple three-channel image buffer
    fn create_mono(width: usize, height: usize) -> Self;

    /// Create a simple three-channel image buffer
    fn create_mono_masked(width: usize, height: usize, mask_value: bool) -> Self;

    /// Paint a triangle on the buffer.
    fn paint_tri(&mut self, p0: &Point, p1: &Point, p2: &Point, avg_pixels: bool);

    /// Paint a triangle on the buffer.
    fn paint_tri_with_channel_rule<F: Fn(usize) -> bool>(
        &mut self,
        p0: &Point,
        p1: &Point,
        p2: &Point,
        avg_pixels: bool,
        channel_rule: F,
    );

    /// Paint a square on the buffer using four points
    fn paint_square(&mut self, tl: &Point, bl: &Point, br: &Point, tr: &Point, avg_pixels: bool);

    /// Paint a square on the buffer using four points
    fn paint_square_with_channel_rule<F: Fn(usize) -> bool>(
        &mut self,
        tl: &Point,
        bl: &Point,
        br: &Point,
        tr: &Point,
        avg_pixels: bool,
        channel_rule: F,
    );

    /// Width of the buffer
    fn get_width(&self) -> usize;

    /// Height of the buffer
    fn get_height(&self) -> usize;

    /// Converts color to mono
    fn to_mono(&mut self);
}

/// Implements the Drawable trait for the RgbImage class. This is probably later be merged fully into RgbImage
/// in the sciimg crate.
impl Drawable for Image {
    fn create(width: usize, height: usize) -> Self {
        Image::new_with_bands_masked(width, height, 3, ImageMode::U16BIT, true).unwrap()
    }

    fn create_masked(width: usize, height: usize, mask_value: bool) -> Self {
        Image::new_with_bands_masked(width, height, 3, ImageMode::U16BIT, mask_value).unwrap()
    }

    fn create_mono(width: usize, height: usize) -> Self {
        Image::new_with_bands_masked(width, height, 1, ImageMode::U16BIT, true).unwrap()
    }

    fn create_mono_masked(width: usize, height: usize, mask_value: bool) -> Self {
        Image::new_with_bands_masked(width, height, 1, ImageMode::U16BIT, mask_value).unwrap()
    }

    fn get_width(&self) -> usize {
        self.width
    }

    fn get_height(&self) -> usize {
        self.height
    }

    fn paint_tri(&mut self, p0: &Point, p1: &Point, p2: &Point, avg_pixels: bool) {
        self.paint_tri_with_channel_rule(p0, p1, p2, avg_pixels, |_| true);
    }

    //pub fn unwrap_or_else<F: FnOnce(E) -> T>(self, op: F) -> T {
    fn paint_tri_with_channel_rule<F: Fn(usize) -> bool>(
        &mut self,
        p0: &Point,
        p1: &Point,
        p2: &Point,
        avg_pixels: bool,
        channel_rule: F,
    ) {
        let min_x = min!(p0.x, p1.x, p2.x).floor() as usize;
        let max_x = max!(p0.x, p1.x, p2.x).ceil() as usize;

        let min_y = min!(p0.y, p1.y, p2.y).floor() as usize;
        let max_y = max!(p0.y, p1.y, p2.y).ceil() as usize;

        let num_channels = match p0.color.channels {
            Channels::Mono => 1,
            Channels::RGB => 3,
        };

        // Gonna limit the max dimension of a poly to just 100x100
        // to prevent those that wrap the entire image.
        // Until I plan out a better control to handle polygons that
        // wrap the cut-off azimuth
        if max_x - min_x < 100 && max_y - min_y < 100 {
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    if x < self.width
                        && y < self.height
                        && tri_contains(p0, p1, p2, x as f64, y as f64)
                    {
                        let point_mask = self.get_band(0).get_mask_at_point(x, y);
                        self.put_alpha(x, y, true);

                        for channel in 0..num_channels {
                            let mut value = tri_interpolate_color_for_channel(
                                p0, p1, p2, x as f64, y as f64, channel,
                            );

                            if point_mask
                                && avg_pixels
                                && let v0 = self.get_band(channel).get(x, y) as f64
                                && v0 > 0.0
                            {
                                value = (value + v0) / 2.0;
                            }

                            if channel_rule(channel) {
                                self.put(x, y, value as f32, channel);
                            }
                        }

                        // let interp_color = match p0.color.channels {
                        //     Channels::RGB => {
                        //         tri_interpolate_color_rgb(p0, p1, p2, x as f64, y as f64)
                        //     }
                        //     Channels::Mono => {
                        //         tri_interpolate_color_mono(p0, p1, p2, x as f64, y as f64)
                        //     }
                        // };

                        // for channel in 0..num_channels {
                        //     let mut v = match channel {
                        //         0 => interp_color.0,
                        //         1 => interp_color.1,
                        //         2 => interp_color.2,
                        //         _ => panic!("Too many channels!"),
                        //     };
                        // }
                    }
                }
            }
        }
    }

    /// Paints a square on the image by breaking it into two triangles.
    fn paint_square(&mut self, tl: &Point, bl: &Point, br: &Point, tr: &Point, avg_pixels: bool) {
        self.paint_square_with_channel_rule(tl, bl, br, tr, avg_pixels, |_| true)
    }

    /// Paints a square on the image by breaking it into two triangles.
    #[allow(clippy::redundant_closure)]
    fn paint_square_with_channel_rule<F: Fn(usize) -> bool>(
        &mut self,
        tl: &Point,
        bl: &Point,
        br: &Point,
        tr: &Point,
        avg_pixels: bool,
        channel_rule: F,
    ) {
        self.paint_tri_with_channel_rule(tl, bl, tr, avg_pixels, |c| channel_rule(c));
        self.paint_tri_with_channel_rule(tr, bl, br, avg_pixels, |c| channel_rule(c));
    }

    fn to_mono(&mut self) {
        if self.num_bands() != 3 {
            panic!("Cannot convert to mono: Already mono or unsupported number of bands");
        }

        let r = self.get_band(0).scale(0.2125).unwrap();
        let g = self.get_band(1).scale(0.7154).unwrap();
        let b = self.get_band(2).scale(0.0721).unwrap();

        let m = r.add(&g).unwrap().add(&b).unwrap();

        self.set_band(&m, 0);
        self.set_band(&m, 1);
        self.set_band(&m, 2);
    }
}
