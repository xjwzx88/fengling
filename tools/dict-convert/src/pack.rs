//! TSV → `.qj`：解析成内存结构后原样落盘，加上元数据；`model` 是三件套目录 → `.qjm`，`trigram` 是 `.ngram` → `.qjm`。

use std::path::{Path, PathBuf};
use std::time::Instant;

use fengling_dictionary::{Dictionary, WordList};
use fengling_format::Metadata;
use fengling_lm::TrigramModel;

use crate::args::PackKind;
use crate::error::ConvertError;
use crate::lexicon::CLEANED_FILE;

/// 打包一种数据。`inputs` 为空时从 `out_dir` 里找缺省的 TSV。
pub fn pack(
    kind: PackKind,
    inputs: &[PathBuf],
    output: Option<&Path>,
    _language: &str,
    metadata: Metadata,
    out_dir: &Path,
) -> Result<(), ConvertError> {
    let metadata = Metadata {
        generator: format!("fengling-dict-convert {}", env!("CARGO_PKG_VERSION")),
        ..metadata
    };
    if metadata.name.is_empty() {
        return Err(ConvertError::MissingName { kind: kind.name() });
    }
    let started = Instant::now();
    match kind {
        PackKind::Dict => {
            let dictionary = match inputs {
                [input] => Dictionary::from_path(input)?,
                // 缺省：dict.tsv，有风铃词库已清洗的部分就合在一起（它不进分词词表，所以单放一个文件）
                [] => {
                    let mut tsv = std::fs::read_to_string(out_dir.join("dict.tsv"))?;
                    let cleaned = out_dir.join(CLEANED_FILE);
                    if cleaned.is_file() {
                        tsv.push('\n');
                        tsv.push_str(&std::fs::read_to_string(cleaned)?);
                    }
                    Dictionary::parse(&tsv)?
                }
                _ => {
                    let mut tsv = String::new();
                    for input in inputs {
                        tsv.push_str(&std::fs::read_to_string(input)?);
                        tsv.push('\n');
                    }
                    Dictionary::parse(&tsv)?
                }
            };
            let out = out_dir.join("dict.qj");
            dictionary.write_qj(&out, &metadata)?;
            report(&out, dictionary.len(), started);
        }
        PackKind::Wordlist | PackKind::Pronunciations => {
            let [input] = inputs else {
                return Err(ConvertError::Format {
                    path: PathBuf::from("--input"),
                    line: 0,
                    reason: format!("{} takes exactly one input TSV", kind.name()),
                });
            };
            let out = output.map(Path::to_path_buf).unwrap_or_else(|| {
                let stem = input.file_stem().unwrap_or_default();
                out_dir.join(stem).with_extension("qj")
            });
            let entries = match kind {
                PackKind::Pronunciations => {
                    let table = WordList::pronunciations_from_path(input)?;
                    table.write_qj(&out, &metadata)?;
                    table.len()
                }
                _ => {
                    let words = WordList::from_path(input)?;
                    words.write_qj(&out, &metadata)?;
                    words.len()
                }
            };
            report(&out, entries, started);
        }
        PackKind::Model => {
            let input = inputs
                .first()
                .cloned()
                .unwrap_or_else(|| PathBuf::from("data/models/hanzhang-zhiwei"));
            let out = output
                .map(Path::to_path_buf)
                .unwrap_or_else(|| out_dir.join("model.qjm"));
            let parameters = fengling_neural::qjm::pack(&input, &out, &metadata)?;
            report(
                &out,
                usize::try_from(parameters).unwrap_or(usize::MAX),
                started,
            );
        }
        PackKind::Trigram => {
            let [input] = inputs else {
                return Err(ConvertError::Format {
                    path: PathBuf::from("--input"),
                    line: 0,
                    reason: "trigram takes exactly one input .ngram or .qjm file".to_owned(),
                });
            };
            let out = output.map(Path::to_path_buf).unwrap_or_else(|| {
                let stem = input.file_stem().unwrap_or_default();
                out_dir.join(stem).with_extension("qjm")
            });
            let model = TrigramModel::open(input)?;
            model.write_qjm(&out, &metadata)?;
            let total = model.unigram_count() + model.bigram_count() + model.trigram_count();
            report(&out, total, started);
        }
    }
    Ok(())
}

fn report(out: &Path, entries: usize, started: Instant) {
    let size = std::fs::metadata(out).map(|m| m.len()).unwrap_or(0);
    tracing::info!(
        out = %out.display(),
        entries,
        size_mb = size / 1_000_000,
        elapsed_ms = started.elapsed().as_millis(),
        "已打包"
    );
}

/// 每个 `.qj` 压成 `<out_dir>/<主干>.qjz`。
pub fn qjz(inputs: &[PathBuf], out_dir: &Path) -> Result<(), ConvertError> {
    std::fs::create_dir_all(out_dir)?;
    for input in inputs {
        let stem = input
            .file_stem()
            .unwrap_or(input.as_os_str())
            .to_string_lossy();
        let output = out_dir.join(format!("{stem}.qjz"));
        fengling_format::qjz::compress(input, &output)?;
        tracing::info!(
            input = %input.display(),
            output = %output.display(),
            bytes = std::fs::metadata(&output)?.len(),
            "compressed"
        );
    }
    Ok(())
}
