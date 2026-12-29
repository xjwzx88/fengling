//! 知意 CPU 快路径的 AVX2+FMA / ARM64 NEON 向量算子：LayerNorm、RoPE、逐元素乘与 Softmax。

#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "avx2,fma")]
fn hsum256_avx2(v: std::arch::x86_64::__m256) -> f32 {
    use std::arch::x86_64::{
        _mm_add_ps, _mm_add_ss, _mm_cvtss_f32, _mm_movehl_ps, _mm_shuffle_ps,
        _mm256_castps256_ps128, _mm256_extractf128_ps,
    };
    let low = _mm256_castps256_ps128(v);
    let high = _mm256_extractf128_ps(v, 1);
    let quad = _mm_add_ps(low, high);
    let pair = _mm_add_ps(quad, _mm_movehl_ps(quad, quad));
    let single = _mm_add_ss(pair, _mm_shuffle_ps(pair, pair, 0b01));
    _mm_cvtss_f32(single)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
pub(super) unsafe fn layer_norm_rows_avx2(
    x: &[f32],
    t: usize,
    d: usize,
    weight: &[f32],
    bias: Option<&[f32]>,
    eps: f32,
    out: &mut [f32],
) {
    use std::arch::x86_64::{
        _mm256_add_ps, _mm256_fmadd_ps, _mm256_loadu_ps, _mm256_mul_ps, _mm256_set1_ps,
        _mm256_setzero_ps, _mm256_storeu_ps, _mm256_sub_ps,
    };
    let inv_d = 1.0 / d as f32;
    for row in 0..t {
        let src = &x[row * d..(row + 1) * d];
        let dst = &mut out[row * d..(row + 1) * d];
        let mut acc0 = _mm256_setzero_ps();
        let mut acc1 = _mm256_setzero_ps();
        let mut i = 0usize;
        while i + 16 <= d {
            unsafe {
                acc0 = _mm256_add_ps(acc0, _mm256_loadu_ps(src.as_ptr().add(i)));
                acc1 = _mm256_add_ps(acc1, _mm256_loadu_ps(src.as_ptr().add(i + 8)));
            }
            i += 16;
        }
        let mut sum = hsum256_avx2(_mm256_add_ps(acc0, acc1));
        while i < d {
            unsafe { sum += *src.get_unchecked(i) };
            i += 1;
        }
        let mean = sum * inv_d;
        let vmean = _mm256_set1_ps(mean);

        let mut var0 = _mm256_setzero_ps();
        let mut var1 = _mm256_setzero_ps();
        i = 0;
        while i + 16 <= d {
            unsafe {
                let d0 = _mm256_sub_ps(_mm256_loadu_ps(src.as_ptr().add(i)), vmean);
                let d1 = _mm256_sub_ps(_mm256_loadu_ps(src.as_ptr().add(i + 8)), vmean);
                var0 = _mm256_fmadd_ps(d0, d0, var0);
                var1 = _mm256_fmadd_ps(d1, d1, var1);
            }
            i += 16;
        }
        let mut var_sum = hsum256_avx2(_mm256_add_ps(var0, var1));
        while i < d {
            unsafe {
                let c = *src.get_unchecked(i) - mean;
                var_sum += c * c;
            }
            i += 1;
        }
        let inv_std = 1.0 / (var_sum * inv_d + eps).sqrt();
        let vinv = _mm256_set1_ps(inv_std);
        i = 0;
        if let Some(b) = bias {
            while i + 8 <= d {
                unsafe {
                    let norm = _mm256_mul_ps(
                        _mm256_sub_ps(_mm256_loadu_ps(src.as_ptr().add(i)), vmean),
                        vinv,
                    );
                    let wv = _mm256_loadu_ps(weight.as_ptr().add(i));
                    let bv = _mm256_loadu_ps(b.as_ptr().add(i));
                    _mm256_storeu_ps(dst.as_mut_ptr().add(i), _mm256_fmadd_ps(norm, wv, bv));
                }
                i += 8;
            }
            while i < d {
                unsafe {
                    *dst.get_unchecked_mut(i) =
                        (*src.get_unchecked(i) - mean) * inv_std * *weight.get_unchecked(i)
                            + *b.get_unchecked(i);
                }
                i += 1;
            }
        } else {
            while i + 8 <= d {
                unsafe {
                    let norm = _mm256_mul_ps(
                        _mm256_sub_ps(_mm256_loadu_ps(src.as_ptr().add(i)), vmean),
                        vinv,
                    );
                    let wv = _mm256_loadu_ps(weight.as_ptr().add(i));
                    _mm256_storeu_ps(dst.as_mut_ptr().add(i), _mm256_mul_ps(norm, wv));
                }
                i += 8;
            }
            while i < d {
                unsafe {
                    *dst.get_unchecked_mut(i) =
                        (*src.get_unchecked(i) - mean) * inv_std * *weight.get_unchecked(i);
                }
                i += 1;
            }
        }
    }
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
pub(super) unsafe fn layer_norm_rows_neon(
    x: &[f32],
    t: usize,
    d: usize,
    weight: &[f32],
    bias: Option<&[f32]>,
    eps: f32,
    out: &mut [f32],
) {
    use std::arch::aarch64::{
        vaddq_f32, vaddvq_f32, vdupq_n_f32, vfmaq_f32, vld1q_f32, vmulq_f32, vst1q_f32, vsubq_f32,
    };
    let inv_d = 1.0 / d as f32;
    for row in 0..t {
        let src = &x[row * d..(row + 1) * d];
        let dst = &mut out[row * d..(row + 1) * d];
        let mut acc0 = vdupq_n_f32(0.0);
        let mut acc1 = vdupq_n_f32(0.0);
        let mut i = 0usize;
        while i + 8 <= d {
            unsafe {
                acc0 = vaddq_f32(acc0, vld1q_f32(src.as_ptr().add(i)));
                acc1 = vaddq_f32(acc1, vld1q_f32(src.as_ptr().add(i + 4)));
            }
            i += 8;
        }
        let mut sum = vaddvq_f32(vaddq_f32(acc0, acc1));
        while i < d {
            unsafe { sum += *src.get_unchecked(i) };
            i += 1;
        }
        let mean = sum * inv_d;
        let vmean = vdupq_n_f32(mean);

        let mut var0 = vdupq_n_f32(0.0);
        let mut var1 = vdupq_n_f32(0.0);
        i = 0;
        while i + 8 <= d {
            unsafe {
                let d0 = vsubq_f32(vld1q_f32(src.as_ptr().add(i)), vmean);
                let d1 = vsubq_f32(vld1q_f32(src.as_ptr().add(i + 4)), vmean);
                var0 = vfmaq_f32(var0, d0, d0);
                var1 = vfmaq_f32(var1, d1, d1);
            }
            i += 8;
        }
        let mut var_sum = vaddvq_f32(vaddq_f32(var0, var1));
        while i < d {
            unsafe {
                let c = *src.get_unchecked(i) - mean;
                var_sum += c * c;
            }
            i += 1;
        }
        let inv_std = 1.0 / (var_sum * inv_d + eps).sqrt();
        let vinv = vdupq_n_f32(inv_std);
        i = 0;
        if let Some(b) = bias {
            while i + 4 <= d {
                unsafe {
                    let norm = vmulq_f32(vsubq_f32(vld1q_f32(src.as_ptr().add(i)), vmean), vinv);
                    let wv = vld1q_f32(weight.as_ptr().add(i));
                    let bv = vld1q_f32(b.as_ptr().add(i));
                    vst1q_f32(dst.as_mut_ptr().add(i), vfmaq_f32(bv, norm, wv));
                }
                i += 4;
            }
            while i < d {
                unsafe {
                    *dst.get_unchecked_mut(i) =
                        (*src.get_unchecked(i) - mean) * inv_std * *weight.get_unchecked(i)
                            + *b.get_unchecked(i);
                }
                i += 1;
            }
        } else {
            while i + 4 <= d {
                unsafe {
                    let norm = vmulq_f32(vsubq_f32(vld1q_f32(src.as_ptr().add(i)), vmean), vinv);
                    let wv = vld1q_f32(weight.as_ptr().add(i));
                    vst1q_f32(dst.as_mut_ptr().add(i), vmulq_f32(norm, wv));
                }
                i += 4;
            }
            while i < d {
                unsafe {
                    *dst.get_unchecked_mut(i) =
                        (*src.get_unchecked(i) - mean) * inv_std * *weight.get_unchecked(i);
                }
                i += 1;
            }
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
pub(super) unsafe fn apply_rope_heads_avx2(
    buf: &mut [f32],
    heads: usize,
    t: usize,
    start_pos: usize,
    head_dim: usize,
    cos: &[f32],
    sin: &[f32],
) {
    use std::arch::x86_64::{
        _mm256_fmadd_ps, _mm256_fmsub_ps, _mm256_loadu_ps, _mm256_mul_ps, _mm256_storeu_ps,
    };
    let half = head_dim / 2;
    for h in 0..heads {
        let h_base = h * t * head_dim;
        for i in 0..t {
            let pos = start_pos + i;
            let row = &mut buf[h_base + i * head_dim..h_base + (i + 1) * head_dim];
            let c = &cos[pos * head_dim..(pos + 1) * head_dim];
            let s = &sin[pos * head_dim..(pos + 1) * head_dim];
            let mut j = 0usize;
            while j + 8 <= half {
                unsafe {
                    let x1 = _mm256_loadu_ps(row.as_ptr().add(j));
                    let x2 = _mm256_loadu_ps(row.as_ptr().add(j + half));
                    let c1 = _mm256_loadu_ps(c.as_ptr().add(j));
                    let s1 = _mm256_loadu_ps(s.as_ptr().add(j));
                    let c2 = _mm256_loadu_ps(c.as_ptr().add(j + half));
                    let s2 = _mm256_loadu_ps(s.as_ptr().add(j + half));
                    let y1 = _mm256_fmsub_ps(x1, c1, _mm256_mul_ps(x2, s1));
                    let y2 = _mm256_fmadd_ps(x2, c2, _mm256_mul_ps(x1, s2));
                    _mm256_storeu_ps(row.as_mut_ptr().add(j), y1);
                    _mm256_storeu_ps(row.as_mut_ptr().add(j + half), y2);
                }
                j += 8;
            }
            while j < half {
                unsafe {
                    let x1 = *row.get_unchecked(j);
                    let x2 = *row.get_unchecked(j + half);
                    *row.get_unchecked_mut(j) = x1 * *c.get_unchecked(j) - x2 * *s.get_unchecked(j);
                    *row.get_unchecked_mut(j + half) =
                        x2 * *c.get_unchecked(j + half) + x1 * *s.get_unchecked(j + half);
                }
                j += 1;
            }
        }
    }
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
pub(super) unsafe fn apply_rope_heads_neon(
    buf: &mut [f32],
    heads: usize,
    t: usize,
    start_pos: usize,
    head_dim: usize,
    cos: &[f32],
    sin: &[f32],
) {
    use std::arch::aarch64::{vfmaq_f32, vfmsq_f32, vld1q_f32, vmulq_f32, vst1q_f32};
    let half = head_dim / 2;
    for h in 0..heads {
        let h_base = h * t * head_dim;
        for i in 0..t {
            let pos = start_pos + i;
            let row = &mut buf[h_base + i * head_dim..h_base + (i + 1) * head_dim];
            let c = &cos[pos * head_dim..(pos + 1) * head_dim];
            let s = &sin[pos * head_dim..(pos + 1) * head_dim];
            let mut j = 0usize;
            while j + 4 <= half {
                unsafe {
                    let x1 = vld1q_f32(row.as_ptr().add(j));
                    let x2 = vld1q_f32(row.as_ptr().add(j + half));
                    let c1 = vld1q_f32(c.as_ptr().add(j));
                    let s1 = vld1q_f32(s.as_ptr().add(j));
                    let c2 = vld1q_f32(c.as_ptr().add(j + half));
                    let s2 = vld1q_f32(s.as_ptr().add(j + half));
                    let y1 = vfmsq_f32(vmulq_f32(x1, c1), x2, s1);
                    let y2 = vfmaq_f32(vmulq_f32(x2, c2), x1, s2);
                    vst1q_f32(row.as_mut_ptr().add(j), y1);
                    vst1q_f32(row.as_mut_ptr().add(j + half), y2);
                }
                j += 4;
            }
            while j < half {
                unsafe {
                    let x1 = *row.get_unchecked(j);
                    let x2 = *row.get_unchecked(j + half);
                    *row.get_unchecked_mut(j) = x1 * *c.get_unchecked(j) - x2 * *s.get_unchecked(j);
                    *row.get_unchecked_mut(j + half) =
                        x2 * *c.get_unchecked(j + half) + x1 * *s.get_unchecked(j + half);
                }
                j += 1;
            }
        }
    }
}

#[inline]
pub(super) fn mul_inplace(dst: &mut [f32], src: &[f32]) {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        unsafe { mul_inplace_avx2(dst, src) };
        return;
    }
    #[cfg(target_arch = "aarch64")]
    {
        unsafe { mul_inplace_neon(dst, src) };
        return;
    }
    #[cfg(not(target_arch = "aarch64"))]
    for (d, &s) in dst.iter_mut().zip(src) {
        *d *= s;
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn mul_inplace_avx2(dst: &mut [f32], src: &[f32]) {
    use std::arch::x86_64::{_mm256_loadu_ps, _mm256_mul_ps, _mm256_storeu_ps};
    let n = dst.len();
    let mut i = 0usize;
    while i + 16 <= n {
        unsafe {
            let a0 = _mm256_loadu_ps(dst.as_ptr().add(i));
            let b0 = _mm256_loadu_ps(src.as_ptr().add(i));
            let a1 = _mm256_loadu_ps(dst.as_ptr().add(i + 8));
            let b1 = _mm256_loadu_ps(src.as_ptr().add(i + 8));
            _mm256_storeu_ps(dst.as_mut_ptr().add(i), _mm256_mul_ps(a0, b0));
            _mm256_storeu_ps(dst.as_mut_ptr().add(i + 8), _mm256_mul_ps(a1, b1));
        }
        i += 16;
    }
    while i < n {
        unsafe { *dst.get_unchecked_mut(i) *= *src.get_unchecked(i) };
        i += 1;
    }
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn mul_inplace_neon(dst: &mut [f32], src: &[f32]) {
    use std::arch::aarch64::{vld1q_f32, vmulq_f32, vst1q_f32};
    let n = dst.len();
    let mut i = 0usize;
    while i + 8 <= n {
        unsafe {
            let a0 = vld1q_f32(dst.as_ptr().add(i));
            let b0 = vld1q_f32(src.as_ptr().add(i));
            let a1 = vld1q_f32(dst.as_ptr().add(i + 4));
            let b1 = vld1q_f32(src.as_ptr().add(i + 4));
            vst1q_f32(dst.as_mut_ptr().add(i), vmulq_f32(a0, b0));
            vst1q_f32(dst.as_mut_ptr().add(i + 4), vmulq_f32(a1, b1));
        }
        i += 8;
    }
    while i < n {
        unsafe { *dst.get_unchecked_mut(i) *= *src.get_unchecked(i) };
        i += 1;
    }
}

/// 对 `scores` 原地计算 `softmax(scores)`（输入已知最大值 `max_s`），结果直接归一化为概率权重。
#[inline]
pub(super) fn softmax_inplace(scores: &mut [f32], max_s: f32) {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
        unsafe { softmax_inplace_avx2(scores, max_s) };
        return;
    }
    let mut sum_exp = 0.0f32;
    for s in scores.iter_mut() {
        let e = super::ops::fast_exp_neg(*s - max_s);
        *s = e;
        sum_exp += e;
    }
    let inv_sum = 1.0 / sum_exp;
    for s in scores.iter_mut() {
        *s *= inv_sum;
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn softmax_inplace_avx2(scores: &mut [f32], max_s: f32) {
    use std::arch::x86_64::{
        _MM_FROUND_NO_EXC, _MM_FROUND_TO_NEAREST_INT, _mm256_add_epi32, _mm256_add_ps,
        _mm256_castsi256_ps, _mm256_cvtps_epi32, _mm256_fmadd_ps, _mm256_fnmadd_ps,
        _mm256_loadu_ps, _mm256_max_ps, _mm256_mul_ps, _mm256_round_ps, _mm256_set1_epi32,
        _mm256_set1_ps, _mm256_setzero_ps, _mm256_slli_epi32, _mm256_storeu_ps, _mm256_sub_ps,
    };
    let n = scores.len();
    let vmax = _mm256_set1_ps(max_s);
    let vmin_x = _mm256_set1_ps(-87.0);
    let log2e = _mm256_set1_ps(std::f32::consts::LOG2_E);
    let ln2_hi = _mm256_set1_ps(0.693_145_75);
    let ln2_lo = _mm256_set1_ps(1.428_606_8e-6);
    let one = _mm256_set1_ps(1.0);
    let c2 = _mm256_set1_ps(0.5);
    let c3 = _mm256_set1_ps(0.166_666_67);
    let c4 = _mm256_set1_ps(0.041_666_668);
    let c5 = _mm256_set1_ps(0.008_333_334);
    let c6 = _mm256_set1_ps(0.001_388_888_9);
    let bias127 = _mm256_set1_epi32(127);

    let mut sum_vec = _mm256_setzero_ps();
    let mut i = 0usize;
    while i + 8 <= n {
        unsafe {
            let x = _mm256_max_ps(
                _mm256_sub_ps(_mm256_loadu_ps(scores.as_ptr().add(i)), vmax),
                vmin_x,
            );
            let kf = _mm256_round_ps(
                _mm256_mul_ps(x, log2e),
                _MM_FROUND_TO_NEAREST_INT | _MM_FROUND_NO_EXC,
            );
            let r = _mm256_fnmadd_ps(kf, ln2_lo, _mm256_fnmadd_ps(kf, ln2_hi, x));
            let mut ep = _mm256_fmadd_ps(c6, r, c5);
            ep = _mm256_fmadd_ps(ep, r, c4);
            ep = _mm256_fmadd_ps(ep, r, c3);
            ep = _mm256_fmadd_ps(ep, r, c2);
            ep = _mm256_fmadd_ps(ep, r, one);
            ep = _mm256_fmadd_ps(ep, r, one);
            let ki = _mm256_add_epi32(_mm256_cvtps_epi32(kf), bias127);
            let pow2k = _mm256_castsi256_ps(_mm256_slli_epi32(ki, 23));
            let e = _mm256_mul_ps(ep, pow2k);
            _mm256_storeu_ps(scores.as_mut_ptr().add(i), e);
            sum_vec = _mm256_add_ps(sum_vec, e);
        }
        i += 8;
    }
    let mut sum_exp = hsum256_avx2(sum_vec);
    while i < n {
        unsafe {
            let e = super::ops::fast_exp_neg(*scores.get_unchecked(i) - max_s);
            *scores.get_unchecked_mut(i) = e;
            sum_exp += e;
        }
        i += 1;
    }
    let inv_sum = 1.0 / sum_exp;
    let vinv = _mm256_set1_ps(inv_sum);
    i = 0;
    while i + 8 <= n {
        unsafe {
            let v = _mm256_loadu_ps(scores.as_ptr().add(i));
            _mm256_storeu_ps(scores.as_mut_ptr().add(i), _mm256_mul_ps(v, vinv));
        }
        i += 8;
    }
    while i < n {
        unsafe { *scores.get_unchecked_mut(i) *= inv_sum };
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::super::ops::{apply_rope_heads, build_rope_table, fast_exp_neg, layer_norm_rows};
    use super::{mul_inplace, softmax_inplace};

    #[test]
    fn simd_layer_norm_rope_mul_and_softmax_match_scalar() {
        let t = 5;
        let d = 70;
        let x: Vec<f32> = (0..t * d)
            .map(|i| ((i % 37) as f32 - 18.0) * 0.13)
            .collect();
        let w: Vec<f32> = (0..d).map(|i| 0.5 + (i % 7) as f32 * 0.1).collect();
        let b: Vec<f32> = (0..d).map(|i| -0.2 + (i % 5) as f32 * 0.08).collect();
        let mut got = vec![0.0f32; t * d];
        layer_norm_rows(&x, t, d, &w, Some(&b), 1e-5, &mut got);

        for row in 0..t {
            let src = &x[row * d..(row + 1) * d];
            let mean = src.iter().sum::<f32>() / d as f32;
            let var = src.iter().map(|&v| (v - mean) * (v - mean)).sum::<f32>() / d as f32;
            let inv_std = 1.0 / (var + 1e-5).sqrt();
            for i in 0..d {
                let expected = (src[i] - mean) * inv_std * w[i] + b[i];
                assert!((got[row * d + i] - expected).abs() < 1e-5);
            }
        }

        let heads = 3;
        let head_dim = 20;
        let (cos, sin) = build_rope_table(16, head_dim, 10000.0);
        let mut got_rope: Vec<f32> = (0..heads * t * head_dim)
            .map(|i| ((i % 29) as f32 - 14.0) * 0.1)
            .collect();
        let mut ref_rope = got_rope.clone();
        apply_rope_heads(&mut got_rope, heads, t, 2, head_dim, &cos, &sin);
        let half = head_dim / 2;
        for h in 0..heads {
            for i in 0..t {
                let base = (h * t + i) * head_dim;
                let pos = 2 + i;
                for j in 0..half {
                    let x1 = ref_rope[base + j];
                    let x2 = ref_rope[base + j + half];
                    ref_rope[base + j] =
                        x1 * cos[pos * head_dim + j] - x2 * sin[pos * head_dim + j];
                    ref_rope[base + j + half] =
                        x2 * cos[pos * head_dim + j + half] + x1 * sin[pos * head_dim + j + half];
                }
            }
        }
        for (a, b) in got_rope.iter().zip(&ref_rope) {
            assert!((a - b).abs() < 1e-5);
        }

        let mut dst = vec![1.5f32; 37];
        let src: Vec<f32> = (0..37).map(|i| i as f32 * 0.25).collect();
        mul_inplace(&mut dst, &src);
        for (i, &v) in dst.iter().enumerate() {
            assert!((v - 1.5 * i as f32 * 0.25).abs() < 1e-6);
        }

        let mut s_simd: Vec<f32> = (0..35).map(|i| -(i as f32) * 0.3).collect();
        let mut s_ref = s_simd.clone();
        let max_s = 0.0f32;
        softmax_inplace(&mut s_simd, max_s);
        let sum: f32 = s_ref.iter().map(|&v| fast_exp_neg(v - max_s)).sum();
        for v in &mut s_ref {
            *v = fast_exp_neg(*v - max_s) / sum;
        }
        for (a, b) in s_simd.iter().zip(&s_ref) {
            assert!((a - b).abs() < 1e-5, "got={a} expected={b}");
        }
    }
}
