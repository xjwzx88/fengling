//! 整句束搜索：每步只许写读得出接下来那几个音节的词元，全部音节写完才许结尾。

use std::collections::HashMap;

use candle_core::safetensors::MmapedSafetensors;

use super::super::ops::{MmapTable, fast_exp_neg};
use super::vocab::AllowedChars;
use super::{DecoderCpu, DecoderScratch, MemoryKv};
use crate::NeuralError;

/// 写完至少两句后，没写完的落后最好那句这么多（nat）就不再往下写。
/// 留得比最终要的宽：后面还有选词模型重排，次优的几句也要给它看。
const DONE_PRUNE_GAP: f64 = 9.0;

/// 没写完的落后当前最好的这么多（nat）就剪掉，少算几行。
const OPEN_PRUNE_GAP: f64 = 10.0;

/// 归一化时跳过落后最大值这么多的项：`exp(-24)` 加起来到不了 `1e-6`。
const SOFTMAX_EXP_CUTOFF: f32 = -24.0;

struct Beam {
    score: f64,

    /// 写了的词元，`ComposeVocab::tokens` 的下标。
    tokens: Vec<u32>,

    /// 写完了几个音节。
    written: usize,

    /// 上一步里接的那条。
    parent: usize,
}

impl DecoderCpu {
    /// 给 `slot_units` 这串音节写整句，返回最多 `k` 条 `(文本, log 概率)`，最好的在前。
    /// `slot_states` 是每个音节加结尾在编码器里的状态（[`Self::project_slots`]）。
    #[allow(clippy::too_many_arguments)]
    pub fn compose(
        &self,
        st: &MmapedSafetensors,
        tok_emb: &MmapTable,
        mem_kv: &MemoryKv,
        slot_states: &[f32],
        slot_units: &[u32],
        k: usize,
        beam_width: usize,
        scratch: &mut DecoderScratch,
    ) -> Result<Vec<(String, f64)>, NeuralError> {
        let allowed: Vec<AllowedChars> =
            slot_units.iter().map(|&u| self.vocab.allowed(u)).collect();
        if k == 0 || beam_width == 0 || allowed.iter().any(|a| a.list.is_empty()) {
            return Ok(Vec::new());
        }
        scratch.reset_kv(
            self.layers.len(),
            beam_width,
            self.heads,
            self.max_steps,
            self.head_dim,
        );

        let slots = slot_units.len();
        let columns = self.vocab.tokens.len();
        let mut beams = vec![Beam {
            score: 0.0,
            tokens: Vec::new(),
            written: 0,
            parent: 0,
        }];
        // 同一句能切成不同的词元写出来，概率加在一起
        let mut done: HashMap<String, f64> = HashMap::new();
        let mut best_done = f64::NEG_INFINITY;
        let mut prev: Vec<u32> = Vec::with_capacity(beam_width);
        let mut parents: Vec<usize> = Vec::with_capacity(beam_width);
        let mut next_slots: Vec<usize> = Vec::with_capacity(beam_width);
        let mut cont_buf: Vec<(u32, f64)> = Vec::new();

        for step in 0..self.max_steps {
            if beams.is_empty() {
                break;
            }
            prev.clear();
            parents.clear();
            next_slots.clear();
            for b in &beams {
                prev.push(
                    b.tokens
                        .last()
                        .map_or(0, |&t| self.vocab.tokens[t as usize].id),
                );
                parents.push(b.parent);
                next_slots.push(b.written);
            }
            self.step(
                st,
                tok_emb,
                mem_kv,
                step,
                &prev,
                &parents,
                slot_states,
                &next_slots,
                scratch,
            )?;

            let mut open: Vec<Beam> = Vec::with_capacity(beams.len() * beam_width);
            for (index, beam) in beams.iter().enumerate() {
                let row = &scratch.logits[index * columns..(index + 1) * columns];
                let log_z = log_sum_exp(row);
                if beam.written == slots {
                    let text: String = beam
                        .tokens
                        .iter()
                        .map(|&t| self.vocab.tokens[t as usize].text.as_str())
                        .collect();
                    let score = beam.score + f64::from(row[self.vocab.end]) - log_z;
                    let total = done
                        .entry(text)
                        .and_modify(|old| *old = log_add_exp(*old, score))
                        .or_insert(score);
                    best_done = best_done.max(*total);
                    continue;
                }
                self.continuations_into(
                    &allowed[beam.written..],
                    row,
                    log_z,
                    beam_width,
                    &mut cont_buf,
                );
                open.extend(cont_buf.iter().copied().map(|(token, log_p)| {
                    let mut tokens = beam.tokens.clone();
                    tokens.push(token);
                    Beam {
                        score: beam.score + log_p,
                        tokens,
                        written: beam.written + self.vocab.tokens[token as usize].chars.len(),
                        parent: index,
                    }
                }));
            }

            open.sort_by(|a, b| b.score.total_cmp(&a.score));
            open.truncate(beam_width);
            if let Some(best_open) = open.first().map(|b| b.score) {
                let mut floor = best_open - OPEN_PRUNE_GAP;
                if done.len() >= 2 {
                    floor = floor.max(best_done - DONE_PRUNE_GAP);
                }
                open.retain(|b| b.score >= floor);
            }
            // 已经有 k 句，没写完的再往下只会更低
            if done.len() >= k {
                let mut scores: Vec<f64> = done.values().copied().collect();
                scores.sort_by(|a, b| b.total_cmp(a));
                if open.first().is_none_or(|b| b.score < scores[k - 1]) {
                    break;
                }
            }
            beams = open;
        }

        let mut out: Vec<(String, f64)> = done.into_iter().collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        out.truncate(k);
        Ok(out)
    }

