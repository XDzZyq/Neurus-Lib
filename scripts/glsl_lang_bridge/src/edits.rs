use crate::{ast, emit, graph, parse, string, value, Result};
use glsl_lang::parse::{DefaultParse, IntoParseBuilderExt, ParseOptions};
use serde_json::Value;

fn normalized(mut v: Value) -> Value {
    match &mut v {
        Value::Object(map) => {
            map.remove("span");
            for child in map.values_mut() {
                *child = normalized(child.take());
            }
        }
        Value::Array(array) => {
            for child in array {
                *child = normalized(child.take());
            }
        }
        _ => (),
    }
    v
}

fn same(a: &Value, b: &Value) -> bool {
    normalized(a.clone()) == normalized(b.clone())
}

fn external_key(v: &Value) -> String {
    if let Ok(external) = serde_json::from_value::<ast::ExternalDeclaration>(v.clone()) {
        match &external.content {
            ast::ExternalDeclarationData::FunctionDefinition(f) => {
                let types: Vec<String> = f
                    .prototype
                    .parameters
                    .iter()
                    .map(|p| match &p.content {
                        ast::FunctionParameterDeclarationData::Named(_, d) => {
                            crate::emit_type(&d.ty)
                        }
                        ast::FunctionParameterDeclarationData::Unnamed(_, t) => crate::emit_type(t),
                    })
                    .collect();
                return format!("function:{}:{types:?}", f.prototype.name);
            }
            ast::ExternalDeclarationData::Declaration(d) => match &d.content {
                ast::DeclarationData::Block(b)
                    if crate::projection::qualifiers(Some(&b.qualifier))["push_constant"]
                        == true =>
                {
                    return "block:push_constant".into()
                }
                ast::DeclarationData::InitDeclaratorList(l) => {
                    if let Some(name) = &l.head.name {
                        return format!("variable:{name}");
                    }
                    if let ast::TypeSpecifierNonArrayData::Struct(s) = &l.head.ty.ty.ty.content {
                        return format!(
                            "struct:{}",
                            s.name.as_ref().map(ToString::to_string).unwrap_or_default()
                        );
                    }
                }
                _ => (),
            },
            ast::ExternalDeclarationData::Preprocessor(p) => {
                if let ast::PreprocessorData::Extension(e) = &p.content {
                    return format!("extension:{:?}", e.name.content);
                }
            }
        }
    }
    let c = &v["content"];
    if let Some(f) = c.get("FunctionDefinition") {
        let p = &f["content"]["prototype"]["content"];
        return format!(
            "function:{}:{}",
            p["name"]["content"],
            normalized(p["parameters"].clone())
        );
    }
    if let Some(d) = c.get("Declaration") {
        let c = &d["content"];
        if let Some(b) = c.get("Block") {
            return format!("block:{}", b["content"]["name"]["content"]);
        }
        if let Some(l) = c.get("InitDeclaratorList") {
            let h = &l["content"]["head"]["content"];
            return format!(
                "variable:{}:{}",
                h["name"],
                if h["name"].is_null() {
                    normalized(h["ty"].clone()).to_string()
                } else {
                    String::new()
                }
            );
        }
        return format!(
            "declaration:{}",
            c.as_object()
                .and_then(|o| o.keys().next())
                .map(String::as_str)
                .unwrap_or("")
        );
    }
    let p = &c["Preprocessor"]["content"];
    format!(
        "directive:{}",
        p.as_object()
            .and_then(|o| o.keys().next())
            .map(String::as_str)
            .unwrap_or("")
    )
}

fn array_key(v: &Value) -> Option<String> {
    let c = v.get("content")?;
    if let Some(i) = c.get("Identifier") {
        return Some(format!("layout:{}", i[0]["content"]));
    }
    if c.get("Layout").is_some() {
        return Some("Layout".into());
    }
    if c.get("Storage").is_some() {
        return Some(format!("Storage:{}", c["Storage"]["content"]));
    }
    if c.get("Interpolation").is_some() {
        return Some("Interpolation".into());
    }
    if c.get("Precision").is_some() {
        return Some("Precision".into());
    }
    if let Some(kind) = c.as_str() {
        return Some(kind.into());
    }
    None
}

