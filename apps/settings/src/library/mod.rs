//! 词库与自定义双拼方案的清单：随包的、用户导入的各有哪些，名字、条数、许可证。进词库页（或导入、移除）时扫一次，不每帧读盘。
//! 移除是挪进目录里的 `removed/`，不真删。

mod entry;
mod kind;
mod snapshot;

pub use entry::Entry;
pub use kind::Kind;

use std::path::{Path, PathBuf};

use fengling_dictionary::Dictionary;
use fengling_platform::shuangpin_schemes::{self, ShuangpinSchemeEntry};

use crate::i18n::{tr, tr_args};
use crate::system::paths;
use snapshot::Snapshot;

#[derive(Debug, Clone, Default)]
pub struct Library {
    /// 随包基础词库：单字、读音与常用词都在里面；关掉（`[dictionaries] base`）只关词，单字照常出。
    pub base: Option<Entry>,

    pub domains: Vec<Entry>,

    pub dictionaries: Vec<Entry>,

    /// 用户目录 `schemes/` 下的双拼方案（内置九套不在这里）。
    pub shuangpin_schemes: Vec<ShuangpinSchemeEntry>,

    /// 扫这一次时用户目录里的文件。
    pub(crate) snapshot: Snapshot,

    /// 是否已扫过词库（启动只扫双拼方案，进词库/词条页或搜索时再懒扫词库）。
    pub(crate) scanned: bool,
}

impl Library {
    /// 启动专用：只扫双拼方案列表，不打开任何词库文件；首次进词库页或搜索时由 [`Self::refresh`] 补扫。
    pub fn schemes_only() -> Self {
        Self {
            shuangpin_schemes: scan_shuangpin_schemes(),
            ..Self::default()
        }
    }

    pub fn scan() -> Self {
        let scan = |kind: Kind, dirs: Vec<PathBuf>| -> Vec<Entry> {
            dirs.iter()
                .flat_map(|dir| kind.list(dir))
                .map(|(stem, path)| entry(kind, stem, &path))
                .collect()
        };
        // 先记文件再扫：扫的途中变了的，下次对不上会再扫一遍
        let snapshot = Snapshot::take();
        Self {
            base: base_dictionary().map(|path| entry(Kind::Dictionary, "base".to_owned(), &path)),
            domains: scan(
                Kind::Dictionary,
                Kind::Dictionary.bundled_dir().into_iter().collect(),
            ),
            dictionaries: scan(Kind::Dictionary, Kind::Dictionary.user_dirs()),
            shuangpin_schemes: scan_shuangpin_schemes(),
            snapshot,
            scanned: true,
        }
    }

    /// 用户目录里的文件变了（或尚未扫过）才重扫，进页或建搜索索引时用。
    pub fn refresh(&mut self) {
        if !self.scanned || self.snapshot != Snapshot::take() {
            *self = Self::scan();
        }
    }

    /// 用户导入的那几本词库（不含随包的）。
    pub fn imported(&self, kind: Kind) -> &[Entry] {
        match kind {
            Kind::Dictionary => &self.dictionaries,
        }
    }

    /// 只重扫方案，切回窗口与进「输入」页时用。
    pub fn rescan_schemes(&mut self) {
        self.shuangpin_schemes = scan_shuangpin_schemes();
    }
}

fn scan_shuangpin_schemes() -> Vec<ShuangpinSchemeEntry> {
    shuangpin_schemes::list(custom_dir().as_deref(), bundled_schemes().as_deref())
}

fn entry(kind: Kind, stem: String, path: &Path) -> Entry {
    match kind {
        Kind::Dictionary => match Dictionary::inspect(path) {
            Ok(summary) => {
                let metadata = summary.metadata.as_ref();
                Entry {
                    name: metadata.map_or_else(|| stem.clone(), |m| m.name.clone()),
                    license: metadata.map_or_else(String::new, |m| m.license.clone()),
                    version: metadata.map_or_else(String::new, |m| m.version.clone()),
                    scheme: String::new(),
                    entries: summary.entries,
                    broken: false,
                    stem,
                }
            }
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "词库打不开");
                Entry {
                    name: stem.clone(),
                    stem,
                    entries: 0,
                    license: String::new(),
                    version: String::new(),
                    scheme: String::new(),
                    broken: true,
                }
            }
        },
    }
}

