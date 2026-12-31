//! 移动端纯 Rust SIMD 本地神经重排管理（无 ONNX 依赖）。
//!
//! 缺省开启；若本机未下载任何纯 Rust 模型（知意 safetensors 或含章 `.qjm` / 三件套），
//! 自动缓存未命中状态并回退至词库 + 语言模型统计，零后台定时器唤醒、零报错。

use std::path::Path;

use fengling_core::Engine;

/// 移动端本地神经模型加载与异步重排状态。
#[cfg(feature = "neural")]
pub struct LocalModelState {
    enabled: bool,
    searched: bool,
    loader: Option<ModelLoader>,
    wanted_since: Option<std::time::Instant>,
    polling_since: Option<std::time::Instant>,
    follow_up: bool,
}

#[cfg(feature = "neural")]
enum ModelFiles {
    Zhiyi(std::path::PathBuf),
    Sentence(std::path::PathBuf),
}

#[cfg(feature = "neural")]
enum LoadedModel {
    Choice(std::sync::Arc<dyn fengling_core::ChoiceModel>),
    Sentence(Box<dyn fengling_core::sentence::SentenceScorer>),
}

#[cfg(feature = "neural")]
struct ModelLoader {
    result: std::sync::mpsc::Receiver<Result<LoadedModel, fengling_neural::NeuralError>>,
}

#[cfg(feature = "neural")]
impl ModelLoader {
    fn spawn(files: ModelFiles) -> Option<Self> {
        let (tx, result) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("fengling-mobile-model".to_owned())
            .spawn(move || {
                let started = std::time::Instant::now();
                let loaded = match &files {
                    ModelFiles::Zhiyi(dir) => load_zhiyi_safetensors(dir),
                    ModelFiles::Sentence(path) => load_sentence(path),
                };
                if let Ok((_, kind)) = &loaded {
                    let path = match &files {
                        ModelFiles::Zhiyi(dir) => dir,
                        ModelFiles::Sentence(path) => path,
                    };
                    tracing::info!(
                        path = %path.display(),
                        kind,
                        total_ms = started.elapsed().as_millis(),
                        "mobile local neural model loaded and warmed up"
                    );
                }
                let _ = tx.send(loaded.map(|(model, _)| model));
            });
        match spawned {
            Ok(_) => Some(Self { result }),
            Err(error) => {
                tracing::warn!(%error, "failed to spawn mobile neural model loader thread");
                None
            }
        }
    }
}

#[cfg(feature = "neural")]
fn load_zhiyi_safetensors(
    dir: &Path,
) -> Result<(LoadedModel, &'static str), fengling_neural::NeuralError> {
    let scorer = fengling_neural::zhiyi::ChoiceScorer::load(dir)?;
    let typed = scorer.letter_units("ni");
    scorer.score("", &typed, &["ni", "nin"])?;
    Ok((LoadedModel::Choice(std::sync::Arc::new(scorer)), "zhiyi"))
}

#[cfg(feature = "neural")]
fn load_sentence(path: &Path) -> Result<(LoadedModel, &'static str), fengling_neural::NeuralError> {
    let scorer = fengling_neural::CharScorer::load(path)?;
    if scorer.vocab().sep().is_some() {
        let p2c = fengling_neural::P2cScorer::new(scorer).expect("P2C vocab checked above");
        p2c.0.score_p2c("ni", &["你"])?;
        Ok((LoadedModel::Sentence(Box::new(p2c)), "hanzhang-tongbian"))
    } else {
        scorer.score("", &["的"])?;
        Ok((LoadedModel::Sentence(Box::new(scorer)), "hanzhang"))
    }
}

#[cfg(feature = "neural")]
fn resolve_model(data_dir: Option<&Path>, user_dir: Option<&Path>) -> Option<ModelFiles> {
    let zhiyi_candidates = [
        user_dir.map(|d| d.join("models/zhiyi")),
        user_dir.map(|d| d.join("downloads/models/zhiyi")),
        user_dir.map(|d| d.join("models/zhiyi-feather")),
        user_dir.map(|d| d.join("downloads/models/zhiyi-feather")),
        data_dir.map(|d| d.join("models/zhiyi")),
    ];
    if let Some(dir) = zhiyi_candidates
        .into_iter()
        .flatten()
        .find(|dir| dir.join("model.safetensors").is_file())
    {
        return Some(ModelFiles::Zhiyi(dir));
    }

    let hanzhang_candidates = [
        user_dir.map(|d| d.join("models/hanzhang-tongbian")),
        user_dir.map(|d| d.join("downloads/models/hanzhang-tongbian")),
        data_dir.map(|d| d.join("models/hanzhang-tongbian")),
        data_dir.map(|d| d.join("models")),
    ];
    hanzhang_candidates
        .into_iter()
        .flatten()
        .find_map(|dir| fengling_neural::find_model(&dir))
        .map(ModelFiles::Sentence)
}

#[cfg(feature = "neural")]
impl Default for LocalModelState {
    fn default() -> Self {
        Self::new(true)
    }
}

#[cfg(feature = "neural")]
impl LocalModelState {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            searched: false,
            loader: None,
            wanted_since: None,
            polling_since: None,
            follow_up: false,
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn is_loading(&self) -> bool {
        self.loader.is_some()
    }