    /// 剩下的音节 `allowed` 能接哪些词元及其 log 概率，仅保留前 `limit` 条写入复用缓冲，最可能的在前。
    fn continuations_into(
        &self,
        allowed: &[AllowedChars],
        row: &[f32],
        log_z: f64,
        limit: usize,
        found: &mut Vec<(u32, f64)>,
    ) {
        found.clear();
        for &first in &allowed[0].list {
            for &token in &self.vocab.by_first_char[first as usize] {
                let chars = &self.vocab.tokens[token as usize].chars;
                // 首字已由 `by_first_char[first]` 保证合法，仅校验后续字符
                let fits = chars.len() <= allowed.len()
                    && chars[1..]
                        .iter()
                        .zip(&allowed[1..])
                        .all(|(&c, slot)| slot.mask[c as usize]);
                if fits {
                    found.push((token, f64::from(row[token as usize]) - log_z));
                }
            }
        }
        let cmp = |a: &(u32, f64), b: &(u32, f64)| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0));
        if found.len() > limit && limit > 0 {
            found.select_nth_unstable_by(limit, cmp);
            found.truncate(limit);
        }
        found.sort_by(cmp);
    }
}

fn log_sum_exp(row: &[f32]) -> f64 {
    let max = slice_max_f32(row);
    let sum: f32 = row
        .iter()
        .map(|&v| v - max)
        .filter(|&d| d > SOFTMAX_EXP_CUTOFF)
        .map(fast_exp_neg)
        .sum();
    f64::from(max) + f64::from(sum).ln()
}

#[inline]
fn slice_max_f32(row: &[f32]) -> f32 {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        // SAFETY: 已检测 AVX2
        return unsafe { slice_max_f32_avx2(row) };
    }
    row.iter().copied().fold(f32::NEG_INFINITY, f32::max)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn slice_max_f32_avx2(row: &[f32]) -> f32 {
    use std::arch::x86_64::{_mm256_loadu_ps, _mm256_max_ps, _mm256_set1_ps, _mm256_storeu_ps};
    let n = row.len();
    let mut m0 = _mm256_set1_ps(f32::NEG_INFINITY);
    let mut m1 = _mm256_set1_ps(f32::NEG_INFINITY);
    let mut i = 0;
    while i + 16 <= n {
        // SAFETY: i + 16 <= n
        unsafe {
            m0 = _mm256_max_ps(m0, _mm256_loadu_ps(row.as_ptr().add(i)));
            m1 = _mm256_max_ps(m1, _mm256_loadu_ps(row.as_ptr().add(i + 8)));
        }
        i += 16;
    }
    let m = _mm256_max_ps(m0, m1);
    let mut lanes = [0.0f32; 8];
    // SAFETY: lanes 有 8 个 f32
    unsafe { _mm256_storeu_ps(lanes.as_mut_ptr(), m) };
    let mut best = lanes.into_iter().fold(f32::NEG_INFINITY, f32::max);
    while i < n {
        // SAFETY: i < n
        best = best.max(unsafe { *row.get_unchecked(i) });
        i += 1;
    }
    best
}

fn log_add_exp(a: f64, b: f64) -> f64 {
    let max = a.max(b);
    max + ((a - max).exp() + (b - max).exp()).ln()
}