// Apply only changes represented by the compatibility projection. Unchanged AST fields survive.
fn patch(original: &mut Value, before: &Value, after: &Value) {
    if same(before, after) {
        return;
    }
    match (original, before, after) {
        (Value::Object(o), Value::Object(b), Value::Object(a)) => {
            for (key, new) in a {
                if key == "span" {
                    continue;
                }
                match (o.get_mut(key), b.get(key)) {
                    (Some(old), Some(previous)) => patch(old, previous, new),
                    _ => {
                        o.insert(key.clone(), new.clone());
                    }
                }
            }
            for key in b.keys() {
                if key != "span" && !a.contains_key(key) {
                    o.remove(key);
                }
            }
        }
        (Value::Array(o), Value::Array(b), Value::Array(a))
            if !b.is_empty() && b.iter().chain(a).all(|v| array_key(v).is_some()) =>
        {
            for previous in b {
                let key = array_key(previous);
                if let Some(index) = o.iter().position(|v| array_key(v) == key) {
                    if let Some(new) = a.iter().find(|v| array_key(v) == key) {
                        patch(&mut o[index], previous, new);
                    } else {
                        o.remove(index);
                    }
                }
            }
            for new in a {
                if !b.iter().any(|v| array_key(v) == array_key(new)) {
                    o.push(new.clone());
                }
            }
        }
        (Value::Array(o), Value::Array(b), Value::Array(a)) if b.len() == a.len() => {
            for (i, (previous, new)) in b.iter().zip(a).enumerate() {
                let index = array_key(previous)
                    .and_then(|k| o.iter().position(|x| array_key(x).as_ref() == Some(&k)))
                    .unwrap_or(i);
                if let Some(old) = o.get_mut(index) {
                    patch(old, previous, new);
                }
            }
        }
        (old, _, new) => *old = new.clone(),
    }
}

fn merge(mut tree: Value, before: &str, after: &str) -> Result<Value> {
    let before = value(&parse(before)?);
    let after = value(&parse(after)?);
    let b = before.as_array().unwrap();
    let a = after.as_array().unwrap();
    let out = tree.as_array_mut().unwrap();
    // Match unchanged semantic identities first, then positional renames within a category.
    let mut consumed = vec![false; a.len()];
    for (i, old) in b.iter().enumerate() {
        let key = external_key(old);
        let replacement = a
            .iter()
            .enumerate()
            .find(|(j, v)| !consumed[*j] && external_key(v) == key)
            .or_else(|| {
                a.get(i)
                    .filter(|v| {
                        !consumed[i]
                            && !b.iter().any(|old| external_key(old) == external_key(v))
                            && external_key(v).split(':').next() == key.split(':').next()
                    })
                    .map(|v| (i, v))
            });
        let target = out.iter().position(|v| external_key(v) == key);
        if let Some((j, new)) = replacement {
            consumed[j] = true;
            if let Some(index) = target {
                patch(&mut out[index], old, new);
            } else if !same(old, new) {
                return Err("structure edit cannot identify the original declaration; edit its AST node instead".into());
            }
        } else if let Some(index) = target {
            out.remove(index);
        }
    }
    for (i, new) in a.iter().enumerate() {
        if !consumed[i] {
            out.push(new.clone());
        }
    }
    Ok(tree)
}

fn lvalue(v: &Value) -> bool {
    let c = &v["content"];
    c.get("Variable").is_some()
        || c.get("Dot").map(|a| lvalue(&a[0])).unwrap_or(false)
        || c.get("Bracket").map(|a| lvalue(&a[0])).unwrap_or(false)
}

fn pure(v: &Value) -> bool {
    if let Some(c) = v.get("content") {
        if let Some(o) = c.as_object() {
            if o.keys()
                .any(|k| ["Assignment", "PostInc", "PostDec"].contains(&k.as_str()))
            {
                return false;
            }
            if let Some(call) = o.get("FunCall") {
                // Constructors cannot write through out parameters; arbitrary calls can.
                if call[0]["content"].get("TypeSpecifier").is_none() {
                    return false;
                }
            }
            if let Some(u) = o.get("Unary") {
                if ["Inc", "Dec"].contains(&u[0]["content"].as_str().unwrap_or("")) {
                    return false;
                }
            }
        }
    }
    match v {
        Value::Object(o) => o
            .iter()
            .filter(|(k, _)| k.as_str() != "span")
            .all(|(_, v)| pure(v)),
        Value::Array(a) => a.iter().all(pure),
        _ => true,
    }
}

