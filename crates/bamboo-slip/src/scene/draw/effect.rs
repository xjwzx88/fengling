//! 画投影与内阴影：把节点的形状画进一张离屏图取 alpha，偏移、模糊、染色后合成。
//! 离屏图只取形状加模糊铺开的那一块，不是整张画布。形状怎么画由调用方给（节点自己的画面，或容器的子节点）。
//! 算好的遮罩交回调用方合成并缓存：动画帧里没动的节点直接贴缓存，不再重画形状、重做模糊。
//!
//! 对内部 alpha 均匀的纯色 / 不透明渐变 / 九宫格图片与 SVG 盒子，三遍盒式模糊在远离四边与圆角（及切边）的中间行列完全相同，
//! 缩成保留四边与圆角（各加三倍模糊半径）的小图模糊，合成时按九宫格把中间一行一列拉开，结果与整张模糊只在个别抗锯齿边缘像素上差几级，
//! 且跨帧共享在 [`ShadowCache`] 里，窗口宽高变化时不再重复模糊。

use std::sync::Arc;

use tiny_skia::Pixmap;

use super::shadow_cache::{ImageAlphaProps, ImageShadowKey, ShadowCache, ShadowKey};
use crate::canvas::Canvas;
use crate::error::RenderError;
use crate::scene::{BoxPaint, Effect, EffectKind, Fill, NineSlice, SliceRepeat, Visual};
use crate::shadow;

/// 在离屏图上画形状：盒子在 `rect`（离屏图坐标），按 `spread` 外扩（负数内缩）。
pub(in crate::scene) type DrawShape<'a> =
    dyn FnMut(&mut Canvas, (f32, f32, f32, f32), f32) -> Result<(), RenderError> + 'a;

/// 一个效果算好的遮罩：左上角在画布里的位置、紧凑遮罩宽高、九宫格拉伸参数与 alpha。
#[derive(Debug, Clone)]
pub(in crate::scene) struct EffectMask {
    pub(in crate::scene) left: i32,

    pub(in crate::scene) top: i32,

    /// 紧凑遮罩的宽（像素）。
    pub(in crate::scene) mask_width: u32,

    /// 紧凑遮罩的高（像素）。
    pub(in crate::scene) mask_height: u32,

    /// 水平拉伸的列下标与额外重复次数（0 表示不拉伸）。
    pub(in crate::scene) split_x: u32,

    pub(in crate::scene) repeat_x: u32,

    /// 竖直拉伸的行下标与额外重复次数（0 表示不拉伸）。
    pub(in crate::scene) split_y: u32,

    pub(in crate::scene) repeat_y: u32,

    pub(in crate::scene) alpha: Arc<Vec<u8>>,
}

/// 解析好的图片 / SVG 填充（供九宫格阴影缩减、不透明中心跳过与阴影缓存复用）。
struct ResolvedImage {
    pixmap: Arc<Pixmap>,

    slice: Option<NineSlice>,

    pixels_per_px: f32,
}

