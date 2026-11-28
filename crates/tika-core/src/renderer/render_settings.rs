// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.renderer.RenderSettings`, `ImageType` and
//! `ImageFormat`.

/// `ImageType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImageType {
    Rgb,
    Gray,
}

/// `ImageFormat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImageFormat {
    Png,
    Tiff,
    Jpeg,
}

impl ImageFormat {
    /// `getFormatName()`: the lower-cased constant name.
    pub fn get_format_name(self) -> &'static str {
        match self {
            ImageFormat::Png => "png",
            ImageFormat::Tiff => "tiff",
            ImageFormat::Jpeg => "jpeg",
        }
    }
}

/// `RenderSettings`: how a document is rendered to pixels (the `"render"`
/// block of `"pages"`). `dpi` is the target; `max_width`/`max_height` a
/// ceiling (scale down to fit, aspect kept, never enlarge);
/// `max_image_pixels` skips a page still larger than that; `min_width`/
/// `min_height` skip one smaller at the target dpi.
///
/// Every field is optional so an instance can be an overlay: [`over`]
/// applies the set fields of one to another, and [`defaults`] sets them
/// all. The methods that compute (`effective_dpi`, ...) need every field
/// set and panic otherwise (Java: `NullPointerException`). The setters
/// panic on an invalid value (Java: `IllegalArgumentException`).
///
/// [`over`]: Self::over
/// [`defaults`]: Self::defaults
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RenderSettings {
    dpi: Option<i32>,
    image_type: Option<ImageType>,
    image_format: Option<ImageFormat>,
    image_quality: Option<f32>,
    max_image_pixels: Option<i64>,
    max_width: Option<i32>,
    max_height: Option<i32>,
    min_width: Option<i32>,
    min_height: Option<i32>,
}

/// The tighter of two limits where [`RenderSettings::NO_LIMIT`] is
/// unlimited.
fn tighter(requested: Option<i64>, ceiling: Option<i64>) -> Option<i64> {
    match (requested, ceiling) {
        (None, _) | (_, None) => requested,
        (_, Some(c)) if c == RenderSettings::NO_LIMIT as i64 => requested,
        (Some(r), Some(c)) if r == RenderSettings::NO_LIMIT as i64 => Some(c),
        (Some(r), Some(c)) => Some(r.min(c)),
    }
}

fn set<T: Copy>(field: Option<T>) -> T {
    field.expect("every RenderSettings field must be set")
}

impl RenderSettings {
    /// `NO_LIMIT`.
    pub const NO_LIMIT: i32 = -1;

    /// `new RenderSettings()`: no field set.
    pub fn new() -> Self {
        Self::default()
    }

    /// `defaults()`: 300 dpi gray PNG at quality 0.5, at most 100
    /// megapixels, no box, at least 2 x 2.
    pub fn defaults() -> Self {
        RenderSettings {
            dpi: Some(300),
            image_type: Some(ImageType::Gray),
            image_format: Some(ImageFormat::Png),
            image_quality: Some(0.5),
            max_image_pixels: Some(100_000_000),
            max_width: Some(Self::NO_LIMIT),
            max_height: Some(Self::NO_LIMIT),
            min_width: Some(2),
            min_height: Some(2),
        }
    }

    /// `over(overlay)`: a copy with every set field of `overlay` applied.
    pub fn over(&self, overlay: Option<&RenderSettings>) -> RenderSettings {
        let mut result = self.clone();
        let Some(o) = overlay else {
            return result;
        };
        result.dpi = o.dpi.or(result.dpi);
        result.image_type = o.image_type.or(result.image_type);
        result.image_format = o.image_format.or(result.image_format);
        result.image_quality = o.image_quality.or(result.image_quality);
        result.max_image_pixels = o.max_image_pixels.or(result.max_image_pixels);
        result.max_width = o.max_width.or(result.max_width);
        result.max_height = o.max_height.or(result.max_height);
        result.min_width = o.min_width.or(result.min_width);
        result.min_height = o.min_height.or(result.min_height);
        result
    }

    /// `tightenedTo(ceiling)`: `dpi`, `max_image_pixels`, `max_width` and
    /// `max_height` reduced to `ceiling`'s where looser (an unset field on
    /// either side is left alone); an equal copy when none is (Java returns
    /// this instance).
    pub fn tightened_to(&self, ceiling: &RenderSettings) -> RenderSettings {
        let mut result = self.clone();
        result.dpi = match (self.dpi, ceiling.dpi) {
            (Some(d), Some(c)) => Some(d.min(c)),
            _ => self.dpi,
        };
        result.max_image_pixels = tighter(self.max_image_pixels, ceiling.max_image_pixels);
        // the box fits in an int on both sides, so the narrowing is exact
        result.max_width = tighter(
            self.max_width.map(i64::from),
            ceiling.max_width.map(i64::from),
        )
        .map(|w| w as i32);
        result.max_height = tighter(
            self.max_height.map(i64::from),
            ceiling.max_height.map(i64::from),
        )
        .map(|h| h as i32);
        result
    }

    /// `copy()`.
    pub fn copy(&self) -> RenderSettings {
        self.clone()
    }

    /// `effectiveDpi(widthPoints, heightPoints)`: the target, reduced so the
    /// page fits the box, never raised (fractional, so the box is met
    /// exactly).
    pub fn effective_dpi(&self, width_points: f64, height_points: f64) -> f32 {
        let dpi = f64::from(set(self.dpi));
        let (max_width, max_height) = (set(self.max_width), set(self.max_height));
        let mut scale: f64 = 1.0;
        if max_width > 0 && width_points > 0.0 {
            scale = scale.min(f64::from(max_width) / (width_points / 72.0 * dpi));
        }
        if max_height > 0 && height_points > 0.0 {
            scale = scale.min(f64::from(max_height) / (height_points / 72.0 * dpi));
        }
        0.01f64.max(dpi * scale) as f32
    }

