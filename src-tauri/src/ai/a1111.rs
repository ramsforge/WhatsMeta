use crate::models::{A1111Params, KeyValueEntry};

pub fn parse_a1111(source_location: &str, raw: &str) -> Option<A1111Params> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Standard A1111 parameters almost always end with a line containing "Steps:" and "Sampler:" (or "CFG scale:")
    let lines: Vec<&str> = trimmed.lines().collect();
    let param_line_idx = lines.iter().rposition(|line| {
        let l = line.to_ascii_lowercase();
        l.contains("steps:") && (l.contains("sampler:") || l.contains("cfg scale:") || l.contains("seed:"))
    });

    let neg_idx = lines
        .iter()
        .position(|line| line.trim_start().to_ascii_lowercase().starts_with("negative prompt:"));

    // Require at least the parameter line or explicit Negative prompt marker to identify A1111
    if param_line_idx.is_none() && neg_idx.is_none() {
        return None;
    }

    let body_end = param_line_idx.unwrap_or(lines.len());
    let pos_end = neg_idx.map(|i| i.min(body_end)).unwrap_or(body_end);

    let positive_prompt = lines[..pos_end].join("\n").trim().to_string();

    let negative_prompt = if let Some(ni) = neg_idx {
        if ni < body_end {
            let mut neg_lines = Vec::new();
            let first = lines[ni].trim_start();
            let stripped = first
                .get("Negative prompt:".len()..)
                .unwrap_or("")
                .trim_start();
            neg_lines.push(stripped.to_string());
            for line in &lines[ni + 1..body_end] {
                neg_lines.push((*line).to_string());
            }
            neg_lines.join("\n").trim().to_string()
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    let mut parameters = Vec::new();
    if let Some(p_idx) = param_line_idx {
        let param_str = lines[p_idx..].join(" ");
        for item in split_respecting_quotes_and_braces(&param_str) {
            if let Some((k, v)) = item.split_once(':') {
                let key = k.trim().to_string();
                let val = unquote_if_wrapped(v.trim());
                if !key.is_empty() {
                    parameters.push(KeyValueEntry { key, value: val });
                }
            }
        }
    }

    Some(A1111Params {
        source_location: source_location.to_string(),
        positive_prompt,
        negative_prompt,
        parameters,
        raw_text: trimmed.to_string(),
    })
}

pub fn serialize_a1111(params: &A1111Params) -> String {
    let mut out = String::new();
    if !params.positive_prompt.trim().is_empty() {
        out.push_str(params.positive_prompt.trim());
    }
    if !params.negative_prompt.trim().is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str("Negative prompt: ");
        out.push_str(params.negative_prompt.trim());
    }
    if !params.parameters.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        let formatted: Vec<String> = params
            .parameters
            .iter()
            .filter(|kv| !kv.key.trim().is_empty())
            .map(|kv| {
                let v = kv.value.trim();
                if v.contains(',') || v.contains(':') {
                    if (v.starts_with('"') && v.ends_with('"')) || (v.starts_with('{') && v.ends_with('}')) {
                        format!("{}: {}", kv.key.trim(), v)
                    } else {
                        format!("{}: \"{}\"", kv.key.trim(), v)
                    }
                } else {
                    format!("{}: {}", kv.key.trim(), v)
                }
            })
            .collect();
        out.push_str(&formatted.join(", "));
    }
    out
}

fn split_respecting_quotes_and_braces(input: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut escape = false;
    let mut brace_depth = 0usize;
    let mut bracket_depth = 0usize;

    for ch in input.chars() {
        if escape {
            current.push(ch);
            escape = false;
            continue;
        }
        match ch {
            '\\' if in_quotes => {
                current.push(ch);
                escape = true;
            }
            '"' => {
                in_quotes = !in_quotes;
                current.push(ch);
            }
            '{' if !in_quotes => {
                brace_depth += 1;
                current.push(ch);
            }
            '}' if !in_quotes && brace_depth > 0 => {
                brace_depth -= 1;
                current.push(ch);
            }
            '[' if !in_quotes => {
                bracket_depth += 1;
                current.push(ch);
            }
            ']' if !in_quotes && bracket_depth > 0 => {
                bracket_depth -= 1;
                current.push(ch);
            }
            ',' if !in_quotes && brace_depth == 0 && bracket_depth == 0 => {
                let t = current.trim().to_string();
                if !t.is_empty() {
                    parts.push(t);
                }
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    let tail = current.trim().to_string();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn unquote_if_wrapped(s: &str) -> String {
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}
