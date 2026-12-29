use std::path::Path;
use std::sync::OnceLock;

use fengling_format::{Container, Kind, Metadata};
use safetensors::SafeTensors;

use super::phonetics::{BeamConstraintState, InputConstraint, PhoneticIndex};
use super::vocab::{EOS, UNK};
use super::{CharLm, ModelConfig, Vocab, find_model, qjm};
use crate::NeuralError;
use crate::safetensors_io::{MmapedSafetensors, TensorSource};

/// 加载好的模型 + 字表：给「前文 + 候选」打分。
pub struct CharScorer {
    model: CharLm,
    vocab: Vocab,

    /// `.qjm` 的 `META`（名称 / 许可证 / 署名）；三件套目录没有。
    metadata: Option<Metadata>,

    /// 由引擎词库注入的单字读音倒排索引（用于端侧字音约束与 `head` 行剪枝）。
    phonetics: OnceLock<PhoneticIndex>,
}

impl CharScorer {
    /// 加载模型。`path` 是 `.qjm` 单文件、三件套目录（`model.safetensors` / `config.json` / `vocab.json`），
    /// 或装着其中之一的目录（按 [`find_model`] 挑）。
    pub fn load(path: &Path) -> Result<Self, NeuralError> {
        let source = if path.is_dir() {
            find_model(path).ok_or_else(|| NeuralError::NotFound(path.to_owned()))?
        } else {
            path.to_owned()
        };
        let scorer = if source.is_dir() {
            Self::load_directory(&source)?
        } else {
            Self::load_packed(&source)?
        };
        tracing::info!(
            source = %source.display(),
            name = scorer.metadata.as_ref().map(|m| m.name.as_str()).unwrap_or_default(),
            device = "cpu-q8",
            layers = scorer.model.config().n_layer,
            hidden = scorer.model.config().n_embd,
            vocab = scorer.vocab.len(),
            "神经语言模型已加载"
        );
        Ok(scorer)
    }

    /// 三件套目录：权重 mmap 直读量化。
    fn load_directory(dir: &Path) -> Result<Self, NeuralError> {
        let config_path = dir.join(qjm::CONFIG_FILE);
        let text = std::fs::read_to_string(&config_path).map_err(|source| NeuralError::Io {
            path: config_path.clone(),
            source,
        })?;
        let cfg = ModelConfig::from_json(&text, &config_path)?;
        let vocab = Vocab::load(&dir.join(qjm::VOCAB_FILE))?;
        // SAFETY：mmap 的权重文件在加载期间不改动
        let st = unsafe { MmapedSafetensors::new(&dir.join(qjm::WEIGHTS_FILE))? };
        Self::assemble(cfg, vocab, &st, None)
    }

    /// `.qjm`：容器 mmap 一次，三节各自切片；量化完成后容器即可释放。
    fn load_packed(path: &Path) -> Result<Self, NeuralError> {
        let container = Container::open(path, Kind::Model)?;
        let cfg = ModelConfig::from_json(&container.text(qjm::CONFIG_TAG)?, path)?;
        let vocab = Vocab::from_json(&container.text(qjm::VOCAB_TAG)?, path)?;
        let st = SafeTensors::deserialize(container.bytes(qjm::WEIGHTS_TAG)?)?;
        Self::assemble(cfg, vocab, &st, Some(container.metadata().clone()))
    }

    fn assemble(
        cfg: ModelConfig,
        vocab: Vocab,
        source: &impl TensorSource,
        metadata: Option<Metadata>,
    ) -> Result<Self, NeuralError> {
        if vocab.len() != cfg.vocab_size {
            return Err(NeuralError::Corrupt("vocab size differs from config"));
        }
        let model = CharLm::load_from(source, cfg)?;
        Ok(Self {
            model,
            vocab,
            metadata,
            phonetics: OnceLock::new(),
        })
    }

    /// 注入词库单字读音表以启用端侧轻量字音约束与 `head` 行剪枝（仅首次有效）。
    pub(super) fn set_phonetics(&self, readings: &[(char, Vec<String>)]) {
        if readings.is_empty() {
            return;
        }
        let _ = self
            .phonetics
            .set(PhoneticIndex::build(&self.vocab, readings));
    }