/// 随包的 `dicts` 目录，与各平台输入法读的同一处：
/// macOS 在 `Fengling.app/Contents/Resources/`（设置程序将来也装在包里，先找自己所在的包，再找装好的输入法），
/// 其他平台在随包根的 `data/generated/`；都找不到时用开发布局（仓库的 `data/generated/`）。
fn bundled_dir(name: &str) -> Option<PathBuf> {
    paths::mac_resources()
        .into_iter()
        .map(|dir| dir.join(name))
        .find(|dir| dir.is_dir())
        .or_else(|| paths::bundled(&format!("data/generated/{name}")))
}

/// 随包的方案目录，与各平台输入法读的同一处：macOS 在 `Resources/schemes/`，其他平台在随包根的 `data/generated/schemes/`。
fn bundled_schemes() -> Option<PathBuf> {
    paths::mac_resources()
        .into_iter()
        .map(|dir| dir.join(shuangpin_schemes::DIR))
        .find(|dir| dir.is_dir())
        .or_else(|| paths::bundled(&format!("data/generated/{}", shuangpin_schemes::DIR)))
}

/// 导入无读音词表时的参考词库：随包基础词库加随包领域词库，读不到的跳过（导入报告里会说到）。
pub fn reference_dictionaries() -> Vec<Dictionary> {
    let mut references = Vec::new();
    let mut read = |path: &Path| match Dictionary::from_path(path) {
        Ok(dictionary) => references.push(dictionary),
        Err(error) => tracing::warn!(path = %path.display(), %error, "参考词库打不开"),
    };
    if let Some(base) = base_dictionary() {
        read(&base);
    }
    if let Some(dir) = Kind::Dictionary.bundled_dir() {
        for (_, path) in Kind::Dictionary.list(&dir) {
            read(&path);
        }
    }
    references
}

/// 随包基础词库：macOS 在 `Resources/dict.qj`，其他平台在随包根的 `data/generated/dict.qj`。
fn base_dictionary() -> Option<PathBuf> {
    paths::mac_resources()
        .into_iter()
        .map(|dir| dir.join("dict.qj"))
        .find(|path| path.is_file())
        .or_else(|| paths::bundled("data/generated/dict.qj"))
}

/// 用户自己做的形码方案在这下面（`schemes/`），与输入法读的同一处。
fn custom_dir() -> Option<PathBuf> {
    paths::user_dirs().map(|dirs| dirs.custom())
}

/// 挪进它所在目录的 `removed/`；输入法看到文件没了会自己卸掉。
pub fn remove(kind: Kind, stem: &str) -> Result<(), String> {
    let (dir, path) = locate(kind, stem)?;
    let removed = dir.join("removed");
    std::fs::create_dir_all(&removed)
        .map_err(|error| tr_args("library.remove_failed", &[("error", &error)]))?;
    let name = path.file_name().ok_or(tr("library.bad_name"))?;
    std::fs::rename(&path, removed.join(name))
        .map_err(|error| tr_args("library.remove_failed", &[("error", &error)]))
}

/// 这一本是不是设置里下载的（看文件在不在下载目录，不看在线清单：断网时也认得出）。
pub fn downloaded(kind: Kind, stem: &str) -> bool {
    kind.downloaded_dir()
        .is_some_and(|downloads| locate(kind, stem).is_ok_and(|(dir, _)| dir == downloads))
}

/// 用户目录里的一本在哪：(所在目录, 文件)。
fn locate(kind: Kind, stem: &str) -> Result<(PathBuf, PathBuf), String> {
    kind.user_dirs()
        .into_iter()
        .find_map(|dir| {
            let (_, path) = kind.list(&dir).into_iter().find(|(name, _)| name == stem)?;
            Some((dir, path))
        })
        .ok_or_else(|| tr("library.gone").to_owned())
}

/// 把「我的词库」里的一本导出成 TSV，返回写了几条。
pub fn export_tsv(stem: &str, target: &Path) -> Result<usize, String> {
    let (_, path) = locate(Kind::Dictionary, stem)?;
    let failed =
        |error: &dyn std::fmt::Display| tr_args("library.export_failed", &[("error", error)]);
    let dictionary = Dictionary::from_path(&path).map_err(|error| failed(&error))?;
    let file = std::fs::File::create(target).map_err(|error| failed(&error))?;
    let mut out = std::io::BufWriter::new(file);
    let count = dictionary
        .write_tsv(&mut out)
        .map_err(|error| failed(&error))?;
    std::io::Write::flush(&mut out).map_err(|error| failed(&error))?;
    Ok(count)
}
