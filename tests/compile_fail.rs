#[test]
fn rejects_invalid_macro_inputs() {
    trybuild::TestCases::new().compile_fail("tests/ui/*.rs");
}