    pub(super) fn phonetics(&self) -> Option<&PhoneticIndex> {
        self.phonetics.get()
    }

    /// 加载好的模型本体：逐字生成一类的实验直接用它。
    pub fn model(&self) -> &CharLm {
        &self.model
    }

    /// `.qjm` 带的元数据（名称 / 许可证 / 署名 / 参数量）；三件套目录加载的没有。
    pub fn metadata(&self) -> Option<&Metadata> {
        self.metadata.as_ref()
    }

    pub fn vocab(&self) -> &Vocab {
        &self.vocab
    }

    /// 教师强制计算 `log P(候选 | 完整拼音)`，只累加候选字符，不计 EOS。
    /// 与字级重排使用相同的求和口径；超长输入报错，不截断用户拼音。
    pub fn score_p2c(&self, keys: &str, texts: &[&str]) -> Result<Vec<f64>, NeuralError> {
        self.score_p2c_with_context(keys, "", texts)
    }

    /// 用新版通变的前文条件与输入任务模式给给定候选打分；`include_eos` 为真时与束搜索分数同口径，
    /// 直接走 CPU Q8 前缀复用快路径（紧跟束搜索时零前缀开销）。
    pub fn score_p2c_with_mode(
        &self,
        keys: &str,
        context: &str,
        mode: fengling_core::sentence::GenerationMode,
        texts: &[&str],
        include_eos: bool,
    ) -> Result<Vec<f64>, NeuralError> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let tails: Vec<Vec<u32>> = texts.iter().map(|text| self.vocab.encode(text)).collect();
        let max_tail = tails.iter().map(Vec::len).max().unwrap_or(0);
        let cfg = self.model.config();
        let strict = cfg.input_spec.uses_context() || cfg.input_spec.input_modes;
        // 与 P2c::convert_with_mode 保持一致的 output_budget，最大化 LCP 前缀缓存命中
        let output_budget = if strict {
            32usize
                .min(keys.len().saturating_add(2))
                .max(max_tail + usize::from(include_eos))
                .max(1)
        } else {
            max_tail + usize::from(include_eos)
        };
        let prefix =
            super::p2c::p2c_prefix_with_mode(&self.vocab, cfg, keys, context, mode, output_budget)?;
        let tail_slices: Vec<&[u32]> = tails.iter().map(Vec::as_slice).collect();
        let per_tail_allowed = if include_eos
            && let Some(idx) = self.phonetics()
            && let Some(c) = InputConstraint::new(idx, keys, mode)
        {
            let mut forbidden = vec![0, UNK];
            if let Some(sep) = self.vocab.sep() {
                forbidden.push(sep);
            }
            for name in [
                "<ctx>",
                "<right>",
                "<input:full>",
                "<input:partial>",
                "<input:abbreviated>",
                "<input:typo>",
            ] {
                if let Some(id) = self.vocab.special(name) {
                    forbidden.push(id);
                }
            }
            let f_slice: &[u32] = if strict { &forbidden } else { &[] };
            let lists: Vec<_> = tails
                .iter()
                .map(|tail| {
                    let mut state = BeamConstraintState::initial();
                    let mut pos_lists = Vec::with_capacity(tail.len() + 1);
                    for (pos, &tok) in tail.iter().enumerate() {
                        let allowed = c.allowed_tokens(&state, f_slice, strict && pos == 0);
                        if !allowed.contains(&tok) {
                            return None;
                        }
                        pos_lists.push(allowed);
                        state = c.advance(&state, tok)?;
                    }
                    let eos_allowed = c.allowed_tokens(&state, f_slice, false);
                    if !eos_allowed.contains(&EOS) {
                        return None;
                    }
                    pos_lists.push(eos_allowed);
                    Some(pos_lists)
                })
                .collect();
            Some(lists)
        } else {
            None
        };
        Ok(self.model.score_fast_p2c(
            &prefix,
            &tail_slices,
            include_eos,
            per_tail_allowed.as_deref(),
        ))
    }

    /// 用新版通变的前文条件给给定候选打分。
    pub fn score_p2c_with_context(
        &self,
        keys: &str,
        context: &str,
        texts: &[&str],
    ) -> Result<Vec<f64>, NeuralError> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let tails: Vec<Vec<u32>> = texts.iter().map(|text| self.vocab.encode(text)).collect();
        let width = tails.iter().map(Vec::len).max().unwrap_or(0).max(1);
        let prefix =
            super::p2c::p2c_prefix(&self.vocab, self.model.config(), keys, context, width - 1)?;
        let tail_slices: Vec<&[u32]> = tails.iter().map(Vec::as_slice).collect();
        Ok(self
            .model
            .score_fast_p2c(&prefix, &tail_slices, false, None))
    }

    /// 每个候选接在 `context` 后面的 `log P(候选 | 前文)`，按字累加。
    /// 序列是 `<eos> + 前文 + 候选`；前文走 LCP 前缀缓存复用，超长时前文从左边截。
    pub fn score(&self, context: &str, texts: &[&str]) -> Result<Vec<f64>, NeuralError> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let limit = self.model.config().context;
        let full: Vec<u32> = std::iter::once(EOS)
            .chain(self.vocab.encode(context))
            .collect();
        // 候选最长不能超过上下文减一（还要留前文的最后一个 token）：再长的从开头截
        let tails: Vec<Vec<u32>> = texts
            .iter()
            .map(|text| {
                let mut ids = self.vocab.encode(text);
                if ids.len() > limit - 1 {
                    ids.drain(..ids.len() - (limit - 1));
                }
                ids
            })
            .collect();
        let longest = tails.iter().map(Vec::len).max().unwrap_or(0);
        let keep_prefix = limit.saturating_sub(longest.saturating_sub(1)).max(1);
        let prefix = &full[full.len().saturating_sub(keep_prefix)..];
        let tail_slices: Vec<&[u32]> = tails.iter().map(Vec::as_slice).collect();
        Ok(self.model.score_fast_p2c(prefix, &tail_slices, false, None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 随包知微模型的三件套；没有就跳过这些测试。
    fn export_dir() -> Option<std::path::PathBuf> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/models/hanzhang-zhiwei");
        dir.join(qjm::WEIGHTS_FILE).exists().then_some(dir)
    }

    /// 核对重复调用与不同前缀切换下的打分一致性与长度边界。
    #[test]
    fn p2c_cached_scores_match_full_forward() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/models/hanzhang-tongbian");
        if !dir.join(qjm::WEIGHTS_FILE).exists() {
            return;
        }
        let scorer = CharScorer::load(&dir).unwrap();
        for (keys, texts) in [
            ("jiekou", vec!["接口", "借口", "接", ""]),
            (
                "womenmingtiankaihui",
                vec!["我们明天开会", "我们明天", "我门明天开会"],
            ),
            ("jiekou", vec!["接口", "借口"]),
        ] {
            let cached = scorer.score_p2c(keys, &texts).unwrap();
            for (text, score) in texts.iter().zip(&cached) {
                let single = scorer.score_p2c(keys, &[*text]).unwrap()[0];
                assert!(
                    (single - score).abs() < 1e-4,
                    "{keys} {text}: {single} vs {score}"
                );
            }
        }
        assert!(scorer.score_p2c(&"a".repeat(128), &["字"]).is_err());
        assert!(scorer.score_p2c("a", &[]).unwrap().is_empty());
    }

    /// 与训练脚本 `score.py` 对拍：同一模型、同一序列，log 概率要一致（数值差在 CPU Q8 量化误差内）。
    #[test]
    fn matches_the_python_scorer() {
        let Some(dir) = export_dir() else {
            eprintln!("没有导出的模型，跳过");
            return;
        };
        let scorer = CharScorer::load_directory(&dir).unwrap();
        let scores = scorer
            .score("我今天想去", &["上海", "伤害", "吃饭"])
            .unwrap();
        assert!((scores[0] - -4.981).abs() < 0.08, "{scores:?}");
        assert!((scores[1] - -13.113).abs() < 0.08, "{scores:?}");
        assert!((scores[2] - -6.491).abs() < 0.08, "{scores:?}");
        // 单独算与批量算一致
        let alone = scorer.score("我今天想去", &["伤害"]).unwrap();
        assert!(
            (alone[0] - scores[1]).abs() < 1e-3,
            "{alone:?} vs {scores:?}"
        );
        // 前文超长时从左截，不报错
        let long: String = "很长的前文。".repeat(40);
        assert!(scorer.score(&long, &["上海"]).unwrap()[0] < 0.0);
        // 换过前文再换回来（缓存重算）结果不变；候选比上下文还长也不报错
        let again = scorer.score("我今天想去", &["上海"]).unwrap();
        assert!((again[0] - scores[0]).abs() < 1e-3, "{again:?}");
        let huge: String = "字".repeat(300);
        assert!(scorer.score("", &[huge.as_str()]).unwrap()[0] < 0.0);
    }

    /// 三件套打成 `.qjm` 再加载，分数与目录加载一致，元数据原样带回；目录里有 `.qjm` 时 `load(目录)` 挑的是它。
    #[test]
    fn packed_file_scores_like_the_directory() {
        let Some(dir) = export_dir() else {
            eprintln!("没有导出的模型，跳过");
            return;
        };
        let out_dir = std::env::temp_dir().join("fengling-neural-tests/packed");
        std::fs::create_dir_all(&out_dir).unwrap();
        let out = out_dir.join("model.qjm");
        let metadata = Metadata {
            name: "测试模型".to_owned(),
            license: "CC-BY-SA-4.0".to_owned(),
            ..Metadata::default()
        };
        let parameters = qjm::pack(&dir, &out, &metadata).unwrap();
        assert!(parameters > 1_000_000, "{parameters}");

        let packed = CharScorer::load(&out).unwrap();
        let meta = packed.metadata().unwrap();
        assert_eq!(meta.name, "测试模型");
        assert_eq!(meta.entries, parameters);
        let by_dir = CharScorer::load_directory(&dir).unwrap();
        let texts = ["上海", "伤害", "吃饭"];
        let a = packed.score("我今天想去", &texts).unwrap();
        let b = by_dir.score("我今天想去", &texts).unwrap();
        for (x, y) in a.iter().zip(&b) {
            assert!((x - y).abs() < 1e-4, "{a:?} vs {b:?}");
        }
        assert_eq!(find_model(&out_dir), Some(out.clone()));
        assert!(CharScorer::load(&out_dir).unwrap().metadata().is_some());

        // 别的 .qj 种类不认
        let error = CharScorer::load(&dir.join("../generated/dict.qj"))
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(
            error.contains("wrong data kind") || error.contains("io error"),
            "{error}"
        );
        let _ = std::fs::remove_dir_all(&out_dir);
    }
}

