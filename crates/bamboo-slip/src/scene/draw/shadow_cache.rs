//! 跨帧阴影遮罩缓存：九宫格缩减后的阴影遮罩只与形状边缘、圆角、模糊半径及子像素对齐有关，
//! 与窗口中间拉伸的宽高无关；连续打字时窗口宽度增长可以直接复用已模糊好的紧凑遮罩，省掉重画与三遍模糊。

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use tiny_skia::Pixmap;

use crate::scene::{EffectKind, SliceRepeat};

/// 最多缓存多少份紧凑阴影遮罩（每份通常几十至百余 KB，上限控制在几 MB 内）。
const CACHE_LIMIT: usize = 32;

/// 图片 / SVG 填充参与阴影缓存键时的标识参数。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::scene) struct ImageShadowKey {
    pub(in crate::scene) ptr: usize,

    pub(in crate::scene) size: (u32, u32),

    pub(in crate::scene) slice: Option<[u32; 4]>,

    pub(in crate::scene) repeat: SliceRepeat,

    pub(in crate::scene) pixels_per_px: u32,
}

/// 图片 / SVG 源图在九宫格或拉伸下的 alpha 均匀性特征（跨帧缓存，避免每帧扫描源图）。
#[derive(Debug, Clone, Copy)]
pub(in crate::scene) struct ImageAlphaProps {
    /// 中段列在每一行上 alpha 恒定：水平方向可按九宫格缩减。
    pub(in crate::scene) uniform_x: bool,

    /// 中段行在每一列上 alpha 恒定：竖直方向可按九宫格缩减。
    pub(in crate::scene) uniform_y: bool,

    /// 九宫格中间格（或整张非九宫格图）完全不透明（alpha == 255）。
    pub(in crate::scene) center_opaque: bool,

    /// 整张源图所有像素完全不透明（alpha == 255）。
    pub(in crate::scene) fully_opaque: bool,
}

/// 紧凑阴影遮罩的缓存键：决定离屏形状与模糊结果的全部几何参数。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::scene) struct ShadowKey {
    pub(in crate::scene) kind: EffectKind,

    pub(in crate::scene) blur: u32,

    pub(in crate::scene) spread: u32,

    pub(in crate::scene) radius: u32,

    pub(in crate::scene) fill_alpha: u8,

    pub(in crate::scene) border: Option<(u32, u8)>,

    /// 图片 / SVG 填充标识；纯色或渐变填充为 `None`。
    pub(in crate::scene) image: Option<ImageShadowKey>,

    /// 离屏画布里形状的位置与缩减后的宽高（位模式）。
    pub(in crate::scene) shifted: [u32; 4],

    /// 内阴影时本体形状的位置（位模式）；投影为 `None`。
    pub(in crate::scene) inside: Option<[u32; 2]>,

    pub(in crate::scene) mask_size: (u32, u32),
}

struct ShadowEntry {
    alpha: Arc<Vec<u8>>,

    /// 图片源图的弱引用守卫，防止 `Arc<Pixmap>` 释放并复用同一地址导致误命中。
    guard: Option<Weak<Pixmap>>,
}

type AlphaPropsKey = (usize, (u32, u32), Option<[u32; 4]>);

/// 挂在 [`crate::Stage`] 上的跨帧阴影缓存。
#[derive(Default)]
pub(crate) struct ShadowCache {
    entries: HashMap<ShadowKey, ShadowEntry>,

    alpha_props: HashMap<AlphaPropsKey, (Weak<Pixmap>, ImageAlphaProps)>,
}

impl ShadowCache {
    pub(in crate::scene) fn get(
        &self,
        key: &ShadowKey,
        expected_pixmap: Option<&Arc<Pixmap>>,
    ) -> Option<Arc<Vec<u8>>> {
        let entry = self.entries.get(key)?;
        match (&entry.guard, expected_pixmap) {
            (Some(weak), Some(expected)) => {
                let alive = weak.upgrade()?;
                if !Arc::ptr_eq(&alive, expected) {
                    return None;
                }
            }
            (None, None) => {}
            _ => return None,
        }
        Some(Arc::clone(&entry.alpha))
    }

    pub(in crate::scene) fn insert(
        &mut self,
        key: ShadowKey,
        alpha: Arc<Vec<u8>>,
        guard: Option<&Arc<Pixmap>>,
    ) {
        if self.entries.len() >= CACHE_LIMIT {
            self.entries.clear();
        }
        self.entries.insert(
            key,
            ShadowEntry {
                alpha,
                guard: guard.map(Arc::downgrade),
            },
        );
    }

    pub(in crate::scene) fn alpha_props(
        &mut self,
        pixmap: &Arc<Pixmap>,
        slice_bits: Option<[u32; 4]>,
        compute: impl FnOnce() -> ImageAlphaProps,
    ) -> ImageAlphaProps {
        let key = (
            Arc::as_ptr(pixmap) as usize,
            (pixmap.width(), pixmap.height()),
            slice_bits,
        );
        if let Some((weak, props)) = self.alpha_props.get(&key)
            && weak
                .upgrade()
                .is_some_and(|alive| Arc::ptr_eq(&alive, pixmap))
        {
            return *props;
        }
        let props = compute();
        if self.alpha_props.len() >= CACHE_LIMIT {
            self.alpha_props.clear();
        }
        self.alpha_props
            .insert(key, (Arc::downgrade(pixmap), props));
        props
    }
}
