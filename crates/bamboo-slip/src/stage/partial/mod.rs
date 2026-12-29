//! 循环动画的局部重画：不动的内容按画序切成几段各缓存一张图层，每帧只在动的节点上一帧与这一帧占的区域里
//! 按原来的先后把「段 0、动的节点 1、段 1、……」叠一遍，写回上一帧的整张位图。开销只跟动的那几块有多大有关。
//!
//! 「动的节点」是循环动画节点，以及切段时正在过渡的节点（高亮在候选间滑动）：循环动画在播时高亮换位也不用整张重画。
//! 段只留它画到的那块（空段不留），相互重叠的变化区先合并再画，全透明的动画层（只在另一种外观下才有画面的装饰）不算变化。
//!
//! 只在有循环动画、所有动画节点都「独立」（见 `Scene::isolated`）、所有过渡节点的上级都独立且子树里没有循环动画时
//! 走这条路，否则整张重画。

use std::time::{Duration, Instant};

use taffy::NodeId;
use tiny_skia::{IntRect, Pixmap};

use super::retained::Retained;
use super::{FrameMeta, Stage};
use crate::animation::{FRAME_INTERVAL, LOOP_INTERVAL, Placement, Pose};
use crate::canvas::Canvas;
use crate::error::RenderError;
use crate::scene::{LayerPlace, SplitMark};

/// 整像素矩形 `(left, top, right, bottom)`，整张画布坐标。
type Rect = (i32, i32, i32, i32);

/// 不动内容的一段：只留画到的那块，`left` / `top` 是它在整张画布里的位置。
struct Segment {
    left: i32,

    top: i32,

    pixmap: Pixmap,
}

/// 两段之间的一个动的节点。
struct Mover {
    mark: SplitMark,

    /// 循环动画节点在 `Retained::animated` 里的下标；过渡中的节点为 `None`。
    keyframes: Option<usize>,

    /// 原样画出来全透明：不画、不算变化。
    blank: bool,

    /// 上一帧占的矩形。
    bounds: Option<Rect>,

    /// 上级里裁剪子节点的框（由外到里）：盒子与圆角半径，整张画布像素。
    clips: Vec<((f32, f32, f32, f32), f32)>,
}

/// 局部重画要的缓存。
pub(super) struct Partial {
    /// 不动内容的各段，比动的节点多一段；空段为 `None`。
    segments: Vec<Option<Segment>>,

    /// 动的节点（按画序），与段交替叠放。
    movers: Vec<Mover>,

    /// 上一帧的整张位图。
    frame: Pixmap,
}

impl Stage {
    /// 这一帧能不能局部重画：有循环动画（只有过渡时走过渡自己的脏矩形）、动画节点都独立、过渡节点的上级都独立。
    pub(super) fn partial_fits(&self, retained: &Retained) -> bool {
        #[cfg(test)]
        if self.full_only {
            return false;
        }
        !self.still()
            && !retained.animated.is_empty()
            && retained
                .animated
                .iter()
                .all(|(node, _)| retained.scene.isolated(*node))
            && retained.transitions.iter().all(|transition| {
                // 过渡节点整棵子树当一块画，子孙里有循环动画的话这块每帧都得按姿态重画，交给整张重画
                retained.scene.isolated_ancestors(transition.node)
                    && !retained.animated.iter().any(|(node, _)| {
                        *node == transition.node
                            || retained.scene.has_ancestor(*node, transition.node)
                    })
            })
    }

