//! Windows 服务端上屏后联想：中文词上屏且组句结束后给出后续词，空格 / 数字 / 点击直接上屏并连推，
//! Esc 收起，回车 / 退格 / 方向键 / 超界数字收起并放行，新拼音字母直接起组句。

use fengling_core::Engine;
use fengling_core::sentence::LanguageModel;
use fengling_dictionary::Dictionary;
use fengling_platform::protocol::{
    ClientMessage, KeyModifiers, KeyOutcome, PROTOCOL_VERSION, SessionId,
};
use fengling_render::HitTarget;

use super::codes;
use super::tests::{compose, key};
use crate::dispatch::{Router, RouterConfig, StatusEvent};

struct FollowModel;

impl LanguageModel for FollowModel {
    fn log_prob(&self, _previous: Option<&str>, _word: &str) -> Option<f64> {
        None
    }

    fn successors(&self, previous: &str, limit: usize) -> Vec<(String, f64)> {
        let words: &[&str] = match previous {
            "开发" => &["了", "者", "环境"],
            "了" => &["吧", "吗"],
            "者" => &["们"],
            _ => &[],
        };
        (1..)
            .zip(words.iter().take(limit))
            .map(|(rank, word)| ((*word).to_owned(), -f64::from(rank)))
            .collect()
    }
}

fn make_router() -> Router {
    let dict = Dictionary::parse("开发\tkai fa\t9000\n你好\tni hao\t8000\n").unwrap();
    let engine = Engine::new(dict).with_language_model(Box::new(FollowModel));
    let mut router = Router::new(engine, RouterConfig::default());
    router.handle(ClientMessage::OpenSession {
        session: SessionId(1),
        app: None,
        protocol: PROTOCOL_VERSION,
    });
    router
}

fn commit_kaifa(router: &mut Router) -> fengling_platform::protocol::Frame {
    compose(router, "kaifa", KeyModifiers::default());
    let (outcome, commit, frame) = key(router, codes::SPACE, Some(' '), KeyModifiers::default());
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert_eq!(commit.as_deref(), Some("开发"));
    frame
}

#[test]
fn committing_chinese_word_shows_follow_ups_and_space_commits_top() {
    let mut router = make_router();
    let frame = commit_kaifa(&mut router);
    assert!(frame.is_follow_up());
    assert!(frame.preedit.is_empty());
    let words: Vec<&str> = frame
        .candidates
        .items
        .iter()
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(words, ["了", "者", "环境"]);
    assert_eq!(frame.highlight, 0);

    // 空格直接上屏高亮联想词，并接着推出下一轮联想
    let (outcome, commit, frame) = key(
        &mut router,
        codes::SPACE,
        Some(' '),
        KeyModifiers::default(),
    );
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert_eq!(commit.as_deref(), Some("了"));
    assert!(frame.is_follow_up());
    let next_words: Vec<&str> = frame
        .candidates
        .items
        .iter()
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(next_words, ["吧", "吗"]);
}

#[test]
fn digit_picks_follow_up_and_out_of_range_digit_dismisses_and_passes_through() {
    let mut router = make_router();
    let frame = commit_kaifa(&mut router);
    assert!(frame.is_follow_up());

    // 数字 2 直接选第 2 个联想词「者」并继续联想
    let (outcome, commit, frame) = key(&mut router, 0x32, Some('2'), KeyModifiers::default());
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert_eq!(commit.as_deref(), Some("者"));
    assert!(frame.is_follow_up());
    assert_eq!(frame.candidates.items[0].text, "们");

    // 只有 1 个联想词时按数字 9：收起联想条并把 9 放行给应用
    let (outcome, commit, frame) = key(&mut router, 0x39, Some('9'), KeyModifiers::default());
    assert_eq!(outcome, KeyOutcome::Passthrough);
    assert!(commit.is_none());
    assert!(frame.is_empty());
}

