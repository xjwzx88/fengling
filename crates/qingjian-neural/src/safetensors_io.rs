//! 纯 Rust 零拷贝 safetensors 读取层（`memmap2` + `safetensors`），替代 `candle_core::safetensors`。

use std::borrow::Cow;
use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

use memmap2::Mmap;
use safetensors::{Dtype, SafeTensors};

use crate::NeuralError;

/// 单个张量在 safetensors 载荷中的元信息。
struct TensorMeta {
    dtype: Dtype,
    shape: Vec<usize>,
    start: usize,
    end: usize,
}

/// 张量的零拷贝字节视图。
#[derive(Clone)]
pub(crate) struct TensorSlice<'a> {
    dtype: Dtype,
    shape: Cow<'a, [usize]>,
    data: &'a [u8],
}

impl<'a> TensorSlice<'a> {
    #[inline]
    pub fn dtype(&self) -> Dtype {
        self.dtype
    }

    #[inline]
    pub fn shape(&self) -> &[usize] {
        &self.shape
    }

    #[inline]
    pub fn data(&self) -> &'a [u8] {
        self.data
    }
}

/// 内存映射的 safetensors 文件：打开时解析一次 header，后续 `get()` 均为 O(1) 零拷贝切片。
pub(crate) struct MmapedSafetensors {
    mmap: Mmap,
    data_offset: usize,
    tensors: HashMap<String, TensorMeta>,
}

impl MmapedSafetensors {
    /// # Safety
    /// 调用方保证文件在 `MmapedSafetensors` 存活期间不被外部修改或截断。
    pub unsafe fn new(path: &Path) -> Result<Self, NeuralError> {
        let file = File::open(path).map_err(|source| NeuralError::Io {
            path: path.to_owned(),
            source,
        })?;
        // SAFETY: 遵循调用方契约，模型文件在运行期间只读不改。
        let mmap = unsafe { Mmap::map(&file) }.map_err(|source| NeuralError::Io {
            path: path.to_owned(),
            source,
        })?;
        let (header_len, metadata) = SafeTensors::read_metadata(&mmap)?;
        let data_offset = 8usize
            .checked_add(header_len)
            .ok_or(NeuralError::Corrupt("safetensors header overflow"))?;
        let mut tensors = HashMap::with_capacity(metadata.tensors().len());
        for (name, info) in metadata.tensors() {
            let (start, end) = info.data_offsets;
            let abs_start = data_offset
                .checked_add(start)
                .ok_or(NeuralError::Corrupt("safetensors tensor offset overflow"))?;
            let abs_end = data_offset
                .checked_add(end)
                .ok_or(NeuralError::Corrupt("safetensors tensor offset overflow"))?;
            if abs_start > abs_end || abs_end > mmap.len() {
                return Err(NeuralError::Corrupt("safetensors tensor out of bounds"));
            }
            tensors.insert(
                name.clone(),
                TensorMeta {
                    dtype: info.dtype,
                    shape: info.shape.clone(),
                    start,
                    end,
                },
            );
        }
        Ok(Self {
            mmap,
            data_offset,
            tensors,
        })
    }

    pub fn get(&self, name: &str) -> Result<TensorSlice<'_>, NeuralError> {
        let meta = self
            .tensors
            .get(name)
            .ok_or_else(|| NeuralError::MissingTensor(name.to_owned()))?;
        Ok(TensorSlice {
            dtype: meta.dtype,
            shape: Cow::Borrowed(&meta.shape),
            data: &self.mmap[self.data_offset + meta.start..self.data_offset + meta.end],
        })
    }
}

/// 统一的只读 safetensors 来源（支持 mmap 文件与 `.qjm` 内存切片）。
pub(crate) trait TensorSource {
    fn get_tensor(&self, name: &str) -> Result<TensorSlice<'_>, NeuralError>;

    fn has_tensor(&self, name: &str) -> bool {
        self.get_tensor(name).is_ok()
    }
}

impl TensorSource for MmapedSafetensors {
    fn get_tensor(&self, name: &str) -> Result<TensorSlice<'_>, NeuralError> {
        self.get(name)
    }
}

impl TensorSource for SafeTensors<'_> {
    fn get_tensor(&self, name: &str) -> Result<TensorSlice<'_>, NeuralError> {
        let view = self
            .tensor(name)
            .map_err(|_| NeuralError::MissingTensor(name.to_owned()))?;
        Ok(TensorSlice {
            dtype: view.dtype(),
            shape: Cow::Owned(view.shape().to_vec()),
            data: view.data(),
        })
    }
}

/// IEEE 754 binary16 → f32（小端 u16）。
#[inline]
pub(crate) fn f16_to_f32(h: u16) -> f32 {
    let s = ((h >> 15) as u32) << 31;
    let e = ((h >> 10) & 0x1f) as u32;
    let m = (h & 0x3ff) as u32;
    if e == 0 {
        let v = m as f32 * 2f32.powi(-24);
        if s != 0 { -v } else { v }
    } else if e == 31 {
        f32::from_bits(s | 0x7f80_0000 | (m << 13))
    } else {
        f32::from_bits(s | ((e + 112) << 23) | (m << 13))
    }
}

/// bfloat16 → f32（小端 u16）。
#[inline]
pub(crate) fn bf16_to_f32(b: u16) -> f32 {
    f32::from_bits((b as u32) << 16)
}

/// 从张量视图解包浮点数据（支持 F16 / BF16 / F32）并校验期望形状。
pub(crate) fn read_f32_tensor(
    source: &impl TensorSource,
    name: &str,
    expected_shape: &[usize],
) -> Result<Vec<f32>, NeuralError> {
    let view = source.get_tensor(name)?;
    if view.shape() != expected_shape {
        return Err(NeuralError::Corrupt("unexpected tensor shape"));
    }
    unpack_f32_all(view)
}

/// 将任意 F16 / BF16 / F32 张量视图完整解包为 `Vec<f32>`。
pub(crate) fn unpack_f32_all(view: TensorSlice<'_>) -> Result<Vec<f32>, NeuralError> {
    let n: usize = view.shape().iter().product();
    let data = view.data();
    let mut out = vec![0.0f32; n];
    match view.dtype() {
        Dtype::F16 => {
            if data.len() != n * 2 {
                return Err(NeuralError::Corrupt("f16 tensor byte length mismatch"));
            }
            for (dst, &pair) in out.iter_mut().zip(data.as_chunks::<2>().0) {
                *dst = f16_to_f32(u16::from_le_bytes(pair));
            }
        }
        Dtype::BF16 => {
            if data.len() != n * 2 {
                return Err(NeuralError::Corrupt("bf16 tensor byte length mismatch"));
            }
            for (dst, &pair) in out.iter_mut().zip(data.as_chunks::<2>().0) {
                *dst = bf16_to_f32(u16::from_le_bytes(pair));
            }
        }
        Dtype::F32 => {
            if data.len() != n * 4 {
                return Err(NeuralError::Corrupt("f32 tensor byte length mismatch"));
            }
            for (dst, &quad) in out.iter_mut().zip(data.as_chunks::<4>().0) {
                *dst = f32::from_le_bytes(quad);
            }
        }
        _ => return Err(NeuralError::Corrupt("unsupported float tensor dtype")),
    }
    Ok(out)
}