    pub fn sync(
        &mut self,
        enabled: bool,
        engine: &mut Engine,
        data_dir: Option<&Path>,
        user_dir: Option<&Path>,
    ) {
        self.enabled = enabled;
        if !enabled {
            self.loader = None;
            self.searched = false;
            self.stop_rescoring();
            engine.set_async_sentence_scorer(None);
            engine.set_choice_model(None);
            return;
        }
        if self.loader.is_none()
            && !engine.has_sentence_scorer()
            && !engine.has_choice_model()
            && !self.searched
        {
            match resolve_model(data_dir, user_dir) {
                Some(files) => {
                    self.loader = ModelLoader::spawn(files);
                }
                None => {
                    self.searched = true;
                }
            }
        }
    }

    pub fn set_enabled(
        &mut self,
        enabled: bool,
        engine: &mut Engine,
        data_dir: Option<&Path>,
        user_dir: Option<&Path>,
    ) {
        self.sync(enabled, engine, data_dir, user_dir);
    }

    /// 非阻塞检查后台加载线程是否完成；刚挂上模型时返回 `true`。
    pub fn poll_loaded(&mut self, engine: &mut Engine) -> bool {
        let Some(loader) = &self.loader else {
            return false;
        };
        match loader.result.try_recv() {
            Ok(Ok(LoadedModel::Sentence(scorer))) => {
                engine.set_async_sentence_scorer(Some(scorer));
                self.loader = None;
                true
            }
            Ok(Ok(LoadedModel::Choice(model))) => {
                engine.set_choice_model(Some(model));
                self.loader = None;
                true
            }
            Ok(Err(error)) => {
                tracing::warn!(%error, "mobile local neural model failed to load, falling back to dictionary stats");
                self.loader = None;
                false
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.loader = None;
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => false,
        }
    }

    /// 每次查询后记录是否有待异步打分的整句 / 选词请求；同时取消旧键的在途轮询。
    pub fn on_query(&mut self, engine: &Engine) {
        if engine.rescoring_pending() {
            self.wanted_since = Some(std::time::Instant::now());
            self.polling_since = None;
            self.follow_up = false;
        } else {
            self.stop_rescoring();
        }
    }

    pub fn stop_rescoring(&mut self) {
        self.wanted_since = None;
        self.polling_since = None;
        self.follow_up = false;
    }

    pub fn in_follow_up(&self) -> bool {
        self.follow_up
    }

    /// 定时推进防抖与后台结果轮询；拿到新分数时返回 `true`。
    pub fn advance(&mut self, engine: &mut Engine) -> bool {
        if self
            .wanted_since
            .is_some_and(|since| since.elapsed() >= fengling_core::RESCORE_DEBOUNCE)
        {
            self.wanted_since = None;
            if engine.request_rescoring() {
                self.polling_since = Some(std::time::Instant::now());
                self.follow_up = false;
            }
        }
        if let Some(since) = self.polling_since {
            if engine.poll_rescoring() {
                self.polling_since = None;
                return true;
            }
            if since.elapsed() > fengling_core::RESCORE_MAX_WAIT {
                self.polling_since = None;
                self.follow_up = false;
            }
        }
        false
    }

    /// 重查后若仍有新一轮重排请求（如前文更新或字分布回来后的二轮选词），立即续订轮询。
    pub fn continue_polling(&mut self, engine: &mut Engine) -> bool {
        if engine.rescoring_pending() && engine.request_rescoring() {
            self.wanted_since = None;
            self.polling_since = Some(std::time::Instant::now());
            self.follow_up = true;
            true
        } else {
            self.stop_rescoring();
            false
        }
    }

    /// 距离下次需要定时器回调的相对毫秒数；未安装模型且无在途任务时返回 `None`。
    pub fn next_tick_ms(&self) -> Option<u64> {
        if self.polling_since.is_some() {
            return Some((fengling_core::RESCORE_POLL_INTERVAL.as_millis() as u64).max(1));
        }
        if let Some(since) = self.wanted_since {
            let wait = fengling_core::RESCORE_DEBOUNCE.saturating_sub(since.elapsed());
            return Some((wait.as_millis() as u64).max(1));
        }
        if self.loader.is_some() {
            return Some(50);
        }
        None
    }
}

/// 关闭 `neural` feature 时的零开销占位实现，保持对外 API 完全一致。
#[cfg(not(feature = "neural"))]
pub struct LocalModelState {
    enabled: bool,
}

#[cfg(not(feature = "neural"))]
impl Default for LocalModelState {
    fn default() -> Self {
        Self::new(true)
    }
}

#[cfg(not(feature = "neural"))]
impl LocalModelState {
    pub fn new(enabled: bool) -> Self {
        Self { enabled }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn is_loading(&self) -> bool {
        false
    }

    pub fn sync(
        &mut self,
        enabled: bool,
        _engine: &mut Engine,
        _data_dir: Option<&Path>,
        _user_dir: Option<&Path>,
    ) {
        self.enabled = enabled;
    }

    pub fn set_enabled(
        &mut self,
        enabled: bool,
        engine: &mut Engine,
        data_dir: Option<&Path>,
        user_dir: Option<&Path>,
    ) {
        self.sync(enabled, engine, data_dir, user_dir);
    }

    pub fn poll_loaded(&mut self, _engine: &mut Engine) -> bool {
        false
    }

    pub fn on_query(&mut self, _engine: &Engine) {}

    pub fn stop_rescoring(&mut self) {}

    pub fn in_follow_up(&self) -> bool {
        false
    }

    pub fn advance(&mut self, _engine: &mut Engine) -> bool {
        false
    }

    pub fn continue_polling(&mut self, _engine: &mut Engine) -> bool {
        false
    }

    pub fn next_tick_ms(&self) -> Option<u64> {
        None
    }
}
