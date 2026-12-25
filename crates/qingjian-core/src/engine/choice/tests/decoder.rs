//! 带整句解码器的模型：解码器整句并进重排池。

use super::*;

struct DecoderComposer {
    sentences: Vec<&'static str>,
    prefer: &'static str,
}

impl ChoiceModel for DecoderComposer {
    fn align(&self, keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
        (syllables.concat() == keys).then(|| vec![1; syllables.len()])
    }

    fn letter_units(&self, _keys: &str) -> Vec<u32> {
        vec![1]
    }

    fn score(&self, _context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
        texts
            .iter()
            .map(|t| if *t == self.prefer { 10.0 } else { 0.0 })
            .collect()
    }

    fn has_sentence_composer(&self) -> bool {
        true
    }

    fn compose_sentences(
        &self,
        _context: &str,
        _syllables: &[(&str, bool)],
        _k: usize,
    ) -> Vec<String> {
        self.sentences.iter().map(|&s| s.to_owned()).collect()
    }
}

#[test]
fn decoder_composer_injects_sentences_into_rerank_pool_without_duplicates() {
    let mut engine = Engine::new(
        Dictionary::parse(
            "去\tqu\t5000\n公园\tgong yuan\t5000\n散步\tsan bu\t500\n三部\tsan bu\t9000\n",
        )
        .unwrap(),
    );
    engine.set_choice_model(Some(Arc::new(DecoderComposer {
        sentences: vec!["去公园散步", "去公园三部"],
        prefer: "去公园散步",
    })));
    engine.set_input("qugongyuansanbu");
    // Round 0 词图先出「去公园三部」，解码器结果异步到位后由选词头提拔「去公园散步」
    assert_eq!(first_texts(&engine)[0], "去公园三部");
    settle(&mut engine);
    let texts = first_texts(&engine);
    assert_eq!(texts[0], "去公园散步", "{texts:?}");
    assert_eq!(
        texts.iter().filter(|t| t.as_str() == "去公园散步").count(),
        1,
        "decoder sentence must not duplicate: {texts:?}"
    );
}

#[test]
fn rerank_scores_globally_spell_corrected_sentences() {
    let mut engine = Engine::new(
        Dictionary::parse(
            "我\two\t9000\n可以\tke yi\t9000\n玩\twan\t9000\n嘛\tma\t9000\n吗\tma\t4000\n",
        )
        .unwrap(),
    );
    engine.set_choice_model(Some(Arc::new(DecoderComposer {
        sentences: vec!["我可以玩吗"],
        prefer: "我可以玩吗",
    })));
    // `woekyiwanma` 触发全局拼写纠错为 `wo'ke'yi'wan'ma`；重排应拿纠错后全拼对齐并提拔「我可以玩吗」
    engine.set_input("woekyiwanma");
    let _ = engine.query();
    settle(&mut engine);
    let texts = first_texts(&engine);
    assert_eq!(texts[0], "我可以玩吗", "{texts:?}");
}