pub fn edit(request: &Value, mut tree: Value, unit: &ast::TranslationUnit) -> Result<Value> {
    let op = string(request, "op")?;
    if op == "merge" {
        return merge(tree, string(request, "before")?, string(request, "after")?);
    }
    let nodes = graph::describe(unit)?;
    if op == "connect" {
        let source = string(request, "sourceNode")?;
        let target = string(request, "targetNode")?;
        let s = nodes
            .iter()
            .find(|n| n["id"] == source)
            .ok_or("unknown source node")?;
        let t = nodes
            .iter()
            .find(|n| n["id"] == target)
            .ok_or("unknown target node")?;
        if s["expression"] != true || s["function"] == "" || s["function"] != t["function"] {
            return Err("connections require expressions in the same function".into());
        }
        let index = request["input"].as_u64().ok_or("invalid input index")? as usize;
        let input = t["inputs"][index]["node"]
            .as_str()
            .ok_or("unknown operand")?;
        let operand = tree.pointer(input).ok_or("unknown operand")?;
        if serde_json::from_value::<ast::Expr>(operand.clone()).is_err() {
            return Err("only expression operands can be connected".into());
        }
        if target == source || target.starts_with(&format!("{source}/")) {
            return Err("connection would create a cycle".into());
        }
        let replacement = tree.pointer(source).ok_or("unknown source")?.clone();
        if !pure(&replacement) {
            return Err("connection would duplicate an expression with possible side effects; edit the expression instead".into());
        }
        let requires_lvalue = input.ends_with("/Assignment/0")
            || input.ends_with("/PostInc")
            || input.ends_with("/PostDec")
            || (input.ends_with("/Unary/1")
                && ["Inc", "Dec"].contains(
                    &tree.pointer(target).unwrap()["content"]["Unary"][0]["content"]
                        .as_str()
                        .unwrap_or(""),
                ));
        if requires_lvalue && !lvalue(&replacement) {
            return Err("assignment and increment operands require an lvalue".into());
        }
        *tree.pointer_mut(input).unwrap() = replacement;
        return Ok(tree);
    }
    let options = ParseOptions {
        target_vulkan: true,
        default_version: 450,
        ..Default::default()
    };
    let source = emit(unit);
    let (_, context, _) =
        <ast::TranslationUnit as DefaultParse>::parse_with_options(&source, &options)
            .map_err(|e| e.to_string())?;
    if op == "append" {
        let parent = string(request, "parent")?;
        let source = string(request, "source")?;
        if parent.is_empty() {
            let (mut extra, _, lexer) = source
                .builder::<ast::TranslationUnit>()
                .opts(&options)
                .context(&context)
                .parse()
                .map_err(|e| e.to_string())?;
            lexer.into_directives().inject(&mut extra);
            tree.as_array_mut()
                .unwrap()
                .extend(value(&extra).as_array().unwrap().iter().cloned());
        } else {
            let n = nodes
                .iter()
                .find(|n| n["id"] == parent)
                .ok_or("unknown parent")?;
            let mut path = parent.to_owned();
            if n["kind"] == "function" {
                path.push_str("/content/FunctionDefinition/content/statement");
            }
            if tree.pointer(&format!("{path}/content/Compound")).is_some() {
                path.push_str("/content/Compound");
            }
            path.push_str("/content/statement_list");
            let wrapped = format!("{{{source}}}");
            let (statement, _, _) = wrapped
                .as_str()
                .builder::<ast::Statement>()
                .opts(&options)
                .context(&context)
                .parse()
                .map_err(|e| e.to_string())?;
            let ast::StatementData::Compound(block) = statement.content else {
                return Err("expected block".into());
            };
            tree.pointer_mut(&path)
                .and_then(Value::as_array_mut)
                .ok_or("append requires a function or block")?
                .extend(block.statement_list.iter().map(value));
        }
        return Ok(tree);
    }
    let id = string(request, "node")?;
    let node = nodes
        .iter()
        .find(|n| n["id"] == id)
        .ok_or("unknown AST node")?;
    let original = tree.pointer(id).ok_or("invalid node path")?.clone();
    let (parent, index) = id.rsplit_once('/').ok_or("invalid node path")?;
    let top = parent.is_empty();
    if op == "remove" {
        if !top && !parent.ends_with("/statement_list") {
            return Err("remove requires a declaration or a statement in a block".into());
        }
        let index: usize = index.parse().map_err(|_| "invalid statement index")?;
        tree.pointer_mut(parent)
            .and_then(Value::as_array_mut)
            .ok_or("invalid statement list")?
            .remove(index);
        return Ok(tree);
    }
    if op != "replace" {
        return Err("unknown AST edit".into());
    }
    let source = string(request, "source")?;
    let replacement = if top {
        let (mut parsed, _, lexer) = source
            .builder::<ast::TranslationUnit>()
            .opts(&options)
            .context(&context)
            .parse()
            .map_err(|e| e.to_string())?;
        lexer.into_directives().inject(&mut parsed);
        if parsed.0.len() != 1 {
            return Err("replacement requires exactly one declaration or function".into());
        }
        value(&parsed.0[0])
    } else if node["expression"] == true {
        let (parsed, _, _) = source
            .builder::<ast::Expr>()
            .opts(&options)
            .context(&context)
            .parse()
            .map_err(|e| e.to_string())?;
        value(&parsed)
    } else {
        let (parsed, _, _) = source
            .builder::<ast::Statement>()
            .opts(&options)
            .context(&context)
            .parse()
            .map_err(|e| e.to_string())?;
        if serde_json::from_value::<ast::CompoundStatement>(original).is_ok() {
            let ast::StatementData::Compound(block) = parsed.content else {
                return Err("replacement requires a compound block".into());
            };
            value(&block)
        } else {
            value(&parsed)
        }
    };
    *tree.pointer_mut(id).unwrap() = replacement;
    Ok(tree)
}
