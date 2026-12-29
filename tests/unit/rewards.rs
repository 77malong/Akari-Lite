
use super::*;
#[test]
fn selected_items_must_be_valid_and_unique() {
    let opts = json!([{"id":"a"},{"id":"b"}]);
    for bad in [
        json!(["a", "a"]),
        json!(["a", "x"]),
        json!(["a"]),
        json!([]),
    ] {
        assert!(check(&opts, "id", &bad, &json!(2)).is_err())
    }
    assert!(check(&opts, "id", &json!(["a", "b"]), &json!(2)).is_ok());
}
