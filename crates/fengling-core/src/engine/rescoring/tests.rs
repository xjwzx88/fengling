use std::time::{Duration, Instant};

use super::*;
use crate::sentence::SentenceWord;
use fengling_dictionary::Dictionary;

use crate::sentence::{GenerationMode, SentenceScorer};
/// 这几个测试里路径共同解释的那段按键。
const KEYS: &str = "kaifang";

/// 假打分器：偏爱某个文本，其余都给低分。
struct Prefers(&'static str);

impl SentenceScorer for Prefers {
    fn score(&self, _context: &str, _keys: &str, texts: &[&str]) -> Vec<f64> {
        texts
            .iter()
            .map(|t| if *t == self.0 { -1.0 } else { -20.0 })
            .collect()
    }
}

fn path(text: &str, score: f64) -> Conversion {
    Conversion {
        text: text.to_owned(),
        syllables: Vec::new(),
        words: vec![SentenceWord {
            text: text.to_owned(),
            syllables: Vec::new(),
            placeholder: false,
        }],
        score,
        static_score: score,
        penalty: 0.0,
    }
}

fn engine() -> Engine {
    Engine::new(Dictionary::parse("开发\tkai fa\t9000\n").unwrap())
}

fn texts(paths: &[Conversion]) -> Vec<&str> {
    paths.iter().map(|p| p.text.as_str()).collect()
}

#[test]
fn sync_scorer_reorders_paths_in_place() {
    let engine = engine().with_sentence_scorer(Box::new(Prefers("开放")), Some(0.5), None, None);
    let mut paths = vec![path("开饭", -10.0), path("开放", -11.0)];
    engine.rescore_paths(&mut paths, KEYS);
    assert_eq!(texts(&paths), ["开放", "开饭"]);
    // λ 0.5 排出来的名次：开饭 −10 + 0.5·(−20 + 10) = −15 落后于 开放 −11 + 0.5·(−1 + 11) = −6。
    // 分只用来排名次，不写回：`score` 还是静态尺度的路径分，跨读法的比较（拼写纠错、混输）靠它
    assert!((paths[0].score - -11.0).abs() < 1e-9);
    assert!((paths[1].score - -10.0).abs() < 1e-9);
    assert!(!engine.rescoring_pending());
}

#[test]
fn async_scorer_waits_for_the_shell_to_request_and_poll() {
    let mut engine =
        engine().with_async_sentence_scorer(Box::new(Prefers("开放")), Some(0.5), None, None);
    let mut paths = vec![path("开饭", -10.0), path("开放", -11.0)];
    engine.rescore_paths(&mut paths, KEYS);
    // 第一次：没分，顺序不动，记下要分的
    assert_eq!(texts(&paths), ["开饭", "开放"]);
    assert!(engine.rescoring_pending());
    assert!(engine.request_rescoring());
    assert!(!engine.rescoring_pending());
    let started = Instant::now();
    while !engine.poll_rescoring() {
        assert!(started.elapsed() < Duration::from_secs(5), "后台没回结果");
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut paths = vec![path("开饭", -10.0), path("开放", -11.0)];
    engine.rescore_paths(&mut paths, KEYS);
    assert_eq!(texts(&paths), ["开放", "开饭"]);
    // 没有新的要打的就不发
    assert!(!engine.request_rescoring());
}

#[test]
fn a_changed_context_discards_the_cached_scores() {
    let mut engine =
        engine().with_async_sentence_scorer(Box::new(Prefers("开放")), Some(0.5), None, None);
    engine.history_mut().record("今天");
    let mut paths = vec![path("开饭", -10.0), path("开放", -11.0)];
    engine.rescore_paths(&mut paths, KEYS);
    assert!(engine.request_rescoring());
    let started = Instant::now();
    while !engine.poll_rescoring() {
        assert!(started.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
    }
    // 上屏了别的字，前文变了：缓存作废，又得重新要
    engine.history_mut().record("很好");
    let mut paths = vec![path("开饭", -10.0), path("开放", -11.0)];
    engine.rescore_paths(&mut paths, KEYS);
    assert_eq!(texts(&paths), ["开饭", "开放"]);
    assert!(engine.rescoring_pending());
}

#[test]
fn the_shell_context_wins_over_session_history() {
    let mut engine = engine().with_sentence_scorer(Box::new(Prefers("开放")), None, None, Some(4));
    engine.history_mut().record("本会话上屏的历史");
    assert_eq!(engine.rescoring_context(), "屏的历史");
    engine.set_rescoring_context(Some("应用里光标前的文本".to_owned()));
    assert_eq!(engine.rescoring_context(), "前的文本");
    // 应用说光标前没字（文档清空了）也算数，不退回历史
    engine.set_rescoring_context(Some(String::new()));
    assert_eq!(engine.rescoring_context(), "");
    engine.set_rescoring_context(None);
    assert_eq!(engine.rescoring_context(), "屏的历史");
}

#[test]
fn note_backspace_keeps_local_history_context_synced() {
    let mut engine = engine().with_sentence_scorer(Box::new(Prefers("开放")), None, None, Some(10));
    engine.history_mut().record("这是一个词");
    assert_eq!(engine.rescoring_context(), "这是一个词");
    engine.note_backspace();
    assert_eq!(engine.rescoring_context(), "这是一个");
}

#[test]
fn changed_keys_discard_the_cached_scores() {
    let mut engine =
        engine().with_async_sentence_scorer(Box::new(Prefers("开放")), Some(0.5), None, None);
    let mut paths = vec![path("开饭", -10.0), path("开放", -11.0)];
    engine.rescore_paths(&mut paths, KEYS);
    assert!(engine.request_rescoring());
    let started = Instant::now();
    while !engine.poll_rescoring() {
        assert!(started.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
    }
    // 同一段前文，但换了一段按键：P2C 的条件变了，缓存不能复用
    let mut paths = vec![path("开饭", -10.0), path("开放", -11.0)];
    engine.rescore_paths(&mut paths, "kaifan");
    assert_eq!(texts(&paths), ["开饭", "开放"]);
    assert!(engine.rescoring_pending());
}

/// 可控的假模型：每段生成都先告诉测试「开始了」（带上按键），再卡住等测试放行。
/// 后台线程按顺序处理任务：任务一旦开始就不会再被后来的请求合并掉；下一段开始时，上一段的结果一定已经发出来。
struct Gated {
    release: std::sync::Mutex<std::sync::mpsc::Receiver<()>>,

    started: std::sync::Mutex<std::sync::mpsc::Sender<String>>,
}

impl SentenceScorer for Gated {
    fn score(&self, _context: &str, _keys: &str, texts: &[&str]) -> Vec<f64> {
        vec![-1.0; texts.len()]
    }

    fn generate(&self, keys: &str, _beam: usize, _max_chars: usize) -> Vec<String> {
        let _ = self.started.lock().unwrap().send(keys.to_owned());
        let _ = self.release.lock().unwrap().recv();
        vec![format!("{keys}的整句")]
    }
}

/// 打字比模型快时，上一段按键的结果会比这一段的先回来：它不算这一轮的结果，
/// 壳要接着等。否则壳当成已经拿到、停了轮询，晚几十毫秒到的这一段整句就没人取，空格上屏的还是旧首选
/// （macOS 上 `firefoxliulanqi` 上屏成「覅」，见 docs/notes/neural-rescoring.md）。
#[test]
fn an_earlier_keystrokes_result_does_not_end_the_round() {
    let (release, release_rx) = std::sync::mpsc::channel();
    let (started_tx, started) = std::sync::mpsc::channel();
    let mut engine = engine().with_async_sentence_scorer(
        Box::new(Gated {
            release: std::sync::Mutex::new(release_rx),
            started: std::sync::Mutex::new(started_tx),
        }),
        Some(0.5),
        None,
        None,
    );
    let wait = |keys: &str| assert_eq!(started.recv_timeout(Duration::from_secs(5)).unwrap(), keys);
    // 敲到 kaifa 停了一下：请求发出，后台开始算
    assert!(engine.generated_sentences("kaifa").is_empty());
    assert!(engine.request_rescoring());
    wait("kaifa");
    // 接着敲完 kaifang：又一次请求；kaifa 那段这时才算完
    assert!(engine.generated_sentences(KEYS).is_empty());
    assert!(engine.request_rescoring());
    release.send(()).unwrap();
    wait(KEYS);
    // 收到的只有 kaifa 的结果：存进缓存，但这一轮还没完
    assert!(!engine.poll_rescoring());
    assert_eq!(engine.generated_sentences("kaifa"), ["kaifa的整句"]);
    // kaifang 的到了，这一轮才算完
    release.send(()).unwrap();
    let started_at = Instant::now();
    while !engine.poll_rescoring() {
        assert!(
            started_at.elapsed() < Duration::from_secs(5),
            "后台没回结果"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(engine.generated_sentences(KEYS), ["kaifang的整句"]);
}

/// 生成器的两种口径分得开：`score` 给 −20，带输入模式的 `score_with_mode` 给 −2，束里生成「开发」。
struct ModeAware;

impl SentenceScorer for ModeAware {
    fn score(&self, _context: &str, _keys: &str, texts: &[&str]) -> Vec<f64> {
        vec![-20.0; texts.len()]
    }

    fn generate_scored(
        &self,
        _context: &str,
        _keys: &str,
        _mode: GenerationMode,
        _beam: usize,
        _max_chars: usize,
    ) -> Vec<(String, f64)> {
        vec![("开发".to_owned(), -1.0)]
    }

    fn score_with_mode(
        &self,
        _context: &str,
        _keys: &str,
        _mode: GenerationMode,
        texts: &[&str],
    ) -> Vec<f64> {
        vec![-2.0; texts.len()]
    }

    fn generates(&self) -> bool {
        true
    }
}

fn wait_for_poll(engine: &mut Engine) {
    let started = Instant::now();
    while !engine.poll_rescoring() {
        assert!(started.elapsed() < Duration::from_secs(5), "后台没回结果");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// 同步打分器给联合排序补的是带模式的分，也不写进重打分那张表。
#[test]
fn sync_fusion_scores_use_the_generation_condition() {
    let engine = engine().with_sentence_scorer(Box::new(ModeAware), Some(0.5), None, None);
    let scores = engine.score_p2c_candidates(KEYS, GenerationMode::Full, &["开放"]);
    assert_eq!(scores, [Some(-2.0)]);
    assert_eq!(engine.neural_cache.borrow().get(KEYS, "开放"), None);
}

/// 异步打分器下，词图整句的同口径分随生成一起送去后台；回来后联合排序拿到的是带模式的分，进了束的不重复补。
#[test]
fn async_fusion_scores_arrive_with_the_generation() {
    let mut engine =
        engine().with_async_sentence_scorer(Box::new(ModeAware), Some(0.5), None, None);
    assert!(
        engine
            .generated_sentences_scored_with_mode(KEYS, GenerationMode::Full)
            .is_empty()
    );
    engine.prefetch_p2c_scores(KEYS, GenerationMode::Full, &["开发", "开放"]);
    assert_eq!(
        engine.score_p2c_candidates(KEYS, GenerationMode::Full, &["开放"]),
        [None]
    );
    assert!(engine.rescoring_pending());
    assert!(engine.request_rescoring());
    wait_for_poll(&mut engine);
    assert_eq!(
        engine.generated_sentences_scored_with_mode(KEYS, GenerationMode::Full),
        [("开发".to_owned(), -1.0)]
    );
    assert_eq!(
        engine.score_p2c_candidates(KEYS, GenerationMode::Full, &["开放"]),
        [Some(-2.0)]
    );
    assert_eq!(engine.neural_cache.borrow().mode_scores().get("开发"), None);
}

/// 同一前文下，单次查询里以不同 `keys` 多次调 `rescore_paths`（如英文尾头段与整段、多切分比分），
/// 异步模式不会互相覆盖缓存或反复抖动，一轮后台请求后与同步模式排序完全一致。
#[test]
fn sync_and_async_match_across_multi_key_rescore_in_one_query() {
    struct MultiKeyScorer;
    impl SentenceScorer for MultiKeyScorer {
        fn score(&self, _context: &str, keys: &str, texts: &[&str]) -> Vec<f64> {
            texts
                .iter()
                .map(|&t| match (keys, t) {
                    ("kaifang", "开放") | ("kaifan", "开饭") => -1.0,
                    _ => -20.0,
                })
                .collect()
        }
    }

    let sync_engine =
        engine().with_sentence_scorer(Box::new(MultiKeyScorer), Some(0.5), None, None);
    let mut async_engine =
        engine().with_async_sentence_scorer(Box::new(MultiKeyScorer), Some(0.5), None, None);

    let mut sync_a = vec![path("开饭", -10.0), path("开放", -11.0)];
    let mut sync_b = vec![path("开放", -10.0), path("开饭", -11.0)];
    sync_engine.rescore_paths(&mut sync_a, "kaifang");
    sync_engine.rescore_paths(&mut sync_b, "kaifan");

    let mut async_a = vec![path("开饭", -10.0), path("开放", -11.0)];
    let mut async_b = vec![path("开放", -10.0), path("开饭", -11.0)];
    async_engine.rescore_paths(&mut async_a, "kaifang");
    async_engine.rescore_paths(&mut async_b, "kaifan");
    assert!(async_engine.rescoring_pending());
    assert!(async_engine.request_rescoring());
    wait_for_poll(&mut async_engine);

    let mut async_a2 = vec![path("开饭", -10.0), path("开放", -11.0)];
    let mut async_b2 = vec![path("开放", -10.0), path("开饭", -11.0)];
    async_engine.rescore_paths(&mut async_a2, "kaifang");
    async_engine.rescore_paths(&mut async_b2, "kaifan");

    assert_eq!(texts(&async_a2), texts(&sync_a));
    assert_eq!(texts(&async_b2), texts(&sync_b));
    assert!(!async_engine.rescoring_pending());
}

/// 生成式联合排序下（含「整段为词库单整词」与「多词整句」两种分支），
/// 异步模型一轮请求并回填后，首选与完整候选列表均与同步模型逐条一致。
#[test]
fn sync_and_async_generative_fusion_match_full_candidate_list() {
    use crate::sentence::LanguageModel;

    struct FusionScorer;
    impl SentenceScorer for FusionScorer {
        fn score(&self, _context: &str, _keys: &str, texts: &[&str]) -> Vec<f64> {
            vec![-10.0; texts.len()]
        }

        fn generate_scored(
            &self,
            _context: &str,
            keys: &str,
            _mode: GenerationMode,
            _beam: usize,
            _max_chars: usize,
        ) -> Vec<(String, f64)> {
            match keys {
                "gongzuoshunli" => {
                    vec![("工作顺利".to_owned(), -2.5), ("公作顺利".to_owned(), -3.0)]
                }
                "jintiantianqihao" => vec![
                    ("今天天气好".to_owned(), -2.0),
                    ("今天天起好".to_owned(), -4.0),
                ],
                _ => Vec::new(),
            }
        }

        fn score_with_mode(
            &self,
            _context: &str,
            _keys: &str,
            _mode: GenerationMode,
            texts: &[&str],
        ) -> Vec<f64> {
            texts
                .iter()
                .map(|&t| match t {
                    "工作顺理" => -1.8,
                    "今天天气号" => -2.2,
                    _ => -5.0,
                })
                .collect()
        }

        fn generates(&self) -> bool {
            true
        }
    }

    struct FusionLm;
    impl LanguageModel for FusionLm {
        fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
            match (previous, word) {
                (Some("今天"), "天气") | (Some("天气"), "好") | (Some("工作"), "顺利") => {
                    Some(-1.0)
                }
                (Some("天气"), "号") => Some(-1.5),
                (Some("工作"), "顺理") => Some(-1.2),
                _ => Some(-4.0),
            }
        }
    }

    let dict_tsv = "工作顺理\tgong zuo shun li\t90000\n工作\tgong zuo\t80000\n顺利\tshun li\t80000\n今天\tjin tian\t90000\n天气\ttian qi\t90000\n好\thao\t90000\n号\thao\t50000\n";

    let mut sync_engine = Engine::new(Dictionary::parse(dict_tsv).unwrap())
        .with_language_model(Box::new(FusionLm))
        .with_sentence_scorer(Box::new(FusionScorer), None, None, None);
    let mut async_engine = Engine::new(Dictionary::parse(dict_tsv).unwrap())
        .with_language_model(Box::new(FusionLm))
        .with_async_sentence_scorer(Box::new(FusionScorer), None, None, None);

    for input in ["gongzuoshunli", "jintiantianqihao"] {
        sync_engine.set_input(input);
        let sync_texts: Vec<String> = sync_engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .map(|c| c.text)
            .collect();

        async_engine.set_input(input);
        let _ = async_engine.query().unwrap();
        assert!(async_engine.rescoring_pending(), "{input} 应触发异步请求");
        assert!(async_engine.request_rescoring());
        wait_for_poll(&mut async_engine);
        let async_texts: Vec<String> = async_engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .map(|c| c.text)
            .collect();

        assert_eq!(
            async_texts, sync_texts,
            "输入 {input} 同步与异步候选列表不一致"
        );
        assert!(
            !async_engine.rescoring_pending(),
            "输入 {input} 一轮异步回填后不应再留待补分项"
        );
    }
}