    /// 按局部重画出 `now` 这一帧并写入 `target`（若 `target` 已有同尺寸上一帧，只回写脏矩形，省掉整帧克隆）。
    /// 不适合局部重画时返回 `None`，调用方整张重画。
    pub(super) fn paint_partial_into(
        &mut self,
        retained: &mut Retained,
        now: Instant,
        target: &mut Option<Pixmap>,
    ) -> Result<Option<FrameMeta>, RenderError> {
        if !self.partial_fits(retained) {
            retained.partial = None;
            return Ok(None);
        }
        let (x, y) = retained.origin;
        let sliding: Vec<NodeId> = retained
            .transitions
            .iter()
            .map(|transition| transition.node)
            .collect();
        for transition in &retained.transitions {
            let placed = (!transition.finished(now)).then(|| {
                let at = transition.at(now);
                Placement {
                    x: at.x + x,
                    y: at.y + y,
                    ..at
                }
            });
            retained.scene.set_placed(transition.node, placed);
        }
        retained
            .transitions
            .retain(|transition| !transition.finished(now));
        let fresh = retained.partial.is_none();
        if fresh {
            retained.partial = Some(self.build_partial(retained)?);
        }
        let Some(partial) = retained.partial.as_mut() else {
            return Ok(None);
        };
        let elapsed = self
            .clock
            .map_or(Duration::ZERO, |clock| now.saturating_duration_since(clock));
        let size = retained.size;
        let mut poses = Vec::with_capacity(partial.movers.len());
        let mut damage = Vec::new();
        for mover in &mut partial.movers {
            let pose = mover
                .keyframes
                .and_then(|index| retained.animated.get(index))
                .map_or(Pose::REST, |(_, keyframes)| keyframes.pose(elapsed));
            poses.push(pose);
            if mover.blank {
                continue;
            }
            let now_bounds = match mover.keyframes {
                Some(_) => retained.scene.posed_bounds(
                    mover.mark.node,
                    &mut self.text,
                    LayerPlace {
                        parent: mover.mark.parent,
                        size,
                    },
                    pose,
                )?,
                None => Some(
                    retained
                        .scene
                        .placed_bounds(mover.mark.node, mover.mark.parent)?,
                ),
            };
            // 过渡播完、停在原处的节点不再算变化
            let changed = mover.keyframes.is_some()
                || sliding.contains(&mover.mark.node)
                || now_bounds != mover.bounds;
            if changed {
                damage.extend(mover.bounds);
                damage.extend(now_bounds);
            }
            mover.bounds = now_bounds;
        }
        let damage = merge(
            damage
                .into_iter()
                .filter_map(|rect| clamp(rect, size))
                .collect(),
        );
        let full_rect = (0, 0, size.0 as i32, size.1 as i32);
        let full_damage = damage.len() == 1 && damage[0] == full_rect;

        let mut frame = Canvas::from_pixmap(std::mem::replace(
            &mut partial.frame,
            Pixmap::new(1, 1).ok_or(RenderError::InvalidSize {
                width: 1,
                height: 1,
            })?,
        ));
        if full_damage {
            // 整张重画（首帧）直接画进 frame，省掉分配整张 patch 与整帧回写拷贝
            frame.clear();
            paint_area(
                &mut frame,
                full_rect,
                partial,
                &poses,
                &retained.scene,
                &mut self.text,
                &mut self.shadows,
                size,
            )?;
        } else {
            for &area in &damage {
                let (left, top, right, bottom) = area;
                let mut patch = Canvas::new((right - left) as u32, (bottom - top) as u32)?;
                paint_area(
                    &mut patch,
                    area,
                    partial,
                    &poses,
                    &retained.scene,
                    &mut self.text,
                    &mut self.shadows,
                    size,
                )?;
                frame.replace(left, top, &patch.into_pixmap());
            }
        }
        partial.frame = frame.into_pixmap();
        if !fresh
            && !full_damage
            && let Some(dst) = target.as_mut()
            && (dst.width(), dst.height()) == size
        {
            for &(left, top, right, bottom) in &damage {
                copy_subrect(&partial.frame, dst, left, top, right, bottom);
            }
        } else {
            copy_full_into(&partial.frame, target);
        }
        Ok(Some(FrameMeta {
            content_x: x as u32,
            content_y: y as u32,
            content_width: retained.content.0 as u32,
            content_height: retained.content.1 as u32,
            scale: retained.scale,
            next_frame: if !retained.transitions.is_empty() {
                Some(FRAME_INTERVAL)
            } else {
                self.loops_running(retained, now).then_some(LOOP_INTERVAL)
            },
        }))
    }

