use crate::{ast, emit_array, emit_block, emit_initializer, emit_qualifier, emit_type};
use serde_json::{json, Value};

pub fn integer(expr: &ast::Expr) -> Option<i64> {
    match &expr.content {
        ast::ExprData::IntConst(v) => Some(*v as i64),
        ast::ExprData::UIntConst(v) => Some(*v as i64),
        ast::ExprData::BoolConst(v) => Some(i64::from(*v)),
        ast::ExprData::Unary(op, value) => {
            let v = integer(value)?;
            match op.content {
                ast::UnaryOpData::Add => Some(v),
                ast::UnaryOpData::Minus => v.checked_neg(),
                ast::UnaryOpData::Complement => Some(!v),
                ast::UnaryOpData::Not => Some(i64::from(v == 0)),
                _ => None,
            }
        }
        ast::ExprData::Binary(op, left, right) => {
            let l = integer(left)?;
            let r = integer(right)?;
            match op.content {
                ast::BinaryOpData::Add => l.checked_add(r),
                ast::BinaryOpData::Sub => l.checked_sub(r),
                ast::BinaryOpData::Mult => l.checked_mul(r),
                ast::BinaryOpData::Div => l.checked_div(r),
                ast::BinaryOpData::Mod => l.checked_rem(r),
                ast::BinaryOpData::LShift => l.checked_shl(r.try_into().ok()?),
                ast::BinaryOpData::RShift => l.checked_shr(r.try_into().ok()?),
                ast::BinaryOpData::BitAnd => Some(l & r),
                ast::BinaryOpData::BitOr => Some(l | r),
                ast::BinaryOpData::BitXor => Some(l ^ r),
                _ => None,
            }
        }
        ast::ExprData::Ternary(cond, yes, no) => {
            integer(if integer(cond)? != 0 { yes } else { no })
        }
        _ => None,
    }
}

pub fn qualifiers(q: Option<&ast::TypeQualifier>) -> Value {
    let mut out = json!({});
    if let Some(q) = q {
        out["text"] = json!(emit_qualifier(q));
        for item in &q.qualifiers {
            match &item.content {
                ast::TypeQualifierSpecData::Storage(s) => {
                    out[format!("{:?}", s.content)] = json!(true);
                }
                ast::TypeQualifierSpecData::Interpolation(i) => {
                    out["interpolation"] = json!(format!("{:?}", i.content));
                }
                ast::TypeQualifierSpecData::Layout(layout) => {
                    for id in &layout.ids {
                        if let ast::LayoutQualifierSpecData::Identifier(name, expr) = &id.content {
                            out[name.to_string()] = expr
                                .as_ref()
                                .map(|e| json!(integer(e).unwrap_or(-1)))
                                .unwrap_or(json!(true));
                        }
                    }
                }
                _ => (),
            }
        }
    }
    out
}

fn count(array: Option<&ast::ArraySpecifier>) -> i64 {
    match array.and_then(|a| a.dimensions.first()).map(|d| &d.content) {
        Some(ast::ArraySpecifierDimensionData::ExplicitlySized(e)) => integer(e).unwrap_or(1),
        Some(ast::ArraySpecifierDimensionData::Unsized) => 0,
        _ => 1,
    }
}

fn fields(items: &[ast::StructFieldSpecifier]) -> Vec<Value> {
    let mut out = Vec::new();
    for field in items {
        for id in &field.identifiers {
            let suffix = id.array_spec.as_ref().map(emit_array).unwrap_or_default();
            out.push(
                json!({"name":format!("{}{suffix}", id.ident), "type":emit_type(&field.ty),
                "qualifiers":qualifiers(field.qualifier.as_ref())}),
            );
        }
    }
    out
}

pub fn reflect(unit: &ast::TranslationUnit) -> Value {
    let mut result = json!({"version":0,"extensions":[],"variables":[],"blocks":[],"structs":[],"functions":[],"local_size":{}});
    for external in &unit.0 {
        match &external.content {
            ast::ExternalDeclarationData::Preprocessor(p) => match &p.content {
                ast::PreprocessorData::Version(v) => result["version"] = json!(v.version),
                ast::PreprocessorData::Extension(e) => {
                    if let ast::PreprocessorExtensionNameData::Specific(name) = &e.name.content {
                        result["extensions"]
                            .as_array_mut()
                            .unwrap()
                            .push(json!(name.to_string()));
                    }
                }
                _ => (),
            },
            ast::ExternalDeclarationData::FunctionDefinition(f) => {
                let body = emit_block(&f.statement);
                let body = body
                    .trim()
                    .strip_prefix('{')
                    .unwrap_or(&body)
                    .trim_end()
                    .strip_suffix('}')
                    .unwrap_or(&body)
                    .trim();
                let args:Vec<Value> = f.prototype.parameters.iter().filter_map(|p| match &p.content {
                    ast::FunctionParameterDeclarationData::Named(_,d) => Some(json!({"type":emit_type(&d.ty),"name":format!("{}{}",d.ident.ident,d.ident.array_spec.as_ref().map(emit_array).unwrap_or_default())})),
                    _ => None,
                }).collect();
                result["functions"].as_array_mut().unwrap().push(json!({"name":f.prototype.name.to_string(),"type":emit_type(&f.prototype.ty.ty),"body":body,"args":args}));
            }
            ast::ExternalDeclarationData::Declaration(d) => match &d.content {
                ast::DeclarationData::Block(b) => {
                    result["blocks"].as_array_mut().unwrap().push(json!({"name":b.name.to_string(),
                        "variable":b.identifier.as_ref().map(|id|id.ident.to_string()).unwrap_or_default(),
                        "fields":fields(&b.fields),"qualifiers":qualifiers(Some(&b.qualifier))}));
                }
                ast::DeclarationData::InitDeclaratorList(list) => {
                    let head = &list.head;
                    if let ast::TypeSpecifierNonArrayData::Struct(s) = &head.ty.ty.ty.content {
                        result["structs"].as_array_mut().unwrap().push(json!({"name":s.name.as_ref().map(ToString::to_string).unwrap_or_default(),"fields":fields(&s.fields)}));
                    }
                    let q = qualifiers(head.ty.qualifier.as_ref());
                    if q.get("local_size_x").is_some() {
                        result["local_size"] = q.clone();
                    }
                    let ty = emit_type(&head.ty.ty);
                    let mut add =
                        |name: String,
                         array: Option<&ast::ArraySpecifier>,
                         init: Option<&ast::Initializer>| {
                            result["variables"].as_array_mut().unwrap().push(json!({"name":name,"type":ty,
                            "count":count(array),"value":init.map(emit_initializer).unwrap_or_default(),"qualifiers":q}));
                        };
                    if let Some(name) = &head.name {
                        add(
                            name.to_string(),
                            head.array_specifier.as_ref(),
                            head.initializer.as_ref(),
                        );
                    }
                    for tail in &list.tail {
                        add(
                            tail.ident.ident.to_string(),
                            tail.ident.array_spec.as_ref(),
                            tail.initializer.as_ref(),
                        );
                    }
                }
                ast::DeclarationData::TypeOnly(q) => {
                    let q = qualifiers(Some(q));
                    if q.get("local_size_x").is_some() {
                        result["local_size"] = q;
                    }
                }
                _ => (),
            },
        }
    }
    result
}
