use super::*;

#[test]
fn runs_cover_exactly_the_dark_modules() {
    let code = QrCode::new("http://192.168.100.200:47007/#123456").unwrap();
    assert!(code.size() <= 33, "small enough to scan from a sofa");
    let mut drawn = vec![false; code.dark.len()];
    for (x, y, length) in code.dark_runs() {
        for x in x..x + length {
            let module = &mut drawn[(y * code.size() + x) as usize];
            assert!(!*module, "drawn once");
            *module = true;
        }
    }
    assert_eq!(drawn, code.dark);
}