    /// 切段：先按分段模式走一遍记下动的节点的画序，再复用单张暂存画布把每段不空的画出来、裁到画到的那块。
    fn build_partial(&mut self, retained: &Retained) -> Result<Partial, RenderError> {
        let size = retained.size;
        let mut probe = Canvas::new(1, 1)?;
        let marks = retained.scene.paint_range(
            retained.root,
            &mut probe,
            &mut self.text,
            None,
            retained.origin,
            0..0,
        )?;
        let mut segments = Vec::with_capacity(marks.len() + 1);
        let mut scratch = self.take_scratch(size)?;
        let mut dirty: Option<(usize, usize, usize, usize)> = None;
        for index in 0..=marks.len() {
            let start = if index == 0 {
                0
            } else {
                marks[index - 1].order + 1
            };
            let end = marks.get(index).map_or(usize::MAX, |mark| mark.order);
            if start >= end {
                segments.push(None);
                continue;
            }
            let mut canvas = match scratch.take() {
                Some(pixmap) => {
                    let mut c = Canvas::from_empty_pixmap(pixmap);
                    if let Some((l, t, r, b)) = dirty.take() {
                        c.clear_rect(l, t, r, b);
                    }
                    c
                }
                None => Canvas::new(size.0, size.1)?,
            };
            retained.scene.paint_range(
                retained.root,
                &mut canvas,
                &mut self.text,
                Some(&mut self.shadows),
                retained.origin,
                start..end,
            )?;
            if canvas.is_empty() {
                scratch = Some(canvas.into_pixmap());
                segments.push(None);
                continue;
            }
            let pixmap = canvas.into_pixmap();
            let cropped = crop_reusing(pixmap);
            segments.push(cropped.segment);
            scratch = cropped.reused;
            dirty = cropped.dirty;
        }
        if let Some(mut pixmap) = scratch {
            if let Some((l, t, r, b)) = dirty {
                let mut c = Canvas::from_empty_pixmap(pixmap);
                c.clear_rect(l, t, r, b);
                pixmap = c.into_pixmap();
            }
            self.scratch = Some(pixmap);
        }
        let whole = Some((0, 0, size.0 as i32, size.1 as i32));
        let mut movers = Vec::with_capacity(marks.len());
        for mark in marks {
            let keyframes = retained
                .animated
                .iter()
                .position(|(node, _)| *node == mark.node);
            let blank = keyframes.is_some()
                && retained.scene.posed_blank(
                    mark.node,
                    &mut self.text,
                    LayerPlace {
                        parent: mark.parent,
                        size,
                    },
                )?;
            let clips = retained.scene.ancestor_clips(mark.node, mark.parent)?;
            // 第一帧把整张画布当作变了的区域
            movers.push(Mover {
                mark,
                keyframes,
                blank,
                bounds: whole,
                clips,
            });
        }
        Ok(Partial {
            segments,
            movers,
            frame: Canvas::new(size.0, size.1)?.into_pixmap(),
        })
    }

