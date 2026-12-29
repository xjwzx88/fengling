//! 用户词库读音核对与清理：检测已学进个人词库的错读音词（如 `我的 wo di`、`我的哦 wo di e`），
//! 供偏好设置「按读音核对用户词」或批处理脚本预览并一键清理。

use fengling_dictionary::canonical_syllable;
use foldhash::{HashMap, HashMapExt};

use super::Learner;
use crate::{Engine, sentence};

/// 用户词读音异常的原因分类。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadingMismatchKind {
    /// 词条本身已存在于主/附加词库，但用户词库记录的读音不在词库规范读音中（如 `我的` 记成 `wo di`）。
    ConflictsWithDictionary {
        /// 主/附加词库收录的规范读音列表（空格分隔）。
        expected: Vec<String>,
    },
    /// 纯汉字词条的字数与存储音节数不一致。
    SyllableCountMismatch {
        char_count: usize,
        syllable_count: usize,
    },
    /// 存在单字读音与主词库单字读音表完全不匹配的位置（不含多音字合法读音，也不对生僻未收录字误报）。
    InvalidCharReading {
        /// 不匹配的 `(汉字, 用户词记录的音节)` 列表。
        mismatches: Vec<(char, String)>,
    },
}

/// 一条存在读音异常的用户词记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserWordReadingIssue {
    /// 词条文本。
    pub text: String,
    /// 用户词库中记录的空格分隔拼音。
    pub stored_pinyin: String,
    /// 异常原因。
    pub kind: ReadingMismatchKind,
}

impl Engine {
    /// 核对用户词库中所有词条的读音，返回与主/附加词库规范读音冲突或单字读音不合法的条目列表（只读预览）。
    pub fn audit_user_word_readings(&self) -> Vec<UserWordReadingIssue> {
        let Some(user_dict) = self.learner.user_words() else {
            return Vec::new();
        };

        // 1. 收集主词库与附加词库的单字读音表与整词规范读音表（归一化到 canonical_syllable）
        let mut char_readings: HashMap<char, Vec<String>> = HashMap::with_capacity(8192);
        let mut word_readings: HashMap<String, Vec<String>> = HashMap::new();
        for dict in std::iter::once(&self.dictionary).chain(&self.extra_dictionaries) {
            for hit in dict.entries() {
                let norm: Vec<&str> = hit.syllables().map(canonical_syllable).collect();
                if norm.is_empty() {
                    continue;
                }
                let joined = norm.join(" ");
                let mut chars = hit.text.chars();
                if let (Some(ch), None) = (chars.next(), chars.next())
                    && sentence::is_han(ch)
                    && norm.len() == 1
                {
                    let entry = char_readings.entry(ch).or_default();
                    if !entry.iter().any(|s| s == norm[0]) {
                        entry.push(norm[0].to_owned());
                    }
                } else if hit.text.chars().all(sentence::is_han) {
                    let entry = word_readings.entry(hit.text.to_owned()).or_default();
                    if !entry.iter().any(|s| s == &joined) {
                        entry.push(joined);
                    }
                }
            }
        }

        let mut issues = Vec::new();
        for hit in user_dict.entries() {
            // 只核对纯汉字词条，跳过中英混杂词或自定义符号词
            if hit.text.is_empty() || !hit.text.chars().all(sentence::is_han) {
                continue;
            }
            let stored_norm: Vec<&str> = hit.syllables().map(canonical_syllable).collect();
            let stored_pinyin = stored_norm.join(" ");
            let char_count = hit.text.chars().count();

            if char_count != stored_norm.len() {
                issues.push(UserWordReadingIssue {
                    text: hit.text.to_owned(),
                    stored_pinyin,
                    kind: ReadingMismatchKind::SyllableCountMismatch {
                        char_count,
                        syllable_count: stored_norm.len(),
                    },
                });
                continue;
            }

            if let Some(expected) = word_readings.get(hit.text) {
                if !expected.iter().any(|e| e == &stored_pinyin) {
                    issues.push(UserWordReadingIssue {
                        text: hit.text.to_owned(),
                        stored_pinyin,
                        kind: ReadingMismatchKind::ConflictsWithDictionary {
                            expected: expected.clone(),
                        },
                    });
                }
                continue;
            }

            let mut mismatches = Vec::new();
            for (ch, &syl) in hit.text.chars().zip(&stored_norm) {
                if let Some(valid) = char_readings.get(&ch)
                    && !valid.iter().any(|v| v == syl)
                {
                    mismatches.push((ch, syl.to_owned()));
                }
            }
            if !mismatches.is_empty() {
                issues.push(UserWordReadingIssue {
                    text: hit.text.to_owned(),
                    stored_pinyin,
                    kind: ReadingMismatchKind::InvalidCharReading { mismatches },
                });
            }
        }

        issues.sort_by(|a, b| {
            a.text
                .cmp(&b.text)
                .then_with(|| a.stored_pinyin.cmp(&b.stored_pinyin))
        });
        issues
    }