#[cfg(test)]
mod latency {
    use super::*;

    /// 延迟探针：前文 64 字 + 8 条约 8 字的候选，一次 batch。`cargo test --release -p fengling-neural -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn batch_latency() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/models/hanzhang-zhiwei");
        let scorer = CharScorer::load(&dir).unwrap();
        let context: String =
            "今天下午的会议讨论了输入法的排序问题，大家觉得整句转换还可以再准一些，".repeat(2);
        let context: String = context.chars().take(64).collect();
        let texts = [
            "我们明天再讨论一下",
            "我们明天在讨论一下",
            "我们名天再讨论一下",
            "我门明天再讨论一下",
            "我们明天再讨论以下",
            "我们明天再讨论一夏",
            "我们明天再讨论移下",
            "我们明天再讨论亦下",
        ];
        for (label, ctx, n) in [
            ("空前文 1 条", "", 1),
            ("空前文 8 条", "", 8),
            ("64 字前文 1 条", context.as_str(), 1),
            ("64 字前文 8 条", context.as_str(), 8),
        ] {
            let _ = scorer.score(ctx, &texts[..n]).unwrap();
            let start = std::time::Instant::now();
            for _ in 0..10 {
                let _ = scorer.score(ctx, &texts[..n]).unwrap();
            }
            println!(
                "{label}（前文已缓存）: {:.2} ms",
                start.elapsed().as_secs_f64() * 100.0
            );
            let start = std::time::Instant::now();
            for i in 0..10 {
                // 每次换一段前文，逼它重算缓存
                let fresh = format!("{ctx}{i}");
                let _ = scorer.score(&fresh, &texts[..n]).unwrap();
            }
            println!(
                "{label}（前文重算）: {:.2} ms",
                start.elapsed().as_secs_f64() * 100.0
            );
        }
    }
}