    /// `belowMinimum(widthPoints, heightPoints)`: smaller than the minimum
    /// at the target dpi.
    pub fn below_minimum(&self, width_points: f64, height_points: f64) -> bool {
        let dpi = f64::from(set(self.dpi));
        (width_points / 72.0 * dpi).ceil() < f64::from(set(self.min_width))
            || (height_points / 72.0 * dpi).ceil() < f64::from(set(self.min_height))
    }

    /// `estimatedPixels(widthPoints, heightPoints)`: at the effective dpi.
    pub fn estimated_pixels(&self, width_points: f64, height_points: f64) -> i64 {
        let dpi = self.effective_dpi(width_points, height_points);
        Self::estimated_pixels_at(width_points, height_points, f64::from(dpi))
    }

    /// The static `estimatedPixels(widthPoints, heightPoints, dpi)`:
    /// saturates rather than overflowing.
    pub fn estimated_pixels_at(width_points: f64, height_points: f64, dpi: f64) -> i64 {
        let pixels = (width_points / 72.0 * dpi).ceil() * (height_points / 72.0 * dpi).ceil();
        if pixels >= i64::MAX as f64 {
            i64::MAX
        } else {
            pixels as i64
        }
    }

    /// `exceedsMaxPixels(pixels)`.
    pub fn exceeds_max_pixels(&self, pixels: i64) -> bool {
        let max = set(self.max_image_pixels);
        max > 0 && pixels > max
    }

    /// `fit(width, height)`: a pixel size scaled down to fit the box,
    /// aspect kept, never enlarged.
    pub fn fit(&self, width: i64, height: i64) -> [i64; 2] {
        let (max_width, max_height) = (set(self.max_width), set(self.max_height));
        let mut scale: f64 = 1.0;
        if max_width > 0 && width > i64::from(max_width) {
            scale = scale.min(f64::from(max_width) / width as f64);
        }
        if max_height > 0 && height > i64::from(max_height) {
            scale = scale.min(f64::from(max_height) / height as f64);
        }
        // Java Math.round: floor(x + 0.5)
        let round = |x: f64| (x + 0.5).floor() as i64;
        [
            1.max(round(width as f64 * scale)),
            1.max(round(height as f64 * scale)),
        ]
    }

    pub fn get_dpi(&self) -> Option<i32> {
        self.dpi
    }

    pub fn set_dpi(&mut self, dpi: Option<i32>) {
        if let Some(d) = dpi {
            assert!(d >= 1, "dpi must be at least 1, got: {d}");
        }
        self.dpi = dpi;
    }

    pub fn get_image_type(&self) -> Option<ImageType> {
        self.image_type
    }

    pub fn set_image_type(&mut self, image_type: Option<ImageType>) {
        self.image_type = image_type;
    }

    pub fn get_image_format(&self) -> Option<ImageFormat> {
        self.image_format
    }

    pub fn set_image_format(&mut self, image_format: Option<ImageFormat>) {
        self.image_format = image_format;
    }

    /// ImageIO's compression quality (for PNG an inverted effort knob).
    pub fn get_image_quality(&self) -> Option<f32> {
        self.image_quality
    }

    pub fn set_image_quality(&mut self, image_quality: Option<f32>) {
        if let Some(q) = image_quality {
            // as Java, NaN passes
            assert!(
                !(q < 0.0 || q > 1.0),
                "imageQuality must be between 0.0 and 1.0, got: {q}"
            );
        }
        self.image_quality = image_quality;
    }

    pub fn get_max_image_pixels(&self) -> Option<i64> {
        self.max_image_pixels
    }

    /// `-1` for no limit.
    pub fn set_max_image_pixels(&mut self, max_image_pixels: Option<i64>) {
        if let Some(m) = max_image_pixels {
            assert!(
                m >= 1 || m == Self::NO_LIMIT as i64,
                "maxImagePixels must be -1 (no limit) or at least 1, got: {m}"
            );
        }
        self.max_image_pixels = max_image_pixels;
    }

    pub fn get_max_width(&self) -> Option<i32> {
        self.max_width
    }

    /// Widest the image may be, in pixels; `-1` for no bound.
    pub fn set_max_width(&mut self, max_width: Option<i32>) {
        self.max_width = bound("maxWidth", max_width);
    }

    pub fn get_max_height(&self) -> Option<i32> {
        self.max_height
    }

    pub fn set_max_height(&mut self, max_height: Option<i32>) {
        self.max_height = bound("maxHeight", max_height);
    }

    pub fn get_min_width(&self) -> Option<i32> {
        self.min_width
    }

    /// Narrower than this at the target dpi and the page is not rendered;
    /// `0` for none.
    pub fn set_min_width(&mut self, min_width: Option<i32>) {
        self.min_width = minimum("minWidth", min_width);
    }

    pub fn get_min_height(&self) -> Option<i32> {
        self.min_height
    }

    pub fn set_min_height(&mut self, min_height: Option<i32>) {
        self.min_height = minimum("minHeight", min_height);
    }
}

fn bound(name: &str, value: Option<i32>) -> Option<i32> {
    if let Some(v) = value {
        assert!(
            v >= 1 || v == RenderSettings::NO_LIMIT,
            "{name} must be -1 (no bound) or at least 1, got: {v}"
        );
    }
    value
}

fn minimum(name: &str, value: Option<i32>) -> Option<i32> {
    if let Some(v) = value {
        assert!(v >= 0, "{name} must be at least 0, got: {v}");
    }
    value
}
