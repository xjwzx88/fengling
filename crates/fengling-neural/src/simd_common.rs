//! 含章（`q8_matrix`）与知意（`q8_row`）共用的 CPU SIMD 底层原语：
//! 统一的运行时指令集探测与多线程不重叠输出指针包装。

/// 仅用于多线程写入互不重叠列区间的原始指针包装。
#[derive(Clone, Copy)]
pub(crate) struct SendMutPtr(pub(crate) *mut f32);

// SAFETY: 调用方保证每个 rayon 任务仅写入各自专属且互不重叠的 `[row_start..row_end]` 列区间。
unsafe impl Send for SendMutPtr {}
unsafe impl Sync for SendMutPtr {}

impl SendMutPtr {
    /// 写入输出缓冲区指定偏移处元素。
    ///
    /// # Safety
    /// 调用方必须保证 `offset` 在有效分配边界内且无并发写冲突。
    #[inline]
    pub(crate) unsafe fn write(self, offset: usize, val: f32) {
        // SAFETY: 由调用方保证 offset 在边界内且无并发写冲突。
        unsafe { *self.0.add(offset) = val };
    }
}

/// x86_64 是否同时支持 AVX2 与 FMA。
#[cfg(target_arch = "x86_64")]
#[inline]
pub(crate) fn supports_avx2_fma() -> bool {
    is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma")
}

/// x86_64 是否支持完整的 AVX-512 VNNI 指令集。
#[cfg(target_arch = "x86_64")]
#[inline]
pub(crate) fn supports_avx512_vnni() -> bool {
    is_x86_feature_detected!("avx512f")
        && is_x86_feature_detected!("avx512bw")
        && is_x86_feature_detected!("avx512dq")
        && is_x86_feature_detected!("avx512vl")
        && is_x86_feature_detected!("avx512vnni")
}

/// aarch64 是否支持 ARMv8.2 `dotprod`（`vdotq_s32`）。
#[cfg(target_arch = "aarch64")]
#[inline]
pub(crate) fn supports_aarch64_dotprod() -> bool {
    std::arch::is_aarch64_feature_detected!("dotprod")
}

/// aarch64 是否支持 ARMv8.6 `i8mm`（`smmla`）。
#[cfg(target_arch = "aarch64")]
#[inline]
pub(crate) fn supports_aarch64_i8mm() -> bool {
    std::arch::is_aarch64_feature_detected!("i8mm")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn send_mut_ptr_writes_disjoint_slots() {
        let mut buf = [0.0f32; 4];
        let ptr = SendMutPtr(buf.as_mut_ptr());
        for i in 0..buf.len() {
            // SAFETY: i < buf.len() 且单线程依次写入互不重叠槽位。
            unsafe { ptr.write(i, (i as f32) + 1.5) };
        }
        assert_eq!(buf, [1.5, 2.5, 3.5, 4.5]);
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn avx512_vnni_implies_avx2_fma() {
        if supports_avx512_vnni() {
            assert!(supports_avx2_fma());
        }
    }
}