/// 算一个效果的遮罩；`rect` 是节点盒子（像素，画布坐标），`bounds` 是画布宽高。整块落在画布外时为 `None`。
pub(in crate::scene) fn effect_mask(
    bounds: (u32, u32),
    rect: (f32, f32, f32, f32),
    effect: &Effect,
    visual: &Visual,
    shape: &mut DrawShape,
    mut cache: Option<&mut ShadowCache>,
) -> Result<Option<EffectMask>, RenderError> {
    let (x, y, width, height) = rect;
    let pad = shadow::reach(effect.blur) + effect.spread.abs();
    let (sx, sy) = match effect.kind {
        EffectKind::DropShadow => (x + effect.x, y + effect.y),
        EffectKind::InnerShadow => (x, y),
    };
    // 离屏区域：形状（投影按偏移挪过）四周加模糊铺开的宽度，夹在画布里
    let left = ((sx - pad).floor() as i32).max(0);
    let top = ((sy - pad).floor() as i32).max(0);
    let right = ((sx + width + pad).ceil() as i32).min(bounds.0 as i32);
    let bottom = ((sy + height + pad).ceil() as i32).min(bounds.1 as i32);
    if right <= left || bottom <= top {
        return Ok(None);
    }
    let (full_w, full_h) = ((right - left) as usize, (bottom - top) as usize);
    let (ox, oy) = (left as f32, top as f32);

    let resolved_image = match visual {
        Visual::Box(paint) => resolve_fill_pixmap(paint),
        _ => None,
    };

    // 内部 alpha 均匀的盒子可以按整数像素缩去平坦中段，再按九宫格拉开，保持左右上下边缘的小数位置不变
    let slice = match visual {
        Visual::Box(paint) => slice_box(
            paint,
            resolved_image.as_ref(),
            rect,
            (ox, oy),
            (full_w, full_h),
            effect,
            cache.as_deref_mut(),
        ),
        _ => None,
    };
    let (split_x, repeat_x, split_y, repeat_y) = slice.unwrap_or((0, 0, 0, 0));
    let w = (full_w - repeat_x) as u32;
    let h = (full_h - repeat_y) as u32;
    let draw_w = width - repeat_x as f32;
    let draw_h = height - repeat_y as f32;
    let shifted = (x + effect.x - ox, y + effect.y - oy, draw_w, draw_h);

    let cache_key = match visual {
        Visual::Box(paint) => box_shadow_key(
            paint,
            resolved_image.as_ref(),
            effect,
            shifted,
            (x - ox, y - oy),
            (w, h),
        ),
        _ => None,
    };
    let guard_pixmap = resolved_image.as_ref().map(|img| &img.pixmap);
    if let (Some(key), Some(cache)) = (cache_key, cache.as_deref())
        && let Some(alpha) = cache.get(&key, guard_pixmap)
    {
        return Ok(Some(EffectMask {
            left,
            top,
            mask_width: w,
            mask_height: h,
            split_x: split_x as u32,
            repeat_x: repeat_x as u32,
            split_y: split_y as u32,
            repeat_y: repeat_y as u32,
            alpha,
        }));
    }

    let mask = match effect.kind {
        EffectKind::DropShadow => {
            let mut mask = alpha(shape, shifted, effect.spread, (w, h))?;
            shadow::blur(&mut mask, w as usize, h as usize, effect.blur);
            mask
        }
        EffectKind::InnerShadow => {
            let inside = alpha(shape, (x - ox, y - oy, draw_w, draw_h), 0.0, (w, h))?;
            // 形状外（按偏移挪过、按扩展缩过）为实，模糊后只留形状里的部分
            let mut mask = alpha(shape, shifted, -effect.spread, (w, h))?;
            for value in &mut mask {
                *value = 255 - *value;
            }
            shadow::blur(&mut mask, w as usize, h as usize, effect.blur);
            for (value, inside) in mask.iter_mut().zip(&inside) {
                *value = ((u32::from(*value) * u32::from(*inside) + 127) / 255) as u8;
            }
            mask
        }
    };
    let alpha = Arc::new(mask);
    if let (Some(key), Some(cache)) = (cache_key, cache) {
        cache.insert(key, Arc::clone(&alpha), guard_pixmap);
    }
    Ok(Some(EffectMask {
        left,
        top,
        mask_width: w,
        mask_height: h,
        split_x: split_x as u32,
        repeat_x: repeat_x as u32,
        split_y: split_y as u32,
        repeat_y: repeat_y as u32,
        alpha,
    }))
}

fn resolve_fill_pixmap(paint: &BoxPaint) -> Option<ResolvedImage> {
    match &paint.fill {
        Some(Fill::Image {
            pixmap,
            slice,
            pixels_per_px,
        }) => Some(ResolvedImage {
            pixmap: Arc::clone(pixmap),
            slice: *slice,
            pixels_per_px: *pixels_per_px,
        }),
        Some(Fill::Svg {
            image,
            slice: Some(slice),
            px_per_unit,
        }) => {
            let (svg_width, svg_height) = image.size();
            if svg_width <= 0.0 || svg_height <= 0.0 {
                return None;
            }
            let pixmap = image.raster(
                (svg_width * px_per_unit).round() as u32,
                (svg_height * px_per_unit).round() as u32,
            )?;
            let per_unit = pixmap.width() as f32 / svg_width;
            Some(ResolvedImage {
                pixmap,
                slice: Some(NineSlice {
                    edges: slice.edges.map(|edge| edge * per_unit),
                    ..*slice
                }),
                pixels_per_px: 1.0,
            })
        }
        _ => None,
    }
}

