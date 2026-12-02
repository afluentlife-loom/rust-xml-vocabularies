#[test]
fn hyphen_rule() {
    assert_eq!(weft_xdm::rt::comment_text("a--b"), "a- -b");
    assert_eq!(weft_xdm::rt::comment_text("ends-"), "ends- ");
    assert_eq!(weft_xdm::rt::comment_text("a---b"), "a- - -b");
    assert_eq!(weft_xdm::rt::comment_text("a-b"), "a-b");
}