    fn take_scratch(&mut self, size: (u32, u32)) -> Result<Option<Pixmap>, RenderError> {
        if let Some(pixmap) = self.scratch.take()
            && (pixmap.width(), pixmap.height()) == size
        {
            return Ok(Some(pixmap));
        }
        Ok(Some(Canvas::new(size.0, size.1)?.into_pixmap()))
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_area(
    target: &mut Canvas,
    area: Rect,
    partial: &Partial,
    poses: &[Pose],
    scene: &crate::scene::Scene,
    text: &mut crate::text::TextPainter,
    shadows: &mut crate::scene::ShadowCache,
    size: (u32, u32),
) -> Result<(), RenderError> {
    let (left, top, _, _) = area;
    for (index, segment) in partial.segments.iter().enumerate() {
        if let Some(segment) = segment {
            let own = (
                segment.left,
                segment.top,
                segment.left + segment.pixmap.width() as i32,
                segment.top + segment.pixmap.height() as i32,
            );
            if overlaps(own, area) {
                target.composite(segment.left - left, segment.top - top, &segment.pixmap);
            }
        }
        let Some(mover) = partial.movers.get(index) else {
            continue;
        };
        if mover.blank || !mover.bounds.is_some_and(|own| overlaps(own, area)) {
            continue;
        }
        for &((x, y, width, height), radius) in &mover.clips {
            target.push_clip(x - left as f32, y - top as f32, width, height, radius);
        }
        match mover.keyframes {
            Some(_) => scene.draw_posed(
                mover.mark.node,
                target,
                text,
                LayerPlace {
                    parent: mover.mark.parent,
                    size,
                },
                poses[index],
                (left as f32, top as f32),
            )?,
            None => scene.paint_node_region(
                mover.mark.node,
                target,
                text,
                Some(shadows),
                mover.mark.parent,
                (left, top),
                size,
            )?,
        }
        for _ in &mover.clips {
            target.pop_clip();
        }
    }
    Ok(())
}

/// 把 `src` 中 `(left, top, right, bottom)` 子矩形逐行拷入同尺寸 `dst`。
pub(super) fn copy_subrect(
    src: &Pixmap,
    dst: &mut Pixmap,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) {
    let width = src.width() as usize;
    let x0 = (left.max(0) as usize).min(width);
    let x1 = (right.max(0) as usize).min(width);
    let y0 = (top.max(0) as usize).min(src.height() as usize);
    let y1 = (bottom.max(0) as usize).min(src.height() as usize);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let stride = width * 4;
    let row_start = x0 * 4;
    let row_end = x1 * 4;
    let src_data = src.data();
    let dst_data = dst.data_mut();
    for y in y0..y1 {
        let base = y * stride;
        dst_data[base + row_start..base + row_end]
            .copy_from_slice(&src_data[base + row_start..base + row_end]);
    }
}

/// 把整张 `src` 写入 `target`：尺寸相同时直接原地覆写避免重分配。
pub(super) fn copy_full_into(src: &Pixmap, target: &mut Option<Pixmap>) {
    if let Some(dst) = target.as_mut()
        && dst.width() == src.width()
        && dst.height() == src.height()
    {
        dst.data_mut().copy_from_slice(src.data());
        return;
    }
    *target = Some(src.clone());
}

struct CroppedSegment {
    segment: Option<Segment>,
    reused: Option<Pixmap>,
    dirty: Option<(usize, usize, usize, usize)>,
}

/// 裁掉四周全透明的部分；若已裁出小图则返回原 `Pixmap` 供下一段复用并附上脏矩形。
fn crop_reusing(pixmap: Pixmap) -> CroppedSegment {
    let (width, height) = (pixmap.width() as usize, pixmap.height() as usize);
    let Some((left, top, right, bottom)) = drawn_bounds(&pixmap) else {
        return CroppedSegment {
            segment: None,
            reused: Some(pixmap),
            dirty: None,
        };
    };
    if (left, top, right, bottom) == (0, 0, width, height) {
        return CroppedSegment {
            segment: Some(Segment {
                left: 0,
                top: 0,
                pixmap,
            }),
            reused: None,
            dirty: None,
        };
    }
    let Some(rect) = IntRect::from_xywh(
        left as i32,
        top as i32,
        (right - left) as u32,
        (bottom - top) as u32,
    ) else {
        return CroppedSegment {
            segment: None,
            reused: Some(pixmap),
            dirty: Some((left, top, right, bottom)),
        };
    };
    let cropped = pixmap.clone_rect(rect).map(|cropped| Segment {
        left: left as i32,
        top: top as i32,
        pixmap: cropped,
    });
    CroppedSegment {
        segment: cropped,
        reused: Some(pixmap),
        dirty: Some((left, top, right, bottom)),
    }
}

/// 画到的范围 `(left, top, right, bottom)`（右下不含），即不透明度不为 0 的像素的外接矩形；整张全透明时为 `None`。
///
/// 先从上、下两头找第一行有内容的，再在两行之间逐行只看还没算进范围的左右两截：大片透明的段不用每个像素都看。
fn drawn_bounds(pixmap: &Pixmap) -> Option<(usize, usize, usize, usize)> {
    // 两个像素一组读成 u64，只看两个不透明度字节
    const ALPHAS: u64 = 0xff00_0000_ff00_0000;
    let width = pixmap.width() as usize;
    let bytes = pixmap.data();
    let blank = |row: usize| {
        let (pairs, rest) = bytes[row * width * 4..(row + 1) * width * 4].as_chunks::<8>();
        pairs
            .iter()
            .all(|pair| u64::from_le_bytes(*pair) & ALPHAS == 0)
            && rest.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0)
    };
    let height = pixmap.height() as usize;
    let top = (0..height).find(|&row| !blank(row))?;
    let bottom = (top..height).rev().find(|&row| !blank(row))? + 1;
    let pixels = pixmap.pixels();
    let drawn = |pixel: &tiny_skia::PremultipliedColorU8| pixel.alpha() != 0;
    let (mut left, mut right) = (width, 0);
    for row in top..bottom {
        let line = &pixels[row * width..(row + 1) * width];
        if let Some(first) = line[..left].iter().position(drawn) {
            left = first;
        }
        let from = right.max(left);
        if let Some(last) = line[from..].iter().rposition(drawn) {
            right = from + last + 1;
        }
    }
    Some((left, top, right, bottom))
}

fn clamp((left, top, right, bottom): Rect, (width, height): (u32, u32)) -> Option<Rect> {
    let (left, top) = (left.max(0), top.max(0));
    let (right, bottom) = (right.min(width as i32), bottom.min(height as i32));
    (right > left && bottom > top).then_some((left, top, right, bottom))
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

/// 相互重叠的矩形并成一个，直到两两不重叠：同一块不画两遍。
fn merge(mut rects: Vec<Rect>) -> Vec<Rect> {
    let mut merged = true;
    while merged {
        merged = false;
        'outer: for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                if overlaps(rects[i], rects[j]) {
                    let (a, b) = (rects[i], rects.swap_remove(j));
                    rects[i] = (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3));
                    merged = true;
                    break 'outer;
                }
            }
        }
    }
    rects
}

#[cfg(test)]
mod tests;
