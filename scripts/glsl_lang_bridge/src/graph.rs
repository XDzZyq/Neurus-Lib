use crate::{ast, emit_block, emit_expr, emit_external, emit_statement, value, Result};
use serde_json::{json, Value};

fn classify(node: &Value, top_level: bool) -> Option<(String, String, String, bool, bool)> {
    let variant = node["content"].as_object()?.keys().next()?.as_str();
    if [
        "Variable",
        "IntConst",
        "UIntConst",
        "BoolConst",
        "FloatConst",
        "DoubleConst",
        "Unary",
        "Binary",
        "Ternary",
        "Assignment",
        "Bracket",
        "FunCall",
        "Dot",
        "PostInc",
        "PostDec",
        "Comma",
    ]
    .contains(&variant)
    {
        let expr = serde_json::from_value::<ast::Expr>(node.clone()).ok()?;
        let content = &node["content"];
        let variant = content.as_object()?.keys().next()?.as_str();
        let source = emit_expr(&expr);
        let label = match variant {
            "Binary" | "Unary" => content[variant][0]["content"]
                .as_str()
                .unwrap_or(variant)
                .to_owned(),
            "Assignment" => content[variant][1]["content"]
                .as_str()
                .unwrap_or(variant)
                .to_owned(),
            "Variable" | "IntConst" | "UIntConst" | "FloatConst" | "DoubleConst" | "BoolConst" => {
                source.clone()
            }
            "FunCall" => source.split('(').next().unwrap_or("Call").to_owned(),
            _ => variant.to_owned(),
        };
        return Some(("expression".into(), label, source, true, false));
    }
    if ["FunctionDefinition", "Preprocessor"].contains(&variant)
        || (variant == "Declaration" && top_level)
    {
        let external = serde_json::from_value::<ast::ExternalDeclaration>(node.clone()).ok()?;
        let function = matches!(
            external.content,
            ast::ExternalDeclarationData::FunctionDefinition(_)
        );
        let label = match &external.content {
            ast::ExternalDeclarationData::FunctionDefinition(f) => f.prototype.name.to_string(),
            ast::ExternalDeclarationData::Declaration(_) => "Declaration".into(),
            _ => "Directive".into(),
        };
        return Some((
            if function { "function" } else { "declaration" }.into(),
            label,
            emit_external(&external),
            false,
            false,
        ));
    }
    if [
        "Declaration",
        "Expression",
        "Selection",
        "Switch",
        "CaseLabel",
        "Iteration",
        "Jump",
        "Compound",
    ]
    .contains(&variant)
    {
        let statement = serde_json::from_value::<ast::Statement>(node.clone()).ok()?;
        let (kind, label, opaque) = match &statement.content {
            ast::StatementData::Selection(_) => ("if", "If / Else", false),
            ast::StatementData::Iteration(_) | ast::StatementData::Switch(_) => {
                ("code", "Code", true)
            }
            ast::StatementData::Compound(_) => ("block", "Block", false),
            ast::StatementData::Declaration(_) => ("statement", "Declare", false),
            ast::StatementData::Jump(_) => ("statement", "Jump", false),
            _ => ("statement", "Statement", false),
        };
        return Some((
            kind.into(),
            label.into(),
            emit_statement(&statement),
            false,
            opaque,
        ));
    }
    if variant == "statement_list" {
        let block = serde_json::from_value::<ast::CompoundStatement>(node.clone()).ok()?;
        return Some((
            "block".into(),
            "Block".into(),
            emit_block(&block),
            false,
            false,
        ));
    }
    None
}

fn role(path: &str, index: usize) -> String {
    if path.ends_with("/cond") {
        return "condition".into();
    }
    if path.contains("/Binary/") || path.contains("/Assignment/") {
        return if index == 0 { "left" } else { "right" }.into();
    }
    if path.contains("/Ternary/") {
        return ["condition", "true", "false"][index.min(2)].into();
    }
    format!("operand {}", index + 1)
}

fn walk(node: &Value, path: &str, parent: &str, function: &str, nodes: &mut Vec<Value>) {
    // A call's callee is syntax, not an operand socket. Only its arguments are connectable.
    if path.ends_with("/content/FunCall/0") {
        return;
    }
    let description = if node.get("content").is_some() {
        classify(node, parent.is_empty())
    } else {
        None
    };
    let mut owner = parent.to_owned();
    let mut function = function.to_owned();
    let mut index = None;
    if let Some((kind, label, source, expression, opaque)) = description {
        if kind == "function" {
            function = path.to_owned();
        }
        index = Some(nodes.len());
        nodes.push(
            json!({"id":path,"parent":parent,"function":function,"kind":kind,
            "label":label,"source":source,"expression":expression,"inputs":[]}),
        );
        owner = path.to_owned();
        if opaque {
            return;
        }
    }
    let start = nodes.len();
    match node {
        Value::Object(fields) => {
            for (key, child) in fields {
                if key != "span" {
                    walk(child, &format!("{path}/{key}"), &owner, &function, nodes);
                }
            }
        }
        Value::Array(items) => {
            for (i, child) in items.iter().enumerate() {
                walk(child, &format!("{path}/{i}"), &owner, &function, nodes);
            }
        }
        _ => (),
    }
    if let Some(index) = index {
        let children: Vec<Value> = nodes[start..].iter().filter(|child| child["parent"] == owner)
            .enumerate().map(|(i,child)| json!({"name":role(child["id"].as_str().unwrap(),i),"node":child["id"]})).collect();
        nodes[index]["inputs"] = Value::Array(children);
    }
}

pub fn describe(unit: &ast::TranslationUnit) -> Result<Vec<Value>> {
    let mut nodes = Vec::new();
    for (i, node) in value(unit)
        .as_array()
        .ok_or("invalid translation unit")?
        .iter()
        .enumerate()
    {
        walk(node, &format!("/{i}"), "", "", &mut nodes);
    }
    Ok(nodes)
}