fn image_alpha_props(resolved: &ResolvedImage, cache: Option<&mut ShadowCache>) -> ImageAlphaProps {
    let slice_bits = resolved.slice.map(|s| s.edges.map(f32::to_bits));
    let compute = || inspect_image_alpha(&resolved.pixmap, resolved.slice);
    match cache {
        Some(cache) => cache.alpha_props(&resolved.pixmap, slice_bits, compute),
        None => compute(),
    }
}

fn inspect_image_alpha(pixmap: &Pixmap, slice: Option<NineSlice>) -> ImageAlphaProps {
    let w = pixmap.width() as usize;
    let h = pixmap.height() as usize;
    let pixels = pixmap.pixels();
    if w == 0 || h == 0 {
        return ImageAlphaProps {
            uniform_x: false,
            uniform_y: false,
            center_opaque: false,
            fully_opaque: false,
        };
    }
    let Some(slice) = slice else {
        let fully_opaque = pixels.iter().all(|p| p.alpha() == 255);
        return ImageAlphaProps {
            uniform_x: fully_opaque,
            uniform_y: fully_opaque,
            center_opaque: fully_opaque,
            fully_opaque,
        };
    };
    let [top, right, bottom, left] = slice.edges;
    let sx0 = (left.floor().max(0.0) as usize).min(w);
    let sx1 = ((w as f32 - right).ceil().max(0.0) as usize).min(w);
    let sy0 = (top.floor().max(0.0) as usize).min(h);
    let sy1 = ((h as f32 - bottom).ceil().max(0.0) as usize).min(h);

    let uniform_x = sx1 > sx0 + 1
        && (0..h).all(|y| {
            let row = &pixels[y * w..(y + 1) * w];
            let first = row[sx0].alpha();
            row[sx0 + 1..sx1].iter().all(|p| p.alpha() == first)
        });
    let uniform_y = sy1 > sy0 + 1
        && (0..w).all(|x| {
            let first = pixels[sy0 * w + x].alpha();
            (sy0 + 1..sy1).all(|y| pixels[y * w + x].alpha() == first)
        });
    let center_opaque = sx1 > sx0
        && sy1 > sy0
        && (sy0..sy1).all(|y| {
            pixels[y * w + sx0..y * w + sx1]
                .iter()
                .all(|p| p.alpha() == 255)
        });
    let fully_opaque = center_opaque && pixels.iter().all(|p| p.alpha() == 255);

    ImageAlphaProps {
        uniform_x,
        uniform_y,
        center_opaque,
        fully_opaque,
    }
}

fn box_shadow_key(
    paint: &BoxPaint,
    resolved_image: Option<&ResolvedImage>,
    effect: &Effect,
    shifted: (f32, f32, f32, f32),
    inside_origin: (f32, f32),
    mask_size: (u32, u32),
) -> Option<ShadowKey> {
    let (fill_alpha, image) = match &paint.fill {
        Some(Fill::Solid(color)) => (color.a, None),
        Some(Fill::Linear { stops, .. } | Fill::Radial { stops, .. })
            if !stops.is_empty() && stops.iter().all(|(color, _)| color.a == 255) =>
        {
            (255, None)
        }
        Some(Fill::Image { .. } | Fill::Svg { .. }) => {
            let resolved = resolved_image?;
            (
                255,
                Some(ImageShadowKey {
                    ptr: Arc::as_ptr(&resolved.pixmap) as usize,
                    size: (resolved.pixmap.width(), resolved.pixmap.height()),
                    slice: resolved.slice.map(|s| s.edges.map(f32::to_bits)),
                    repeat: resolved.slice.map_or(SliceRepeat::Stretch, |s| s.repeat),
                    pixels_per_px: resolved.pixels_per_px.to_bits(),
                }),
            )
        }
        _ => return None,
    };
    Some(ShadowKey {
        kind: effect.kind,
        blur: effect.blur.to_bits(),
        spread: effect.spread.to_bits(),
        radius: paint.radius.to_bits(),
        fill_alpha,
        border: paint
            .border
            .map(|(width, color)| (width.to_bits(), color.a)),
        image,
        shifted: [
            shifted.0.to_bits(),
            shifted.1.to_bits(),
            shifted.2.to_bits(),
            shifted.3.to_bits(),
        ],
        inside: (effect.kind == EffectKind::InnerShadow)
            .then(|| [inside_origin.0.to_bits(), inside_origin.1.to_bits()]),
        mask_size,
    })
}

