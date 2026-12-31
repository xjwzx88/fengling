//! 配置热加载：空闲时看 `config.toml` 的 mtime，改了就重读并应用（与 macOS 壳对齐）。
//! 便宜的设置无条件重设；云联想 / 释义表按配置变化重建，附加词库也检查文件增删与更新。热加载状态在 [`ConfigReload`]。

mod state;

#[cfg(test)]
mod tests;

use fengling_render::ThemeLibrary;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use fengling_platform::Config;

pub(super) use self::state::ConfigReload;
pub use self::state::DataDirs;

/// 看配置文件 mtime 的最短间隔；工人循环空闲时按它等，重排的短节拍来得更勤时按这个节流。
pub(super) const CONFIG_POLL_INTERVAL: Duration = Duration::from_secs(1);

/// 检查更新的结果文件名，在用户数据目录下（见 `fengling-update::UpdateState`）。
const UPDATE_STATE_FILE: &str = "update.json";
use super::{Router, RouterConfig};

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
}

impl Router {
    /// 检查更新查到了要提示的新版本（开关关着、本地开发包都不算）。
    pub(super) fn update_available(&self) -> bool {
        self.reload.as_ref().is_some_and(|reload| {
            reload
                .updates
                .as_ref()
                .is_some_and(|updates| updates.available(&reload.update).is_some())
        })
    }

    /// `config.toml` 路径；没开热加载（测试）时为 `None`。
    pub(super) fn config_path(&self) -> Option<&Path> {
        self.reload
            .as_ref()
            .map(|reload| reload.config_path.as_path())
    }

    /// 开启热加载：记下路径与当前已应用的字典与更新配置，
    /// 以及启动用的那批数据目录。
    pub fn watch_config(
        &mut self,
        config: &Config,
        config_path: PathBuf,
        _root: PathBuf,
        dirs: DataDirs,
    ) {
        let last_mtime = mtime(&config_path);
        let phrases_mtime = mtime(&fengling_platform::phrases_path(&config_path));
        let blocked_mtime = mtime(&fengling_platform::blocked_words_path(&config_path));
        let dictionary_files = dirs.dict_snapshot();
        let updates = dirs.user.as_ref().map(|user| {
            fengling_update::Checker::new(
                user.cache().join(UPDATE_STATE_FILE),
                env!("CARGO_PKG_VERSION"),
            )
        });
        self.reload = Some(ConfigReload {
            config_path,
            last_check: Instant::now(),
            dirs,
            last_mtime,
            phrases_mtime,
            blocked_mtime,
            applied_dictionaries: config.dictionaries.clone(),
            dictionary_files,
            update: config.update.clone(),
            updates,
        });
    }

    /// 空闲时调；一秒内只真正看一次。配置文件或词库目录变了就重装；
    /// 解析失败保持原配置，mtime 照记（不每秒重试同一个坏文件）。
    pub fn poll_config_reload(&mut self) {
        let Some(reload) = &mut self.reload else {
            return;
        };
        if reload.last_check.elapsed() < CONFIG_POLL_INTERVAL {
            return;
        }
        reload.last_check = Instant::now();
        self.engine.refresh_learning();
        if let Some(updates) = &reload.updates {
            updates.poll(&reload.update);
        }
        // 用户 `dicts/` 目录文件增删或更新：与配置改动无关，下一拍就生效
        let files = reload.dirs.dict_snapshot();
        if files != reload.dictionary_files {
            // 配置损坏也继续使用上次有效的词库开关；文件变化不触发配置重试。
            self.engine
                .set_extra_dictionaries(reload.load_dictionaries());
            reload.dictionary_files = files;
        }
        // 用户主题文件改了：戳变了设置就不等，UI 线程重读主题当场换上（边改主题边看效果）
        if let Some(dir) = fengling_platform::dirs::themes_dir() {
            let stamp = ThemeLibrary::stamp(&dir);
            if stamp != self.config.themes_stamp {
                self.config.themes_stamp = stamp;
                self.config.refresh_candidate_skin();
                self.candidates.configure(self.config.render_settings());
            }
        }
        let Some(reload) = &mut self.reload else {
            return;
        };
        let config_changed = {
            let current = mtime(&reload.config_path);
            let changed = current != reload.last_mtime;
            reload.last_mtime = current;
            changed
        };
        let phrases_changed = {
            let current = mtime(&fengling_platform::phrases_path(&reload.config_path));
            let changed = current != reload.phrases_mtime;
            reload.phrases_mtime = current;
            changed
        };
        let blocked_changed = {
            let current = mtime(&fengling_platform::blocked_words_path(&reload.config_path));
            let changed = current != reload.blocked_mtime;
            reload.blocked_mtime = current;
            changed
        };
        let path = reload.config_path.clone();
        if blocked_changed {
            self.engine
                .set_blocked_words(fengling_platform::load_blocked_words(&path));
            tracing::info!("blocked words reloaded");
        }
        self.reload_model_if_files_changed();
        if !config_changed {
            if phrases_changed {
                let phrases = fengling_platform::load_phrases(&path);
                if let Err(error) = self.engine.set_custom_phrases(phrases) {
                    tracing::warn!(%error, "failed to reload custom phrases");
                } else {
                    tracing::info!("custom phrases reloaded");
                }
            }
            return;
        }
        match Config::load(&path) {
            Ok(config) => {
                self.apply_config(&config);
                tracing::info!("配置已热加载");
            }
            Err(error) => tracing::error!(%error, "配置热加载解析失败，保持原配置"),
        }
    }