#[test]
fn esc_enter_backspace_and_letters_dismiss_follow_ups_cleanly() {
    // Esc：收起联想条且不漏给应用
    let mut router = make_router();
    assert!(commit_kaifa(&mut router).is_follow_up());
    let (outcome, commit, frame) = key(&mut router, codes::ESCAPE, None, KeyModifiers::default());
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert!(commit.is_none());
    assert!(frame.is_empty());

    // Enter：收起联想条并放行给应用
    let mut router = make_router();
    assert!(commit_kaifa(&mut router).is_follow_up());
    let (outcome, commit, frame) = key(&mut router, codes::RETURN, None, KeyModifiers::default());
    assert_eq!(outcome, KeyOutcome::Passthrough);
    assert!(commit.is_none());
    assert!(frame.is_empty());

    // Backspace：收起联想条并放行给应用删刚上屏的字
    let mut router = make_router();
    assert!(commit_kaifa(&mut router).is_follow_up());
    let (outcome, commit, frame) = key(&mut router, codes::BACK, None, KeyModifiers::default());
    assert_eq!(outcome, KeyOutcome::Passthrough);
    assert!(commit.is_none());
    assert!(frame.is_empty());

    // 敲新拼音字母：立刻顶掉联想条开始新一轮组句
    let mut router = make_router();
    assert!(commit_kaifa(&mut router).is_follow_up());
    let (outcome, commit, frame) = key(&mut router, 0x4E, Some('n'), KeyModifiers::default());
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert!(commit.is_none());
    assert!(!frame.is_follow_up());
    assert!(!frame.preedit.is_empty());
}

#[test]
fn clicking_follow_up_commits_and_chains() {
    let mut router = make_router();
    assert!(commit_kaifa(&mut router).is_follow_up());

    router.handle_click(HitTarget::Candidate(1));
    let msg = router.handle(ClientMessage::Poll {
        session: SessionId(1),
    });
    match msg {
        Some(fengling_platform::protocol::ServerMessage::Update { commit, frame, .. }) => {
            assert_eq!(commit.as_deref(), Some("者"));
            assert!(frame.is_follow_up());
            assert_eq!(frame.candidates.items[0].text, "们");
        }
        other => panic!("expected Update, got {other:?}"),
    }
}

#[test]
fn disabling_follow_ups_returns_empty_frame_after_commit() {
    let mut router = make_router();
    router.config.follow_ups = false;
    let frame = commit_kaifa(&mut router);
    assert!(frame.is_empty());
}

#[test]
fn question_mark_follow_up_commits_punctuation_and_ends_chain() {
    let mut router = make_router();
    assert!(commit_kaifa(&mut router).is_follow_up());
    // 空格上屏「了」，续联给出 ["吧", "吗"]
    let (_, commit, frame) = key(
        &mut router,
        codes::SPACE,
        Some(' '),
        KeyModifiers::default(),
    );
    assert_eq!(commit.as_deref(), Some("了"));
    assert_eq!(frame.candidates.items[1].text, "吗");

    // 数字 2 上屏「吗」：疑问语气词后首位应推荐全角问号
    let (_, commit, frame) = key(&mut router, 0x32, Some('2'), KeyModifiers::default());
    assert_eq!(commit.as_deref(), Some("吗"));
    assert!(frame.is_follow_up());
    assert_eq!(frame.candidates.items[0].text, "？");

    // 空格上屏「？」：按标点路径提交并断开上下文，不再给出第二个问号
    let (outcome, commit, frame) = key(
        &mut router,
        codes::SPACE,
        Some(' '),
        KeyModifiers::default(),
    );
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert_eq!(commit.as_deref(), Some("？"));
    assert!(frame.is_empty());
}

#[test]
fn privacy_and_status_mode_switch_dismiss_follow_ups() {
    // 私密输入框内不上屏后联想
    let mut router = make_router();
    router.handle(ClientMessage::Privacy {
        session: SessionId(1),
        private: true,
    });
    assert!(commit_kaifa(&mut router).is_empty());

    // 切入私密输入框时收起已有联想条
    let mut router = make_router();
    assert!(commit_kaifa(&mut router).is_follow_up());
    router.handle(ClientMessage::Privacy {
        session: SessionId(1),
        private: true,
    });
    assert!(!router.follow_up_active());

    // 状态条切英文收起联想条
    let mut router = make_router();
    assert!(commit_kaifa(&mut router).is_follow_up());
    router.handle_status_event(StatusEvent::ToggleMode);
    assert!(!router.follow_up_active());

    // 切走输入法收起联想条
    let mut router = make_router();
    assert!(commit_kaifa(&mut router).is_follow_up());
    router.handle(ClientMessage::ImeSwitched {
        session: SessionId(1),
    });
    assert!(!router.follow_up_active());
}
