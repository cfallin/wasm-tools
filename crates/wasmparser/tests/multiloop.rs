use wasmparser::{Validator, WasmFeatures};

fn validate(wasm: &[u8]) -> wasmparser::Result<()> {
    let mut features = WasmFeatures::default();
    features.set(WasmFeatures::MULTILOOP, true);
    Validator::new_with_features(features)
        .validate_all(wasm)
        .map(|_| ())
}

#[test]
fn text_and_binary_round_trip() {
    let wasm = wat::parse_str(
        r#"(module
            (func (result i32)
            multiloop
            label (result i32)
            i32.const 7
            br 1
            label (param i32) (result i32)
            end))"#,
    )
    .unwrap();

    assert!(wasm.windows(4).any(|w| w == [0xfc, 0x17, 0x02, 0x7f]));
    validate(&wasm).unwrap();
    assert!(Validator::new().validate_all(&wasm).is_err());
}

#[test]
fn body_labels_and_outer_label() {
    let wasm = wat::parse_str(
        r#"(module (func
            block
            multiloop
            label
            br 1
            label
            br 2
            end
            end))"#,
    )
    .unwrap();
    validate(&wasm).unwrap();
}

#[test]
fn fallthrough_types_must_match() {
    let wasm = wat::parse_str(
        r#"(module (func
            multiloop
            label (result i32)
            i32.const 1
            label (param i64)
            drop
            end))"#,
    )
    .unwrap();
    assert!(validate(&wasm).is_err());
}

#[test]
fn named_types_and_branch_table() {
    let wasm = wat::parse_str(
        r#"(module
            (type $empty (func))
            (func
            block
            multiloop
            label (type $empty)
            i32.const 1
            br_table 0 1
            label (type $empty)
            br 2
            end
            end))"#,
    )
    .unwrap();
    validate(&wasm).unwrap();
}

#[test]
fn initial_parameters_and_conditional_back_edge() {
    let wasm = wat::parse_str(
        r#"(module (func (param i32) (result i32)
            local.get 0
            multiloop
            label (param i32) (result i32)
            i32.const 0
            br_if 0
            end))"#,
    )
    .unwrap();
    validate(&wasm).unwrap();
}

#[test]
fn later_body_can_branch_back_to_first_body() {
    let wasm = wat::parse_str(
        r#"(module (func (param i32) (result i32)
            local.get 0
            multiloop
            label (param i32) (result i64)
            i64.extend_i32_s
            label (param i64) (result i32)
            i32.wrap_i64
            br 0
            end))"#,
    )
    .unwrap();
    validate(&wasm).unwrap();
}

#[test]
fn nested_multiloops_preserve_both_sets_of_labels() {
    let wasm = wat::parse_str(
        r#"(module (func
            block
            multiloop
            label
            multiloop
            label
            br 2
            label
            br 3
            end
            label
            br 0
            end
            end))"#,
    )
    .unwrap();
    validate(&wasm).unwrap();
}

#[test]
fn count_is_varuint32_and_zero_is_invalid() {
    let mut source = String::from("(module (func multiloop");
    for _ in 0..128 {
        source.push_str(" label");
    }
    source.push_str(" end");
    source.push_str("))");
    let wasm = wat::parse_str(&source).unwrap();
    assert!(wasm.windows(4).any(|w| w == [0xfc, 0x17, 0x80, 0x01]));
    validate(&wasm).unwrap();

    let mut malformed = wasm;
    let position = malformed
        .windows(4)
        .position(|w| w == [0xfc, 0x17, 0x80, 0x01])
        .unwrap();
    malformed[position + 2] = 0;
    malformed[position + 3] = 0;
    assert!(validate(&malformed).is_err());
}

#[test]
fn folded_labels_encode_like_flat_labels() {
    let flat = wat::parse_str(
        "(module (func (result i32) multiloop label (result i32) i32.const 7 label (param i32) (result i32) end))",
    ).unwrap();
    let folded = wat::parse_str(
        "(module (func (result i32) (multiloop (label (result i32) (i32.const 7)) (label (param i32) (result i32)))))",
    ).unwrap();
    assert_eq!(flat, folded);
    validate(&folded).unwrap();
}

#[test]
fn malformed_label_sequences_are_rejected() {
    use wasm_encoder::{CodeSection, Function, FunctionSection, Module, TypeSection};
    fn module(instructions: &[u8]) -> Vec<u8> {
        let mut module = Module::new();
        let mut types = TypeSection::new();
        types.ty().function([], []);
        module.section(&types);
        let mut functions = FunctionSection::new();
        functions.function(0);
        module.section(&functions);
        let mut body = Function::new([]);
        body.raw(instructions.iter().copied());
        let mut code = CodeSection::new();
        code.function(&body);
        module.section(&code);
        module.finish()
    }
    for instructions in [
        &[0xfc, 0x18, 0x0b][..],                              // outside multiloop
        &[0xfc, 0x17, 1, 0x40, 0x01, 0xfc, 0x18, 0x0b, 0x0b], // missing first marker
        &[0xfc, 0x17, 2, 0x40, 0x40, 0xfc, 0x18, 0x0b, 0x0b], // too few labels
        &[0xfc, 0x17, 1, 0x40, 0xfc, 0x18, 0xfc, 0x18, 0x0b, 0x0b], // too many labels
        &[
            0xfc, 0x17, 1, 0x40, 0xfc, 0x18, 0x02, 0x40, 0xfc, 0x18, 0x0b, 0x0b, 0x0b,
        ], // nested block
    ] {
        assert!(validate(&module(instructions)).is_err());
    }
    for text in [
        "(module (func label end))",
        "(module (func multiloop nop label end))",
        "(module (func (multiloop (nop) (label))))",
        "(module (func (multiloop)))",
    ] {
        assert!(wat::parse_str(text).is_err(), "{text}");
    }
}
