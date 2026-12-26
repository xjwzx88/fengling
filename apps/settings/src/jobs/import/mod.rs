//! 导入词库：选文件在界面线程（系统的文件选择窗口要在主线程开），转换放后台线程（大的 Rime 词库要转好几秒），
//! 转完叫醒窗口。

mod report;

pub use report::Report;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bamboo_slip::{ParentWindow, Waker};
use qingjian_dictionary::import::ImportedDictionary;
use qingjian_dictionary::{Dictionary, DictionaryError, import};

use crate::i18n::{tr, tr_args};
use crate::library::Kind;
use crate::stats::group_digits;

/// 导入结果里每类跳过的词最多列几个。
const MAX_SKIPPED_SHOWN: usize = 5;

#[derive(Default)]
pub struct ImportJob {
    result: Arc<Mutex<Option<Report>>>,

    running: Option<Kind>,
}

impl ImportJob {
    pub fn running(&self) -> Option<Kind> {
        self.running
    }

    /// 弹出文件选择窗口；没选就算了。
    pub fn start(
        &mut self,
        kind: Kind,
        parent: Option<&ParentWindow>,
        waker: Option<Waker>,
    ) -> Result<bool, String> {
        let dir = kind.user_dir().ok_or(tr("common.no_data_dir"))?;
        let base = match parent {
            Some(parent) => rfd::FileDialog::new().set_parent(parent),
            None => rfd::FileDialog::new(),
        };
        let dialog = base
            .add_filter(
                tr("import.dictionary_files"),
                &["tsv", "txt", "yaml", "yml", "scel", "qj", "qjz"],
            )
            .set_title(tr("dictionaries.import"));
        let Some(sources) = dialog
            .add_filter(tr("import.all_files"), &["*"])
            .pick_files()
        else {
            return Ok(false);
        };
        self.running = Some(kind);
        let result = Arc::clone(&self.result);
        std::thread::spawn(move || {
            let report = run(kind, &sources, &dir);
            if let Ok(mut slot) = result.lock() {
                *slot = Some(report);
            }
            if let Some(waker) = waker {
                waker.wake();
            }
        });
        Ok(true)
    }

    pub fn finish(&mut self) -> Option<Report> {
        let report = self.result.lock().ok()?.take()?;
        self.running = None;
        Some(report)
    }
}

fn run(kind: Kind, sources: &[PathBuf], dir: &Path) -> Report {
    let mut imported = Vec::new();
    let mut lines = Vec::new();
    // 无读音词表按随包词库派生读音
    let references = crate::library::reference_dictionaries();
    let borrowed: Vec<&Dictionary> = references.iter().collect();
    for source in sources {
        let file = source.file_name().map_or_else(
            || source.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let outcome = import::import_dictionary(source, dir, &borrowed).map(|done| {
            let line = dictionary_line(&done);
            (done.imported.path, line)
        });
        match outcome {
            Ok((path, line)) => {
                if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
                    imported.push(stem.to_owned());
                }
                lines.push(line);
            }
            Err(DictionaryError::NoWordEntries) => {
                lines.push(tr_args("import.no_words", &[("file", &file)]));
            }
            Err(DictionaryError::Corrupt(_) | DictionaryError::Line { .. }) => {
                tracing::warn!(source = %source.display(), "导入失败，格式不对");
                lines.push(tr_args("import.bad_format", &[("file", &file)]));
            }
            Err(error) => {
                tracing::warn!(source = %source.display(), %error, "导入失败");
                lines.push(tr_args(
                    "import.failed",
                    &[("file", &file), ("error", &error)],
                ));
            }
        }
    }
    Report {
        kind,
        imported,
        lines,
    }
}

/// 词库导入的结果行：无读音词表附上跳过的条数与几个词，普通词库只写条数。
fn dictionary_line(done: &ImportedDictionary) -> String {
    let imported = &done.imported;
    let mut line = tr_args(
        "import.imported",
        &[
            ("name", &imported.name),
            ("n", &group_digits(imported.entries as u64)),
        ],
    );
    let Some(report) = &done.report else {
        return line;
    };
    if report.unknown.is_empty() {
        return line;
    }
    let shown: Vec<&str> = report
        .unknown
        .iter()
        .take(MAX_SKIPPED_SHOWN)
        .map(String::as_str)
        .collect();
    line.push_str(&tr_args(
        "import.skipped",
        &[
            ("n", &group_digits(report.unknown.len() as u64)),
            ("words", &shown.join(tr("common.list_separator"))),
            (
                "more",
                &if report.unknown.len() > MAX_SKIPPED_SHOWN {
                    "…"
                } else {
                    ""
                },
            ),
        ],
    ));
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use qingjian_dictionary::import::{Imported, Report};

    fn done(report: Option<Report>) -> ImportedDictionary {
        ImportedDictionary {
            imported: Imported {
                path: PathBuf::from("dicts/names.qj"),
                name: "names".to_owned(),
                entries: 12,
            },
            report,
        }
    }

    #[test]
    fn word_list_results_mention_the_skipped_words() {
        bamboo_slip_i18n::pin_locale("zh-Hans");
        assert_eq!(dictionary_line(&done(None)), "已导入「names」，12 条");
        let known = Report {
            words: 12,
            unknown: Vec::new(),
        };
        assert_eq!(
            dictionary_line(&done(Some(known))),
            "已导入「names」，12 条"
        );
        let unknown = ["囧一", "囧二", "囧三", "囧四", "囧五", "囧六"]
            .map(str::to_owned)
            .to_vec();
        assert_eq!(
            dictionary_line(&done(Some(Report { words: 12, unknown }))),
            "已导入「names」，12 条；跳过 6 条（字不在内置词库中）：囧一、囧二、囧三、囧四、囧五…"
        );
    }
}
