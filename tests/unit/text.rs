use parley_engine::{Analysis, AnalysisOptions, Analyzer};

fn boundaries(text: &str) -> Vec<usize> {
    let mut analysis = Analysis::default();
    Analyzer::default().analyze(text, &AnalysisOptions::default(), &mut analysis);
    let info = analysis.char_info();
    assert_eq!(text.chars().count(), info.len());
    info.iter()
        .enumerate()
        .filter_map(|(i, c)| c.is_word_boundary().then_some(i))
        .collect()
}

#[test]
fn parley_english_word_breaks() {
    assert_eq!(boundaries("League of Legends"), [0, 6, 7, 9, 10]);
    assert_eq!(boundaries("Akari2026"), [0]);
}

#[test]
fn parley_mixed_chinese_and_english() {
    let text = "Akari中文测试#123";
    let starts = boundaries(text);
    assert!(starts.contains(&0) && starts.contains(&5) && starts.contains(&9));
    assert!(starts.iter().filter(|&&i| (5..9).contains(&i)).count() < 4);
    assert!(!starts.contains(&1) && !starts.contains(&11));
    let marks = boundaries("A\u{301}中\u{fe00}文🏆");
    assert!(!marks.contains(&1) && !marks.contains(&3));
}
