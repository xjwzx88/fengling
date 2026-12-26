//! 去哪找本地模型：设置里下载的在 `%LOCALAPPDATA%\Qingjian\downloads\models`，随包的在安装目录。每次加载时现找，下载完不用重启。

use std::path::{Path, PathBuf};

use qingjian_platform::{LocalModel, LocalModelConfig, ModelFilesStamp, model_dir_stamp};

/// 下载的模型目录与随包根。
#[derive(Debug, Clone, Default)]
pub struct ModelDirs {
    /// 下载的模型，一个模型一个子目录。
    pub downloaded: Option<PathBuf>,

    pub bundled_root: PathBuf,
}

/// 这次要加载的模型。
pub(super) enum ModelFiles {
    /// 含章：`.qjm` 或三件套目录。
    Sentence(PathBuf),

    /// 知意 safetensors 版：纯 Rust SIMD 推理。
    Zhiyi { dir: PathBuf },
}

impl ModelDirs {
    /// 选的模型还没下载为 `None`：不用模型，不再换成另一个。
    pub(super) fn resolve(&self, wanted: &LocalModelConfig) -> Option<ModelFiles> {
        match wanted.name {
            LocalModel::Zhiyi => self.resolve_zhiyi(wanted),
            LocalModel::Tongbian => {
                let found = find_model(self.downloaded.as_deref(), &self.bundled_root);
                if found.is_none() {
                    tracing::warn!("选了含章·通变但没下载，不用模型");
                }
                found.map(ModelFiles::Sentence)
            }
        }
    }

    /// 配置里选的那一版知意，`models/<id>/`：只认纯 Rust safetensors 包。
    fn resolve_zhiyi(&self, wanted: &LocalModelConfig) -> Option<ModelFiles> {
        let Some(downloaded) = self.downloaded.as_deref() else {
            tracing::warn!("zhiyi selected but not downloaded; running without the model");
            return None;
        };
        let dir = wanted.zhiyi_dir(downloaded);
        if dir.join("model.safetensors").is_file() {
            return Some(ModelFiles::Zhiyi { dir });
        }
        tracing::warn!("zhiyi selected but not downloaded; running without the model");
        None
    }

    /// 当前启用模型目录的一级文件快照（静默检查，不打日志），用于检测原地更新。
    pub(super) fn stamp(&self, wanted: &LocalModelConfig) -> ModelFilesStamp {
        if !wanted.enabled {
            return Vec::new();
        }
        match wanted.name {
            LocalModel::Zhiyi => self
                .downloaded
                .as_deref()
                .map(|downloaded| model_dir_stamp(&wanted.zhiyi_dir(downloaded)))
                .unwrap_or_default(),
            LocalModel::Tongbian => find_model(self.downloaded.as_deref(), &self.bundled_root)
                .map(|path| model_dir_stamp(&path))
                .unwrap_or_default(),
        }
    }
}

/// 含章·通变：下载的（或自己放的）优先于随包的。含章·知微已下线，它的目录不再找。
pub fn find_model(downloaded: Option<&Path>, bundled_root: &Path) -> Option<PathBuf> {
    let candidates = [
        downloaded.map(|dir| dir.join("hanzhang-tongbian")),
        Some(bundled_root.join("data/models/hanzhang-tongbian")),
    ];
    candidates
        .into_iter()
        .flatten()
        .find_map(|dir| qingjian_neural::find_model(&dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn resolves_safetensors_and_ignores_legacy_onnx() {
        let root =
            std::env::temp_dir().join(format!("qingjian-win-models-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let downloaded = root.join("models");
        let bundled = root.join("bundled");
        fs::create_dir_all(&bundled).unwrap();

        let st_dir = downloaded.join("zhiyi-flash");
        fs::create_dir_all(&st_dir).unwrap();
        fs::write(st_dir.join("model.safetensors"), b"").unwrap();

        let onnx_dir = downloaded.join("zhiyi-legacy");
        fs::create_dir_all(&onnx_dir).unwrap();
        fs::write(onnx_dir.join("laya.int8g.onnx"), b"").unwrap();

        let dirs = ModelDirs {
            downloaded: Some(downloaded),
            bundled_root: bundled,
        };

        let mut cfg = LocalModelConfig {
            name: LocalModel::Zhiyi,
            zhiyi_model: "zhiyi-flash".to_owned(),
            ..LocalModelConfig::default()
        };
        assert!(matches!(
            dirs.resolve(&cfg),
            Some(ModelFiles::Zhiyi { ref dir }) if dir == &st_dir
        ));

        cfg.zhiyi_model = "zhiyi-legacy".to_owned();
        assert!(dirs.resolve(&cfg).is_none());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn default_enabled_model_returns_none_when_missing() {
        let cfg = LocalModelConfig::default();
        assert!(cfg.enabled);
        assert!(ModelDirs::default().resolve(&cfg).is_none());
    }
}