/// 节点的填充在盒子内部是否完全不透明（alpha 恒为 255），返回严格位于四边与圆角以内的整数矩形
/// `(left, top, right, bottom)`；画完投影紧接着由 `draw_own` 盖成不透明，投影混合时可跳过这块。
pub(in crate::scene) fn opaque_interior(
    visual: &Visual,
    rect: (f32, f32, f32, f32),
    cache: Option<&mut ShadowCache>,
) -> Option<(i32, i32, i32, i32)> {
    let Visual::Box(paint) = visual else {
        return None;
    };
    let (x, y, width, height) = rect;
    let r = paint.radius.min(width / 2.0).min(height / 2.0).max(0.0);
    if is_opaque_fill(paint) {
        // 上下避开圆角高度，左右避开抗锯齿一像素：中间每一整行在左右直边之间都完全不透明
        let left = x.ceil() as i32 + 1;
        let right = (x + width).floor() as i32 - 1;
        let top = (y + r).ceil() as i32 + 1;
        let bottom = (y + height - r).floor() as i32 - 1;
        return (right > left && bottom > top).then_some((left, top, right, bottom));
    }
    let resolved = resolve_fill_pixmap(paint)?;
    let props = image_alpha_props(&resolved, cache);
    if props.fully_opaque {
        let left = x.ceil() as i32 + 1;
        let right = (x + width).floor() as i32 - 1;
        let top = (y + r).ceil() as i32 + 1;
        let bottom = (y + height - r).floor() as i32 - 1;
        return (right > left && bottom > top).then_some((left, top, right, bottom));
    }
    let slice = resolved.slice?;
    if !props.center_opaque {
        return None;
    }
    let per = resolved.pixels_per_px.max(f32::EPSILON);
    let [etop, eright, ebottom, eleft] = slice.edges;
    let shrink_x = ((eleft + eright) / per / width).max(1.0);
    let shrink_y = ((etop + ebottom) / per / height).max(1.0);
    let left = (x + (eleft / per / shrink_x).max(0.0)).ceil() as i32 + 1;
    let right = (x + width - (eright / per / shrink_x).max(0.0)).floor() as i32 - 1;
    let top = (y + (etop / per / shrink_y).max(r)).ceil() as i32 + 1;
    let bottom = (y + height - (ebottom / per / shrink_y).max(r)).floor() as i32 - 1;
    (right > left && bottom > top).then_some((left, top, right, bottom))
}

fn is_opaque_fill(paint: &BoxPaint) -> bool {
    match &paint.fill {
        Some(Fill::Solid(color)) => color.a == 255,
        Some(Fill::Linear { stops, .. } | Fill::Radial { stops, .. }) => {
            !stops.is_empty() && stops.iter().all(|(color, _)| color.a == 255)
        }
        _ => false,
    }
}

/// 盒子的 alpha 形状内部是否水平 / 竖直平移不变（纯色填充，或所有色标不透明的渐变）。
fn is_uniform_interior_alpha(paint: &BoxPaint) -> bool {
    match &paint.fill {
        Some(Fill::Solid(_)) => true,
        Some(Fill::Linear { stops, .. } | Fill::Radial { stops, .. }) => {
            !stops.is_empty() && stops.iter().all(|(color, _)| color.a == 255)
        }
        _ => false,
    }
}

