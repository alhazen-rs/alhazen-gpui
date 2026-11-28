//! A one-pixel frame around each video image, against GPUI's sprite atlas bleeding.
//!
//! GPUI packs images into a shared atlas texture with no gap between them and samples it with
//! linear filtering. Scaled up (a 240p frame filling a window), the outermost row and column
//! blend with whatever image sits next to them in the atlas, often a retired frame, which shows
//! as a stray line along the picture's edge. Each frame is uploaded with a border repeating its
//! own edge pixels and painted clipped to the picture, so that blend only ever reaches itself.

use gpui::{Bounds, ContentMask, Corners, DevicePixels, ObjectFit, Pixels, RenderImage, Size, Window, point, size};

/// `width`×`height` BGRA pixels with their edge pixels repeated once on every side.
pub(crate) fn bordered(width: u32, height: u32, bgra: &[u8]) -> Option<image::RgbaImage> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || bgra.len() != w * h * 4 {
        return None;
    }
    let row = w * 4;
    let mut out = Vec::with_capacity((w + 2) * (h + 2) * 4);
    for y in 0..h + 2 {
        let src = &bgra[y.saturating_sub(1).min(h - 1) * row..][..row];
        out.extend_from_slice(&src[..4]);
        out.extend_from_slice(src);
        out.extend_from_slice(&src[row - 4..]);
    }
    image::RgbaImage::from_raw(width + 2, height + 2, out)
}

/// The picture's size inside a [`bordered`] image.
pub(crate) fn inner_size(image: &RenderImage) -> Size<DevicePixels> {
    let s = image.size(0);
    size(DevicePixels(s.width.0 - 2), DevicePixels(s.height.0 - 2))
}

/// Paints a [`bordered`] image fitted into `bounds`, its border hidden.
pub(crate) fn paint(window: &mut Window, bounds: Bounds<Pixels>, fit: &ObjectFit, image: std::sync::Arc<RenderImage>) {
    let inner = inner_size(&image);
    let picture = fit.get_bounds(bounds, inner);
    // One source pixel, in window units, on each axis.
    let dx = picture.size.width / inner.width.0.max(1) as f32;
    let dy = picture.size.height / inner.height.0.max(1) as f32;
    let whole = Bounds {
        origin: point(picture.origin.x - dx, picture.origin.y - dy),
        size: size(picture.size.width + dx * 2., picture.size.height + dy * 2.),
    };
    window.with_content_mask(Some(ContentMask { bounds: picture }), |window| {
        let _ = window.paint_image(whole, Corners::default(), image, 0, false);
    });
}

#[cfg(test)]
mod tests {
    use super::bordered;

    #[test]
    fn the_border_repeats_the_edge_pixels() {
        // 2×2: a b / c d, one byte per channel all equal to the letter.
        let px = |v: u8| [v; 4];
        let src: Vec<u8> = [px(1), px(2), px(3), px(4)].concat();
        let out = bordered(2, 2, &src).unwrap();
        assert_eq!(out.dimensions(), (4, 4));
        let rows: Vec<Vec<u8>> = out.rows().map(|r| r.map(|p| p.0[0]).collect()).collect();
        assert_eq!(rows, vec![vec![1, 1, 2, 2], vec![1, 1, 2, 2], vec![3, 3, 4, 4], vec![3, 3, 4, 4]]);
    }

    #[test]
    fn rejects_data_of_the_wrong_size() {
        assert!(bordered(2, 2, &[0; 15]).is_none());
        assert!(bordered(0, 2, &[]).is_none());
    }
}
