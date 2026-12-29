use super::*;
#[test]
fn global_shortcuts_keep_original_function_keys() {
    assert_eq!(HOTKEYS.map(|i| 5 + i), [6, 7, 9, 10]);
}
