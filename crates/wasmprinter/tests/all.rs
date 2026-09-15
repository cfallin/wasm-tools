#[test]
fn no_oom() {
    // Whatever is printed here, it shouldn't take more than 500MB to print
    // since it's only 20k functions.
    let mut s = String::new();
    s.push_str("(module\n");
    for _ in 0..20_000 {
        s.push_str("(func i32.const 0 if i32.const 0 else i32.const 0 end)\n");
    }
    s.push(')');
    let bytes = wat::parse_str(&s).unwrap();
    let wat = wasmprinter::print_bytes(&bytes).unwrap();
    assert!(wat.len() < 500_000_000);
}

#[test]
fn multiloop_round_trip() {
    let source = r#"(module (func (result i32)
            multiloop
            label (result i32)
            i32.const 7
            label (param i32) (result i32)
            end))"#;
    let first = wat::parse_str(source).unwrap();
    let printed = wasmprinter::print_bytes(&first).unwrap();
    let second = wat::parse_str(&printed).unwrap();
    assert_eq!(first, second, "{printed}");
    let mut config = wasmprinter::Config::new();
    config.fold_instructions(true);
    let mut folded = String::new();
    config
        .print(&first, &mut wasmprinter::PrintFmtWrite(&mut folded))
        .unwrap();
    let folded_bytes = wat::parse_str(&folded).unwrap();
    assert_eq!(first, folded_bytes, "{folded}");
    assert!(folded.contains("(multiloop"), "{folded}");
    assert!(folded.contains("(label"), "{folded}");

    let branched = wat::parse_str(
        r#"(module (func
            multiloop
            label
            br 1
            label
            br 0
            end))"#,
    )
    .unwrap();
    let mut named_config = wasmprinter::Config::new();
    named_config.name_unnamed(true);
    let mut named = String::new();
    named_config
        .print(&branched, &mut wasmprinter::PrintFmtWrite(&mut named))
        .unwrap();
    wat::parse_str(&named).unwrap();
    assert!(named.contains("br 1"), "{named}");
    assert!(named.contains("br 0"), "{named}");
}

#[test]
fn nested_multiloop_printer_modes_preserve_code() {
    let bytes = wat::parse_str(
        r#"(module (func
            block $exit
              multiloop
                label
                  multiloop
                    label
                      br 2
                    label
                      br 3
                  end
                label
                  block $inner
                    br $exit
                  end
                  br 0
              end
            end))"#,
    )
    .unwrap();
    fn bodies(bytes: &[u8]) -> Vec<Vec<u8>> {
        wasmparser::Parser::new(0)
            .parse_all(bytes)
            .filter_map(|payload| match payload.unwrap() {
                wasmparser::Payload::CodeSectionEntry(body) => {
                    let range = body.range();
                    Some(bytes[range.start as usize..range.end as usize].to_vec())
                }
                _ => None,
            })
            .collect()
    }
    for fold in [false, true] {
        for names in [false, true] {
            let mut config = wasmprinter::Config::new();
            config.fold_instructions(fold).name_unnamed(names);
            let mut text = String::new();
            config
                .print(&bytes, &mut wasmprinter::PrintFmtWrite(&mut text))
                .unwrap();
            let reparsed = wat::parse_str(&text).unwrap();
            assert_eq!(bodies(&bytes), bodies(&reparsed), "{text}");
        }
    }
}

#[test]
fn offsets_and_lines_smoke_test() {
    const MODULE: &str = r#"
        (;@0     ;) (module
        (;@b     ;)   (type (;0;) (func (param i32) (result i32)))
        (;@1f    ;)   (func (;0;) (type 0) (param i32) (result i32)
        (;@20    ;)     local.get 0
                      )
        (;@17    ;)   (export "f" (func 0))
                    )
    "#;
    let bytes = wat::parse_str(MODULE).unwrap();

    let mut storage = String::new();
    let actual: Vec<_> = wasmprinter::Config::new()
        .offsets_and_lines(&bytes, &mut storage)
        .unwrap()
        .collect();

    #[rustfmt::skip]
    let expected = vec![
        (Some(0),    "(module\n"),
        (Some(0xb),  "  (type (;0;) (func (param i32) (result i32)))\n"),
        (Some(0x17), "  (export \"f\" (func 0))\n"),
        (Some(0x1f), "  (func (;0;) (type 0) (param i32) (result i32)\n"),
        (Some(0x20), "    local.get 0\n"),
        (Some(0x22), "  )\n"),
        (Some(0x23), ")\n"),
    ];

    assert_eq!(actual, expected);
}
