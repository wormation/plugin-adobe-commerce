//! Strict, bounded CSV input for the SaaS JSON import endpoint.
use super::{Error, Params, Result};
use crate::client::HTTP_BODY_LIMIT;
use serde_json::{Map, Value};
use std::collections::HashSet;

pub(super) fn rows(p: &Params, text: &str) -> Result<Value> {
    for (key, default) in [
        ("multiValueSeparator", ","),
        ("emptyValueConstant", "__EMPTY__VALUE__"),
        ("imagesFileDir", ""),
    ] {
        if p.text_raw(key)?.is_some_and(|v| v != default) {
            return Err(Error::Config(format!(
                "SaaS CSV requires the default {key}"
            )));
        }
    }
    let separator = p.text_raw("fieldSeparator")?.unwrap_or_else(|| ",".into());
    if separator.len() != 1 || matches!(separator.as_str(), "\"" | "\r" | "\n" | "\0") {
        return Err(Error::Config(
            "Use one ASCII field separator other than a quote or line break".into(),
        ));
    }
    if text.len() > HTTP_BODY_LIMIT {
        return Err(Error::Config(
            "Split CSV input into smaller files (2 MiB maximum)".into(),
        ));
    }
    let separator = separator.as_bytes()[0] as char;
    let mut chars = text
        .strip_prefix('\u{feff}')
        .unwrap_or(text)
        .chars()
        .peekable();
    let mut header = Vec::new();
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    let mut bytes = 0;
    while chars.peek().is_some() {
        let first = header.is_empty();
        let mut row = Map::new();
        let invalid = || {
            Error::Config(format!(
                "Invalid CSV at record {}",
                if first { 1 } else { rows.len() + 2 }
            ))
        };
        loop {
            let mut field = String::new();
            if chars.next_if_eq(&'"').is_some() {
                loop {
                    let ch = chars.next().ok_or_else(invalid)?;
                    if ch == '"' && chars.next_if_eq(&'"').is_none() {
                        break;
                    }
                    field.push(ch);
                }
            } else {
                while let Some(ch) =
                    chars.next_if(|&c| c != separator && !matches!(c, '\r' | '\n' | '"'))
                {
                    field.push(ch);
                }
            }
            if first {
                if header.len() >= 4096 {
                    return Err(Error::Config("SaaS CSV supports up to 4096 columns".into()));
                }
                if field.trim().is_empty() || !seen.insert(field.clone()) {
                    return Err(Error::Config(
                        "CSV requires unique, nonempty headers".into(),
                    ));
                }
                header.push(field);
            } else {
                let key = header.get(row.len()).ok_or_else(invalid)?;
                // Bound expansion from repeating a long header for every row.
                // The client checks the exact encoded size including escapes.
                bytes += key.len() + field.len() + 6;
                if bytes > HTTP_BODY_LIMIT {
                    return Err(Error::Config(
                        "CSV expands beyond the 2 MiB JSON limit".into(),
                    ));
                }
                row.insert(key.clone(), Value::String(field));
            }
            match chars.next() {
                Some(c) if c == separator => continue,
                Some('\r') => {
                    chars.next_if_eq(&'\n');
                }
                Some('\n') | None => {}
                _ => return Err(invalid()),
            }
            break;
        }
        if !first {
            if row.len() != header.len() {
                return Err(invalid());
            }
            rows.push(Value::Object(row));
        }
    }
    if rows.is_empty() {
        return Err(Error::Config(
            "CSV requires a header and at least one data row".into(),
        ));
    }
    Ok(Value::Array(rows))
}