/// 算九宫格缩减参数 `(split_x, repeat_x, split_y, repeat_y)`；缩不了时返回 `None`。
fn slice_box(
    paint: &BoxPaint,
    resolved_image: Option<&ResolvedImage>,
    rect: (f32, f32, f32, f32),
    origin: (f32, f32),
    full_size: (usize, usize),
    effect: &Effect,
    cache: Option<&mut ShadowCache>,
) -> Option<(usize, usize, usize, usize)> {
    let (x, y, width, height) = rect;
    let (ox, oy) = origin;
    let border_w = paint.border.map_or(0.0, |(w, _)| w);
    let (bx0, bx1, by0, by1, base_edge) = match effect.kind {
        EffectKind::DropShadow => {
            let r = if paint.radius > 0.0 {
                (paint.radius + effect.spread).max(0.0)
            } else {
                0.0
            };
            let edge = r.max(border_w).ceil() + 2.0;
            let lx = x + effect.x - ox - effect.spread;
            let ty = y + effect.y - oy - effect.spread;
            let bw = (width + effect.spread * 2.0).max(0.0);
            let bh = (height + effect.spread * 2.0).max(0.0);
            (lx, lx + bw, ty, ty + bh, edge)
        }
        EffectKind::InnerShadow => {
            let r = paint.radius.max(if paint.radius > 0.0 {
                (paint.radius - effect.spread).max(0.0)
            } else {
                0.0
            });
            let edge = r.max(border_w).ceil() + 2.0;
            let lx = (x - ox).max(x + effect.x - ox + effect.spread);
            let rx = (x - ox + width).min(x + effect.x - ox + width - effect.spread);
            let ty = (y - oy).max(y + effect.y - oy + effect.spread);
            let by = (y - oy + height).min(y + effect.y - oy + height - effect.spread);
            (lx, rx, ty, by, edge)
        }
    };

    let (allow_x, allow_y, edge_left, edge_right, edge_top, edge_bottom) =
        if is_uniform_interior_alpha(paint) {
            (true, true, base_edge, base_edge, base_edge, base_edge)
        } else {
            let resolved = resolved_image?;
            let props = image_alpha_props(resolved, cache);
            if props.fully_opaque {
                (true, true, base_edge, base_edge, base_edge, base_edge)
            } else {
                let slice = resolved.slice?;
                if slice.repeat != SliceRepeat::Stretch {
                    return None;
                }
                let per = resolved.pixels_per_px.max(f32::EPSILON);
                let [etop, eright, ebottom, eleft] = slice.edges;
                let bw = (bx1 - bx0).max(0.0);
                let bh = (by1 - by0).max(0.0);
                // 切边加起来超过盒子时四角会被压缩，缩减宽度会改变压缩比例，此时不缩减
                let shrink_x = (eleft + eright) / per > bw;
                let shrink_y = (etop + ebottom) / per > bh;
                (
                    props.uniform_x && !shrink_x,
                    props.uniform_y && !shrink_y,
                    base_edge.max((eleft / per).ceil() + 2.0),
                    base_edge.max((eright / per).ceil() + 2.0),
                    base_edge.max((etop / per).ceil() + 2.0),
                    base_edge.max((ebottom / per).ceil() + 2.0),
                )
            }
        };

    let blur_support = 3 * shadow::radius(effect.blur);
    let (split_x, repeat_x) = if allow_x {
        axis_slice(bx0, bx1, edge_left, edge_right, blur_support, full_size.0)
    } else {
        (0, 0)
    };
    let (split_y, repeat_y) = if allow_y {
        axis_slice(by0, by1, edge_top, edge_bottom, blur_support, full_size.1)
    } else {
        (0, 0)
    };
    (repeat_x > 0 || repeat_y > 0).then_some((split_x, repeat_x, split_y, repeat_y))
}

/// 单轴缩减：两端各保留边缘区加三遍模糊的影响半径，中间多余的平坦列合并成 1 列。
fn axis_slice(
    b0: f32,
    b1: f32,
    edge_start: f32,
    edge_end: f32,
    blur_support: usize,
    len: usize,
) -> (usize, usize) {
    if b0 + edge_start >= b1 - edge_end {
        return (0, 0);
    }
    let left_zone_end = ((b0 + edge_start).ceil() as isize).clamp(0, len as isize) as usize;
    let right_zone_start = ((b1 - edge_end).floor() as isize).clamp(0, len as isize) as usize;
    let left_keep = left_zone_end.saturating_add(blur_support);
    let right_start = right_zone_start.saturating_sub(blur_support);
    let right_keep = len.saturating_sub(right_start);
    if left_keep.saturating_add(right_keep).saturating_add(1) < len {
        let repeat = len - (left_keep + right_keep + 1);
        (left_keep, repeat)
    } else {
        (0, 0)
    }
}

