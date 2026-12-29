//! 字级 decoder-only Transformer（[`CharLm`]）的纯 Rust Q8 SIMD 前向与前文缓存。

mod cpu_fast;
mod q8_matrix;
mod threads;

pub(crate) use cpu_fast::{BeamTopK, FastBeamSession};
#[cfg(feature = "zhiyi")]
pub(crate) use cpu_fast::{axpy_f32, dot_f32, gelu_erf_inplace};
#[cfg(feature = "zhiyi")]
pub(crate) use threads::install as run_in_pool;

use std::sync::{Arc, Mutex};

use super::ModelConfig;
use crate::NeuralError;
use crate::safetensors_io::{TensorSource, read_f32_tensor};

pub(crate) use q8_matrix::Q8Matrix;

/// 字级 decoder-only Transformer（纯 Rust Q8 SIMD 推理）。张量名见 `tools/lm-train/model.py`。
pub struct CharLm {
    fast: cpu_fast::CpuFastWeights,
}

impl CharLm {
    /// 从 safetensors 来源加载权重并直接量化为 Q8_0（词嵌入与输出层共享同一份 `Q8Matrix`）。
    pub(crate) fn load_from(
        source: &impl TensorSource,
        cfg: ModelConfig,
    ) -> Result<Self, NeuralError> {
        let c = cfg.n_embd;
        let tok_values = read_f32_tensor(source, "tok_emb.weight", &[cfg.vocab_size, c])?;
        let tok_matrix = Arc::new(
            Q8Matrix::quantize(&tok_values, cfg.vocab_size, c)
                .ok_or(NeuralError::Corrupt("n_embd must be a multiple of 32"))?,
        );
        drop(tok_values);

        let pos_emb = read_f32_tensor(source, "pos_emb.weight", &[cfg.context, c])?;
        let mut blocks = Vec::with_capacity(cfg.n_layer);
        for i in 0..cfg.n_layer {
            let p = format!("blocks.{i}");
            blocks.push(cpu_fast::CpuBlock {
                ln1: load_layer_norm(source, &format!("{p}.ln1"), c)?,
                qkv: load_linear(source, &format!("{p}.attn.qkv"), c, 3 * c)?,
                attn_proj: load_linear(source, &format!("{p}.attn.proj"), c, c)?,
                ln2: load_layer_norm(source, &format!("{p}.ln2"), c)?,
                fc: load_linear(source, &format!("{p}.mlp.fc"), c, 4 * c)?,
                mlp_proj: load_linear(source, &format!("{p}.mlp.proj"), 4 * c, c)?,
            });
        }
        let ln_f = load_layer_norm(source, "ln_f", c)?;

        Ok(Self {
            fast: cpu_fast::CpuFastWeights {
                tok_emb: tok_matrix.clone(),
                pos_emb,
                blocks,
                ln_f,
                head: tok_matrix,
                cfg,
                buffers: Mutex::new(None),
            },
        })
    }

    /// 在推理线程池内一次性跑完快路径束搜索回调。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run_fast_beam<R: Send>(
        &self,
        prefix: &[u32],
        max_beam: usize,
        max_steps: usize,
        first_allowed: Option<&[u32]>,
        forbidden: &[u32],
        block_eos_step0: bool,
        f: impl FnOnce(&mut FastBeamSession<'_>, BeamTopK) -> R + Send,
    ) -> R {
        let weights = &self.fast;
        threads::install(|| {
            let (mut session, first_top) = FastBeamSession::prefill(
                weights,
                prefix,
                max_beam,
                max_steps,
                max_beam,
                first_allowed,
                forbidden,
                block_eos_step0,
            );
            f(&mut session, first_top)
        })
    }

    /// 在推理线程池内复用快路径前缀缓存，计算每条候选序列的精确 log 概率（与束搜索同口径）。
    pub(crate) fn score_fast_p2c(
        &self,
        prefix: &[u32],
        tails: &[&[u32]],
        include_eos: bool,
        per_tail_allowed: Option<&[cpu_fast::TailAllowed]>,
    ) -> Vec<f64> {
        let weights = &self.fast;
        threads::install(|| {
            FastBeamSession::score_after_prefix(
                weights,
                prefix,
                tails,
                include_eos,
                per_tail_allowed,
            )
        })
    }

    pub fn config(&self) -> &ModelConfig {
        &self.fast.cfg
    }
}

fn load_layer_norm(
    source: &impl TensorSource,
    prefix: &str,
    dim: usize,
) -> Result<cpu_fast::CpuLayerNorm, NeuralError> {
    let gamma = read_f32_tensor(source, &format!("{prefix}.weight"), &[dim])?;
    let bias_name = format!("{prefix}.bias");
    let beta = if source.has_tensor(&bias_name) {
        read_f32_tensor(source, &bias_name, &[dim])?
    } else {
        vec![0.0; dim]
    };
    Ok(cpu_fast::CpuLayerNorm { gamma, beta })
}

fn load_linear(
    source: &impl TensorSource,
    prefix: &str,
    input: usize,
    output: usize,
) -> Result<cpu_fast::CpuLinear, NeuralError> {
    let values = read_f32_tensor(source, &format!("{prefix}.weight"), &[output, input])?;
    let matrix = Arc::new(Q8Matrix::quantize(&values, output, input).ok_or(
        NeuralError::Corrupt("linear input dim must be multiple of 32"),
    )?);
    let bias_name = format!("{prefix}.bias");
    let bias = if source.has_tensor(&bias_name) {
        Some(read_f32_tensor(source, &bias_name, &[output])?)
    } else {
        None
    };
    Ok(cpu_fast::CpuLinear { matrix, bias })
}
