use super::*;

#[test]
fn chinese_words_use_valid_utf8_offsets() {
    let mut breaks = Vec::new();
    let phrase = "中国人民银行中文测试英雄联盟";
    if let Some(icu) = system_icu() {
        assert!(icu.split(phrase, &mut breaks));
        assert!(!breaks.is_empty() && breaks.len() < phrase.chars().count() - 1);
        assert!(breaks.windows(2).all(|p| p[0] < p[1]));
        assert!(
            breaks
                .iter()
                .all(|&b| b > 0 && b < phrase.len() && phrase.is_char_boundary(b))
        );
        println!("Windows ICU Chinese UTF-8 breaks: {breaks:?}");
    } else {
        println!("System ICU unavailable, using fallback");
    }
}

#[test]
fn mixed_names_and_supplementary_ideographs() {
    let text = "Akari中文🏆𠀀英雄联盟#NA1 测试ไทยの한글";
    let mut words = HanWords::default();
    let starts: Vec<_> = text
        .char_indices()
        .filter(|&(_, c)| is_han(c))
        .filter(|&(i, _)| words.is_start(text, i))
        .map(|(i, _)| i)
        .collect();
    for s in ["中文", "𠀀", "测试"] {
        assert!(starts.contains(&text.find(s).unwrap()));
    }
    for c in "English#123🇨🇳ไทยの한글ខ្មែរ".chars() {
        assert!(!is_han(c));
    }
    if let Some(icu) = system_icu() {
        let mut out = vec![];
        assert!(icu.split("𠀀中文测试", &mut out));
        assert!(out.iter().all(|&b| "𠀀中文测试".is_char_boundary(b)));
    }
}

#[test]
fn fallback_keeps_game_terms_in_stripped_windows() {
    let mut out = vec![];
    fallback("𠀀备战席战绩查询", &mut out);
    assert_eq!(out, [4, 13, 19]);
}

#[test]
fn short_labels_reuse_relative_breaks_and_bound_memory() {
    LABELS.with(|cache| cache.borrow_mut().clear());
    let mut cursor = HanWords::default();
    for label in [
        "中国人民银行",
        &"英雄联盟".repeat(12),
        "中国人民银行",
        &"𠀀".repeat(16),
    ] {
        let mut expected = Vec::new();
        split(label, &mut expected);
        let text = format!("Akari🏆{label}#{label}");
        for (i, _) in text.match_indices(label) {
            for (k, _) in label.char_indices() {
                assert_eq!(
                    cursor.is_start(&text, i + k),
                    k == 0 || expected.contains(&k)
                );
            }
        }
        cursor = HanWords::default();
    }
    LABELS.with(|cache| assert_eq!(cache.borrow().len(), 2));
    for n in 0..=MAX_LABELS {
        let term = format!("英雄{}", char::from_u32(0x4e00 + n as u32).unwrap());
        assert!(HanWords::default().is_start(&term, 0));
    }
    LABELS.with(|cache| assert!(cache.borrow().len() <= MAX_LABELS));
}
