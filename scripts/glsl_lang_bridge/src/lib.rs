use glsl_lang::{
    ast,
    parse::{DefaultParse, ParseOptions},
    transpiler::glsl,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};

mod edits;
mod graph;
mod projection;

pub type Result<T> = std::result::Result<T, String>;

pub fn parse(source: &str) -> Result<ast::TranslationUnit> {
    let options = ParseOptions {
        target_vulkan: true,
        default_version: 450,
        ..Default::default()
    };
    let (mut unit, _, lexer) =
        <ast::TranslationUnit as DefaultParse>::parse_with_options(source, &options)
            .map_err(|error| error.to_string())?;
    lexer.into_directives().inject(&mut unit);
    Ok(unit)
}

pub fn value<T: Serialize>(node: &T) -> Value {
    serde_json::to_value(node).expect("AST serialization")
}

pub fn emit(unit: &ast::TranslationUnit) -> String {
    let mut output = String::new();
    glsl::show_translation_unit(&mut output, unit, glsl::FormattingState::default())
        .expect("string writer");
    output
}

macro_rules! printer {
    ($name:ident, $ty:ty, $writer:ident) => {
        pub fn $name(node: &$ty) -> String {
            let mut output = String::new();
            glsl::$writer(&mut output, node, &mut glsl::FormattingState::default())
                .expect("string writer");
            output
        }
    };
}
printer!(emit_expr, ast::Expr, show_expr);
printer!(emit_statement, ast::Statement, show_statement);
printer!(emit_block, ast::CompoundStatement, show_compound_statement);
printer!(
    emit_external,
    ast::ExternalDeclaration,
    show_external_declaration
);
printer!(emit_type, ast::TypeSpecifier, show_type_specifier);
printer!(emit_initializer, ast::Initializer, show_initializer);
printer!(emit_array, ast::ArraySpecifier, show_array_spec);
printer!(emit_qualifier, ast::TypeQualifier, show_type_qualifier);
printer!(
    emit_parameter,
    ast::FunctionParameterDeclaration,
    show_function_parameter_declaration
);

pub fn string<'a>(request: &'a Value, field: &str) -> Result<&'a str> {
    request[field]
        .as_str()
        .ok_or_else(|| format!("missing string field {field}"))
}

fn dispatch(request: &Value) -> Result<Value> {
    let op = string(request, "op")?;
    if op == "parse" {
        let unit = parse(string(request, "source")?)?;
        return Ok(
            json!({"tree": value(&unit), "nodes": graph::describe(&unit)?, "source": emit(&unit)}),
        );
    }
    let tree: Value = serde_json::from_str(string(request, "tree")?).map_err(|e| e.to_string())?;
    let unit: ast::TranslationUnit =
        serde_json::from_value(tree.clone()).map_err(|e| e.to_string())?;
    if op == "reflect" {
        return Ok(projection::reflect(&unit));
    }
    if op == "generate" {
        return Ok(json!({"source":emit(&unit)}));
    }
    let changed = edits::edit(request, tree, &unit)?;
    let updated: ast::TranslationUnit =
        serde_json::from_value(changed).map_err(|e| e.to_string())?;
    let source = emit(&updated);
    // A structural edit must still parse as a complete translation unit.
    parse(&source)?;
    Ok(json!({"source":source}))
}

/// All allocations stay in Rust and are released by neurus_glsl_free. Panics never cross the ABI.
#[no_mangle]
pub unsafe extern "C" fn neurus_glsl_request(input: *const c_char) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        if input.is_null() {
            return Err("null GLSL request".to_owned());
        }
        let text = unsafe { CStr::from_ptr(input) }
            .to_str()
            .map_err(|e| e.to_string())?;
        let request: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        dispatch(&request)
    }));
    let response = match result {
        Ok(Ok(data)) => json!({"ok":true,"data":data}),
        Ok(Err(error)) => json!({"ok":false,"error":error}),
        Err(_) => json!({"ok":false,"error":"GLSL parser rejected the request"}),
    };
    CString::new(response.to_string())
        .expect("JSON contains no NUL")
        .into_raw()
}

#[no_mangle]
pub unsafe extern "C" fn neurus_glsl_free(value: *mut c_char) {
    if !value.is_null() {
        drop(unsafe { CString::from_raw(value) });
    }
}