/// 形状画进一张 `size` 大的离屏图，取 alpha。
fn alpha(
    shape: &mut DrawShape,
    rect: (f32, f32, f32, f32),
    spread: f32,
    size: (u32, u32),
) -> Result<Vec<u8>, RenderError> {
    let mut layer = Canvas::new(size.0, size.1)?;
    shape(&mut layer, rect, spread)?;
    Ok(layer
        .into_pixmap()
        .pixels()
        .iter()
        .map(|pixel| pixel.alpha())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;
    use crate::fonts::FontLibrary;
    use crate::scene::draw::draw_shape;
    use crate::text::TextPainter;

    fn nine_slice_panel(w: u32, h: u32, corner: u32) -> Arc<Pixmap> {
        let mut pix = Pixmap::new(w, h).unwrap();
        let opaque = tiny_skia::ColorU8::from_rgba(255, 255, 255, 255).premultiply();
        for y in 0..h {
            for x in 0..w {
                let in_corner = (x < corner && y < corner && x + y < corner)
                    || (x >= w - corner && y < corner && (w - 1 - x) + y < corner)
                    || (x < corner && y >= h - corner && x + (h - 1 - y) < corner)
                    || (x >= w - corner && y >= h - corner && (w - 1 - x) + (h - 1 - y) < corner);
                if !in_corner {
                    pix.pixels_mut()[(y * w + x) as usize] = opaque;
                }
            }
        }
        Arc::new(pix)
    }

    #[test]
    fn nine_slice_image_enables_shadow_slicing_opaque_interior_and_cache() {
        let Ok(library) = FontLibrary::system("zh-CN") else {
            return;
        };
        let mut text = TextPainter::new(library);
        let mut cache = ShadowCache::default();
        let pix = nine_slice_panel(80, 60, 10);
        let visual = Visual::Box(BoxPaint {
            fill: Some(Fill::Image {
                pixmap: Arc::clone(&pix),
                slice: Some(NineSlice {
                    edges: [12.0, 16.0, 12.0, 12.0],
                    repeat: SliceRepeat::Stretch,
                }),
                pixels_per_px: 1.0,
            }),
            border: None,
            radius: 0.0,
        });
        let effect = Effect {
            kind: EffectKind::DropShadow,
            x: 0.0,
            y: 4.0,
            blur: 8.0,
            spread: 0.0,
            color: Color::rgba(0, 0, 0, 96),
        };
        assert!(opaque_interior(&visual, (20.0, 20.0, 400.0, 200.0), Some(&mut cache)).is_some());

        let shape_calls = std::cell::Cell::new(0usize);
        let mut draw = |layer: &mut Canvas, r, spread| {
            shape_calls.set(shape_calls.get() + 1);
            draw_shape(layer, &mut text, &visual, r, spread);
            Ok(())
        };
        let m1 = effect_mask(
            (600, 300),
            (20.0, 20.0, 400.0, 200.0),
            &effect,
            &visual,
            &mut draw,
            Some(&mut cache),
        )
        .unwrap()
        .unwrap();
        assert!(m1.repeat_x > 0 && m1.repeat_y > 0);
        assert_eq!(shape_calls.get(), 1);

        // 窗口变宽后应直接命中九宫格阴影缓存，不再重画形状与模糊
        let m2 = effect_mask(
            (800, 300),
            (20.0, 20.0, 520.0, 200.0),
            &effect,
            &visual,
            &mut draw,
            Some(&mut cache),
        )
        .unwrap()
        .unwrap();
        assert!(m2.repeat_x > m1.repeat_x);
        assert_eq!(shape_calls.get(), 1);
        assert!(Arc::ptr_eq(&m1.alpha, &m2.alpha));
    }
}