    /// 清理所有读音异常的用户词条（调用 [`Self::audit_user_word_readings`] 并逐条遗忘），返回已清理条目。
    pub fn prune_mislearned_user_words(&mut self) -> Vec<UserWordReadingIssue> {
        let issues = self.audit_user_word_readings();
        if issues.is_empty() {
            return issues;
        }
        let mut cleaned = Vec::with_capacity(issues.len());
        for issue in issues {
            let forgotten = self.learner.forget(&issue.text);
            if !forgotten.is_nothing() {
                cleaned.push(issue);
            }
        }
        if !cleaned.is_empty() {
            self.forget_span_cache();
            *self.correction_cache.borrow_mut() = None;
        }
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use fengling_dictionary::Dictionary;

    use super::{ReadingMismatchKind, UserWordReadingIssue};
    use crate::Engine;
    use crate::engine::{Forgotten, Learner};

    struct TestLearner {
        user_dict: Dictionary,
    }

    impl Learner for TestLearner {
        fn record(&mut self, _candidate: &crate::Candidate) {}

        fn weight(&self, _text: &str) -> u32 {
            0
        }

        fn user_words(&self) -> Option<&Dictionary> {
            Some(&self.user_dict)
        }

        fn forget(&mut self, text: &str) -> Forgotten {
            let before = self.user_dict.entries().count();
            let remaining: String = self
                .user_dict
                .entries()
                .filter(|e| e.text != text)
                .map(|e| {
                    format!(
                        "{}\t{}\t{}\n",
                        e.text,
                        e.syllables().collect::<Vec<_>>().join(" "),
                        e.frequency
                    )
                })
                .collect();
            self.user_dict = Dictionary::parse(&remaining).unwrap_or_default();
            let removed = self.user_dict.entries().count() < before;
            Forgotten {
                user_word: removed,
                ..Forgotten::default()
            }
        }
    }

    #[test]
    fn audits_and_prunes_mislearned_readings_without_false_positives() {
        let primary = Dictionary::parse(
            "我\two\t1000\n的\tde\t1000\n的\tdi\t100\n哦\to\t500\n好\thao\t1000\n你\tni\t1000\n我的\two de\t900\n",
        )
        .unwrap();
        let user = Dictionary::parse("我的\two di\t5\n你好\tni huo\t3\n我好\two hao\t4\n").unwrap();
        let mut engine =
            Engine::new(primary).with_learner(Box::new(TestLearner { user_dict: user }));

        let issues: Vec<UserWordReadingIssue> = engine.audit_user_word_readings();
        assert_eq!(issues.len(), 2, "expected 2 issues, got: {issues:?}");
        assert_eq!(issues[0].text, "你好");
        assert!(matches!(
            issues[0].kind,
            ReadingMismatchKind::InvalidCharReading { .. }
        ));
        assert_eq!(issues[1].text, "我的");
        assert_eq!(issues[1].stored_pinyin, "wo di");
        assert!(matches!(
            issues[1].kind,
            ReadingMismatchKind::ConflictsWithDictionary { .. }
        ));

        let cleaned = engine.prune_mislearned_user_words();
        assert_eq!(cleaned.len(), 2);
        assert!(engine.audit_user_word_readings().is_empty());
    }
}