    /// 应用新配置。学习语言变了换释义表（词汇等级表启动时已全装，不用换）。
    fn apply_config(&mut self, config: &Config) {
        crate::clipboard_process::sync(config.clipboard.enabled);
        self.engine.set_fuzzy(config.fuzzy.clone());
        self.engine.set_blocked_words(config.blocked_words.clone());
        // Windows 端此前漏装 custom_phrases（macOS 端 apply_config 有）；失败只记日志，保持原短语
        if let Err(error) = self
            .engine
            .set_custom_phrases(config.custom_phrases.clone())
        {
            tracing::warn!(%error, "自定义短语配置未应用，保持原短语");
        }
        // 拼音侧方案装配（全拼 / 双拼 / 自定义双拼）
        self.reload_schemes(config);
        self.engine.set_traditional(config.general.traditional());
        self.engine.set_learning(config.general.learning);
        self.engine
            .set_vocabulary_enabled(config.general.vocabulary);
        self.engine.set_mode_keys(config.shortcut.mode);
        self.engine.set_show_tones(config.general.show_tones);
        self.engine
            .set_u_mode_stroke_hint(config.general.u_mode_stroke_hint);
        self.engine
            .set_v_mode_clipboard_cb(config.general.v_mode_clipboard_cb);
        self.engine
            .set_calendar_shortcuts(config.general.calendar_shortcuts);
        self.engine
            .set_calendar_shortcuts_first(config.general.calendar_shortcuts_first);
        self.engine.set_chinese_first(config.general.chinese_first);
        self.engine
            .set_spelling_correction(config.general.spelling_correction);
        self.engine
            .set_misreading_correction(config.general.misreading_correction);
        self.engine
            .set_zero_initial_abbreviation(config.general.zero_initial_abbreviation);
        self.engine
            .set_emoji_limit(usize::from(config.general.emoji.get()));
        self.engine
            .set_kaomoji_limit(usize::from(config.general.kaomoji.get()));
        self.engine
            .set_symbol_limit(usize::from(config.general.symbols.get()));
        self.engine
            .set_english_in_chinese(config.general.english_in_chinese);
        self.engine
            .set_show_english_pronunciation(config.general.show_english_pronunciation);
        self.engine
            .set_english_max_in_chinese(config.general.english_max_in_chinese());
        self.engine
            .set_english_min_position(config.general.english_min_position());
        self.engine
            .set_shift_letter_compose(config.general.shift_letter.compose());
        self.engine.set_auto_space(config.general.auto_space);
        self.engine
            .set_half_width_symbols(&config.general.half_width_symbols);
        self.engine
            .set_half_width_period_after_digit(config.general.half_width_period_after_digit);
        self.engine.set_pair_punctuation(
            config.general.pair_punctuation,
            config.general.english_pair_punctuation,
        );
        self.engine
            .set_shuangpin_raw_preedit(config.general.shuangpin_raw_preedit);
        self.engine
            .set_shuangpin_raw_window(config.general.shuangpin_raw_window);
        self.engine
            .set_shuangpin_full_pinyin(config.general.shuangpin_full_pinyin);
        self.engine
            .set_shuangpin_abbreviation(config.general.shuangpin_abbreviation);
        self.engine
            .set_hold_selections(config.general.hold_selections);
        self.engine
            .set_context_memory(config.model.context_memory_seconds);
        let previous = self.config.render_settings();
        let next = RouterConfig::from(config);
        self.reload_mode(&next);
        let themes_stamp = self.config.themes_stamp;
        self.config = next;
        if !self.config.follow_ups && self.follow_up_active() {
            self.clear_follow_ups();
            self.hide_candidate_window();
        }
        self.config.themes_stamp = themes_stamp;
        // 两个展开开关都不生效了（排布切走 / 开关关掉）：展开着的矩阵收回去，等下一帧照单行画
        if !self.config.grid_keys() && !self.config.page_keys_expand() {
            self.collapse_grid();
        }
        let settings = self.config.render_settings();
        if settings != previous {
            self.candidates.configure(settings);
        }
        self.reconcile_status();
        self.apply_model_config(&config.model);

        let Some(reload) = &mut self.reload else {
            return;
        };
        reload.update = config.update.clone();
        if config.dictionaries != reload.applied_dictionaries {
            reload.applied_dictionaries = config.dictionaries.clone();
            self.engine
                .set_extra_dictionaries(reload.load_dictionaries());
            self.engine.set_base_words(config.dictionaries.base);
        }
    }
}

#[cfg(test)]
mod traditional_tests;
