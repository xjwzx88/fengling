use foldhash::HashMap;

use super::GeneratedEntry;
use super::mode_scores::ModeScores;
use crate::sentence::GenerationMode;

/// 神经分缓存：同一段前文下，按「用户按键 → (整句文本 → 神经分)」分桶缓存。
///
/// 一次查询里整句转换会跑好几遍（多切分比分、英文尾头段与整段、纠错变体……），同一段前文下
/// 不同 `keys` 必须共存，否则异步打分时后一次 `rescore_paths` 会把前一次的 `wanted` 与已回传的分数清掉，
/// 导致异步与同步候选列表不一致。前文一变整张表作废。
#[derive(Debug, Default)]
pub(crate) struct NeuralCache {
    /// 这些分数对应的前文。
    context: String,

    /// 按键 → (文本 → 神经分)。
    scores: HashMap<String, HashMap<String, f64>>,

    /// 当前缓存的 `(按键, 文本)` 总条数，超 [`MAX_ENTRIES`] 清空以限制内存。
    total_entries: usize,

    /// 还没有分、等着送去后台的 `(按键, 文本列表)`（同一按键下不重复）。
    wanted: Vec<(String, Vec<String>)>,

    /// 模型不经词图、直接按按键生成的整句（附 P2C log 概率分），连同生成时用的那段按键。
    ///
    /// 这段按键与打分用的 `keys` 不是一回事：打分的条件是某一批路径覆盖的那段（英文尾巴那条只覆盖头段），
    /// 生成的条件永远是整段作用域。所以自带一份键，不跟着 [`Self::ensure_context`] 作废。
    /// 新版通变还用光标前文与输入模式，所以缓存同时匹配三者。
    generated: Option<GeneratedEntry>,

    /// 还没生成、等着送去后台的那段按键与模式。
    generation_wanted: Option<(String, String, GenerationMode)>,

    /// 联合排序给词图整句补的同口径 P2C 分，条件跟着生成走，不跟着 [`Self::ensure_context`] 作废。
    mode_scores: ModeScores,
}

/// 缓存最多留多少条 `(按键, 文本)`：前文不变时一次组句里的候选也就几十条，超过说明有别的东西在刷。
const MAX_ENTRIES: usize = 1024;

impl NeuralCache {
    /// 换前文：前文变了整张清掉；同一前文下不同 `keys` 各自独立分桶、互不覆盖。
    pub fn ensure_context(&mut self, context: &str) {
        if self.context != context {
            self.context.clear();
            self.context.push_str(context);
            self.scores.clear();
            self.total_entries = 0;
            self.wanted.clear();
        }
        if self.total_entries > MAX_ENTRIES {
            self.scores.clear();
            self.total_entries = 0;
        }
    }

    pub fn context(&self) -> &str {
        &self.context
    }

    pub fn get(&self, keys: &str, text: &str) -> Option<f64> {
        self.scores.get(keys)?.get(text).copied()
    }

    pub fn insert(&mut self, keys: &str, text: &str, score: f64) {
        let bucket = self.scores.entry(keys.to_owned()).or_default();
        if bucket.insert(text.to_owned(), score).is_none() {
            self.total_entries += 1;
        }
    }

    /// 记下一条要分的 `(按键, 文本)`；已经有分或已经在等的不重复记。
    pub fn want(&mut self, keys: &str, text: &str) {
        if self.get(keys, text).is_some() {
            return;
        }
        if let Some((_, texts)) = self.wanted.iter_mut().find(|(k, _)| k == keys) {
            if !texts.iter().any(|w| w == text) {
                texts.push(text.to_owned());
            }
        } else {
            self.wanted.push((keys.to_owned(), vec![text.to_owned()]));
        }
    }

    pub fn has_wanted(&self) -> bool {
        !self.wanted.is_empty()
    }

    /// 取走等着送去后台的 `(按键, 文本列表)` 批次。
    pub fn take_wanted(&mut self) -> Vec<(String, Vec<String>)> {
        std::mem::take(&mut self.wanted)
    }

    /// 这段按键上生成好的带分整句；还没生成过返回 `None`。
    pub fn generated(
        &self,
        context: &str,
        keys: &str,
        mode: GenerationMode,
    ) -> Option<&[(String, f64)]> {
        self.generated
            .as_ref()
            .filter(|(before, cached, m, _)| before == context && cached == keys && *m == mode)
            .map(|(_, _, _, texts)| texts.as_slice())
    }

    pub fn insert_generated(
        &mut self,
        context: &str,
        keys: &str,
        mode: GenerationMode,
        texts: Vec<(String, f64)>,
    ) {
        if self
            .generation_wanted
            .as_ref()
            .is_some_and(|(before, wanted, m)| before == context && wanted == keys && *m == mode)
        {
            self.generation_wanted = None;
        }
        self.generated = Some((context.to_owned(), keys.to_owned(), mode, texts));
    }

    /// 记下要给这段按键生成；已经生成过的不重复记。
    pub fn want_generation(&mut self, context: &str, keys: &str, mode: GenerationMode) {
        if self.generated(context, keys, mode).is_none() {
            self.generation_wanted = Some((context.to_owned(), keys.to_owned(), mode));
        }
    }

    pub fn wanted_generation(&self) -> Option<&(String, String, GenerationMode)> {
        self.generation_wanted.as_ref()
    }

    /// 取走等着送去后台生成的按键。
    pub fn take_wanted_generation(&mut self) -> Option<(String, String, GenerationMode)> {
        self.generation_wanted.take()
    }

    pub fn mode_scores(&self) -> &ModeScores {
        &self.mode_scores
    }

    pub fn mode_scores_mut(&mut self) -> &mut ModeScores {
        &mut self.mode_scores
    }
}

#[cfg(test)]
mod tests {
    use super::NeuralCache;
    use crate::sentence::GenerationMode;

    #[test]
    fn late_generation_does_not_clear_request_for_new_context() {
        let mut cache = NeuralCache::default();
        cache.want_generation("新", "ni", GenerationMode::Full);
        cache.insert_generated(
            "旧",
            "ni",
            GenerationMode::Full,
            vec![("你".to_owned(), -1.0)],
        );
        assert!(cache.generated("新", "ni", GenerationMode::Full).is_none());
        assert_eq!(
            cache.take_wanted_generation(),
            Some(("新".to_owned(), "ni".to_owned(), GenerationMode::Full))
        );
    }
}
