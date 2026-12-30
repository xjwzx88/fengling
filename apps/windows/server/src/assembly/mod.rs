//! 装配 Engine：Server 里唯一知道具体 Translator / Learner 类型的地方，装的东西与 macOS 的 `host::init` 一致。

mod language_model;
mod spec;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use fengling_core::{EmojiTable, Engine};
use fengling_dictionary::{Dictionary, WordList};
use fengling_learning::{FrequencyLearner, InputLog, PanelUsage};
use fengling_platform::{UserDirs, extra_dictionaries};

use crate::error::ServerError;

pub use self::language_model::LanguageModelFiles;
pub use self::spec::AssemblySpec;

/// 旧版随知意下载的外部三元模型目录名：随包已内置含章·章句三元模型，启动时清理残留。
const LEGACY_ZHIYI_NGRAM_DIR: &str = "zhiyi-ngram";

pub fn assemble(spec: &AssemblySpec) -> Result<Engine, ServerError> {
    let started = Instant::now();
    let dictionary = Dictionary::from_path(&spec.dict)?;
    let learner = match &spec.user {
        Some(user) => load_learner(&user.learning()),
        None => FrequencyLearner::default(),
    };
    tracing::info!(
        entries = dictionary.len(),
        learned = learner.len(),
        dictionary_ms = started.elapsed().as_millis(),
        "dictionary and learning data loaded"
    );
    let mut engine = Engine::new(dictionary).with_learner(Box::new(learner));
    if let Some(user) = &spec.user {
        let records = user.records();
        engine = engine.with_panel_history(Box::new(PanelUsage::open(&records)));
        if spec.input_log {
            let path = user.input_log();
            tracing::info!(path = %path.display(), "input log enabled");
            engine = engine.with_input_logger(Box::new(InputLog::open(path)));
        }
    }
    let custom_dicts = spec.user.as_ref().map(UserDirs::custom_dicts);
    let downloaded_dicts = spec.user.as_ref().map(UserDirs::downloaded_dicts);
    let custom_dirs: Vec<&Path> = custom_dicts.iter().map(PathBuf::as_path).collect();
    let download_dirs: Vec<&Path> = downloaded_dicts.iter().map(PathBuf::as_path).collect();
    engine.set_extra_dictionaries(extra_dictionaries::load(
        spec.bundled_dicts_dir.as_deref(),
        &custom_dirs,
        &download_dirs,
        &spec.dictionaries,
    ));
    // 随包年号表（qingjian-dicts official/reigns）：启动时读一次，不热加载
    if let Some(path) = &spec.bundled_reigns {
        engine.load_reigns(path);
    }
    // 随包常见错音纠错表：启动时读一次，不热加载
    if let Some(path) = &spec.bundled_misreadings {
        engine.load_misreadings(path);
    }
    if let Some(dir) = &spec.bundled_chars_dir {
        engine.set_char_tables(dir);
    }
    engine.set_blocked_words(spec.blocked_words.clone());
    engine.set_base_words(spec.dictionaries.base);
    if let Some(path) = &spec.english {
        match WordList::from_path(path) {
            Ok(words) => {
                tracing::info!(words = words.len(), "english word list loaded");
                engine = engine.with_english(words);
            }
            Err(error) => {
                tracing::error!(%error, path = %path.display(), "english word list failed to load, continuing without it");
            }
        }
    }
    if let Some(table) = load_emoji(&spec.emoji) {
        tracing::info!(words = table.len(), "emoji table loaded");
        engine = engine.with_emoji(table);
    }
    if let Some(files) = &spec.language_model {
        let started = Instant::now();
        match files.load() {
            Ok(model) => {
                let meta = model.metadata();
                tracing::info!(
                    name = meta.map_or("raw", |m| m.name.as_str()),
                    version = meta.map_or("raw", |m| m.version.as_str()),
                    load_ms = started.elapsed().as_millis(),
                    "trigram language model loaded"
                );
                engine.set_phrase_model(Some(Arc::clone(&model) as _));
                engine = engine.with_language_model(Box::new(model));
                if let Some(user) = &spec.user {
                    cleanup_legacy_zhiyi_ngram(&user.models());
                }
            }
            Err(error) => {
                tracing::error!(%error, "trigram language model failed to load, continuing without it");
            }
        }
    }
    Ok(engine)
}

/// 随包已切换为含章·章句三元模型，清理旧版本遗留在 `downloads\models\zhiyi-ngram\` 下的外部 `zh.ngram` 及缓存。
fn cleanup_legacy_zhiyi_ngram(models: &Path) {
    let dir = models.join(LEGACY_ZHIYI_NGRAM_DIR);
    if !dir.exists() {
        return;
    }
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => tracing::info!(path = %dir.display(), "removed legacy zhiyi-ngram directory"),
        Err(error) => {
            tracing::warn!(path = %dir.display(), %error, "failed to remove legacy zhiyi-ngram directory");
        }
    }
}

/// 读不了就退回只在内存里学，不拿空表覆盖用户文件。
fn load_learner(dir: &Path) -> FrequencyLearner {
    let path = dir.join("user.tsv");
    match FrequencyLearner::from_path(&path) {
        Ok(learner) => learner,
        Err(error) => {
            tracing::error!(path = %path.display(), %error, "学习数据读取失败，本次只在内存里学习");
            FrequencyLearner::default()
        }
    }
}

/// 几张 emoji 表合成一张；坏的跳过。
fn load_emoji(paths: &[std::path::PathBuf]) -> Option<EmojiTable> {
    let mut merged: Option<EmojiTable> = None;
    for path in paths {
        match EmojiTable::from_path(path) {
            Ok(table) => match &mut merged {
                Some(all) => all.merge(table),
                None => merged = Some(table),
            },
            Err(error) => tracing::warn!(%error, path = %path.display(), "emoji 表加载失败，跳过"),
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_legacy_zhiyi_ngram_removes_stale_directory() {
        let root = std::env::temp_dir().join(format!(
            "fengling-legacy-zhiyi-ngram-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let legacy = root.join(LEGACY_ZHIYI_NGRAM_DIR);
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("zh.ngram"), b"stale").unwrap();
        std::fs::write(legacy.join("zh.words.qj"), b"cache").unwrap();

        cleanup_legacy_zhiyi_ngram(&root);
        assert!(!legacy.exists());
        // 不存在时再次调用安全返回
        cleanup_legacy_zhiyi_ngram(&root);
        let _ = std::fs::remove_dir_all(&root);
    }
}
