use mast_lang_ast::{AsciiBuffer, SpecFile};
use mast_lang_format::format_spec;
use mast_lang_testutil::arb_spec_file;
use proptest::prelude::*;

fn parse(input: &str) -> (SpecFile, Vec<mast_lang_parser::ParseError>) {
    let buf = AsciiBuffer::parse(input.to_string()).expect("test fixture is ASCII");
    mast_lang_parser::parse(&buf)
}

proptest! {
    #[test]
    fn parse_format_reparse(sf in arb_spec_file()) {
        let text = format_spec(&sf);
        let (reparsed, errs) = parse(&text);

        prop_assert!(
            errs.is_empty(),
            "generated formatter output must reparse cleanly: {:?}\n{}",
            errs,
            text
        );
        prop_assert_eq!(&reparsed.spec_id, &sf.spec_id);
        prop_assert_eq!(format_spec(&reparsed), text);
    }
}
