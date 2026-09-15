#![cfg(feature = "wasmparser")]

use wasm_encoder::reencode::{Reencode, RoundtripReencoder};
use wasm_encoder::{BlockType, CodeSection, Function, FunctionSection, Module, TypeSection};

#[test]
fn reencode_multiloop() {
    let mut module = Module::new();
    let mut types = TypeSection::new();
    types.ty().function([], []);
    module.section(&types);
    let mut functions = FunctionSection::new();
    functions.function(0);
    module.section(&functions);
    let mut code = CodeSection::new();
    let mut body = Function::new([]);
    body.instructions()
        .multi_loop(&[BlockType::Empty, BlockType::Empty])
        .label()
        .br(1)
        .label()
        .end()
        .end();
    code.function(&body);
    module.section(&code);
    let original = module.finish();

    let mut copied = Module::new();
    RoundtripReencoder
        .parse_core_module(&mut copied, wasmparser::Parser::new(0), &original)
        .unwrap();
    assert_eq!(original, copied.finish());
}
