use std::path::Path;

use c2pa::Reader;
use serde_json::Value;

use crate::models::{
    C2paActionSummary, C2paReport, InvokeAiData, KeyValueEntry, MidjourneyData, NovelAiData,
};

pub fn parse_novelai(entries: &[(String, String)]) -> Option<NovelAiData> {
    let mut title = None;
    let mut description = None;
    let mut software = None;
    let mut source = None;
    let mut comment = None;
    let mut raw_fields = Vec::new();

    for (k, v) in entries {
        match k.to_ascii_lowercase().as_str() {
            "title" => title = Some(v.clone()),
            "description" => description = Some(v.clone()),
            "software" => software = Some(v.clone()),
            "source" => source = Some(v.clone()),
            "comment" => comment = Some(v.clone()),
            _ => {}
        }
    }

    let is_novelai = software
        .as_deref()
        .map(|s| s.to_ascii_lowercase().contains("novelai"))
        .unwrap_or(false)
        || source
            .as_deref()
            .map(|s| s.to_ascii_lowercase().contains("novelai"))
            .unwrap_or(false)
        || comment
            .as_deref()
            .and_then(|c| serde_json::from_str::<Value>(c).ok())
            .and_then(|v| {
                let obj = v.as_object()?;
                if obj.contains_key("uc") && (obj.contains_key("steps") || obj.contains_key("scale")) {
                    Some(true)
                } else {
                    None
                }
            })
            .unwrap_or(false);

    if !is_novelai {
        return None;
    }

    if let Some(ref c) = comment {
        if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(c) {
            for (k, v) in map {
                let s = match v {
                    Value::String(st) => st,
                    other => other.to_string(),
                };
                raw_fields.push(KeyValueEntry { key: k, value: s });
            }
        }
    }

    let comment_pretty = comment
        .as_deref()
        .and_then(|c| serde_json::from_str::<Value>(c).ok())
        .and_then(|v| serde_json::to_string_pretty(&v).ok())
        .or(comment);

    Some(NovelAiData {
        title,
        description,
        software,
        source,
        comment_json: comment_pretty,
        raw_fields,
    })
}

pub fn parse_invokeai(entries: &[(String, String)]) -> Option<InvokeAiData> {
    for (k, v) in entries {
        let kl = k.to_ascii_lowercase();
        if matches!(
            kl.as_str(),
            "invokeai_metadata" | "invokeai_workflow" | "sd-metadata" | "dream"
        ) {
            let mut fields = Vec::new();
            let pretty = if let Ok(val) = serde_json::from_str::<Value>(v) {
                if let Some(obj) = val.as_object() {
                    for (fk, fv) in obj {
                        let s = match fv {
                            Value::String(st) => st.clone(),
                            other => other.to_string(),
                        };
                        fields.push(KeyValueEntry {
                            key: fk.clone(),
                            value: s,
                        });
                    }
                }
                serde_json::to_string_pretty(&val).unwrap_or_else(|_| v.clone())
            } else {
                v.clone()
            };

            return Some(InvokeAiData {
                format_kind: k.clone(),
                raw_json: pretty,
                fields,
            });
        }
    }
    None
}

pub fn parse_midjourney(entries: &[(String, String)]) -> Option<MidjourneyData> {
    let mut desc = None;
    let mut author = None;
    let mut creation_time = None;
    let mut software = None;

    for (k, v) in entries {
        match k.to_ascii_lowercase().as_str() {
            "description" | "imagedescription" => desc = Some(v.clone()),
            "author" | "artist" | "creator" => author = Some(v.clone()),
            "creation time" | "creationtime" | "createdate" => creation_time = Some(v.clone()),
            "software" => software = Some(v.clone()),
            _ => {}
        }
    }

    let description = desc?;
    let lower = description.to_ascii_lowercase();
    let has_mj_markers = lower.contains("job id:")
        || lower.contains("--v ")
        || lower.contains("--ar ")
        || lower.contains("--stylize")
        || lower.contains("--niji")
        || software
            .as_deref()
            .map(|s| s.to_ascii_lowercase().contains("midjourney"))
            .unwrap_or(false);

    if !has_mj_markers {
        return None;
    }

    let job_id = extract_job_id(&description);
    let flags: Vec<String> = description
        .split_whitespace()
        .filter(|w| w.starts_with("--"))
        .map(|s| s.to_string())
        .collect();

    Some(MidjourneyData {
        prompt: description,
        job_id,
        author,
        creation_time,
        flags,
    })
}

fn extract_job_id(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let idx = lower.find("job id:")?;
    let after = text[idx + 7..].trim_start();
    let token = after.split_whitespace().next()?;
    let cleaned = token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-');
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_string())
    }
}

pub fn read_c2pa(path: &Path) -> Option<C2paReport> {
    let reader = Reader::from_file(path).ok()?;
    let raw_json = reader.json();
    let parsed: Value = serde_json::from_str(&raw_json).ok()?;

    let active_label = parsed.get("active_manifest").and_then(|v| v.as_str());
    let manifests = parsed.get("manifests").and_then(|v| v.as_object());
    let active_manifest = active_label
        .and_then(|lbl| manifests.and_then(|m| m.get(lbl)))
        .or_else(|| manifests.and_then(|m| m.values().next()));

    let mut active_generator = None;
    let mut claim_generator_info = Vec::new();
    let mut signer_issuer = None;
    let mut signer_subject = None;
    let mut actions = Vec::new();
    let mut ingredients = Vec::new();

    if let Some(m) = active_manifest {
        active_generator = m
            .get("claim_generator")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        if let Some(Value::Array(info_arr)) = m.get("claim_generator_info") {
            for item in info_arr {
                if let Some(name) = item.get("name").and_then(|v| v.as_str()) {
                    let ver = item
                        .get("version")
                        .and_then(|v| v.as_str())
                        .map(|v| format!(" {v}"))
                        .unwrap_or_default();
                    claim_generator_info.push(format!("{name}{ver}"));
                }
            }
        }
        if active_generator.is_none() && !claim_generator_info.is_empty() {
            active_generator = Some(claim_generator_info[0].clone());
        }

        if let Some(sig) = m.get("signature_info") {
            signer_issuer = sig
                .get("issuer")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            signer_subject = sig
                .get("common_name")
                .or_else(|| sig.get("alg"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
        }

        if let Some(Value::Array(assertions)) = m.get("assertions") {
            for a in assertions {
                let label = a.get("label").and_then(|v| v.as_str()).unwrap_or("");
                if label.starts_with("c2pa.actions") {
                    if let Some(Value::Array(act_list)) =
                        a.get("data").and_then(|d| d.get("actions"))
                    {
                        for act in act_list {
                            let action = act
                                .get("action")
                                .and_then(|v| v.as_str())
                                .unwrap_or("unknown")
                                .to_string();
                            let software_agent = act
                                .get("softwareAgent")
                                .and_then(|v| {
                                    v.as_str().map(|s| s.to_string()).or_else(|| {
                                        v.get("name").and_then(|n| n.as_str()).map(|s| s.to_string())
                                    })
                                })
                                .or_else(|| {
                                    act.get("software_agent")
                                        .and_then(|v| v.as_str())
                                        .map(|s| s.to_string())
                                });
                            let digital_source_type = act
                                .get("digitalSourceType")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string());
                            let when = act
                                .get("when")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string());

                            actions.push(C2paActionSummary {
                                action,
                                software_agent,
                                digital_source_type,
                                when,
                            });
                        }
                    }
                }
            }
        }

        if let Some(Value::Array(ings)) = m.get("ingredients") {
            for ing in ings {
                if let Some(t) = ing.get("title").and_then(|v| v.as_str()) {
                    ingredients.push(t.to_string());
                }
            }
        }
    }

    let mut validation_errors = Vec::new();
    let mut validation_state = "Valid".to_string();
    if let Some(Value::Array(statuses)) = parsed.get("validation_status") {
        for st in statuses {
            let code = st.get("code").and_then(|v| v.as_str()).unwrap_or("");
            let expl = st.get("explanation").and_then(|v| v.as_str()).unwrap_or("");
            if !code.is_empty() {
                if code.to_ascii_lowercase().contains("invalid")
                    || code.to_ascii_lowercase().contains("mismatch")
                    || code.to_ascii_lowercase().contains("untrusted")
                {
                    validation_state = "Warning / Untrusted / Modified".to_string();
                }
                validation_errors.push(if expl.is_empty() {
                    code.to_string()
                } else {
                    format!("{code}: {expl}")
                });
            }
        }
    }
    if let Some(state_str) = parsed.get("validation_state").and_then(|v| v.as_str()) {
        validation_state = state_str.to_string();
    }

    let pretty_json = serde_json::to_string_pretty(&parsed).unwrap_or(raw_json);

    Some(C2paReport {
        validation_state,
        validation_errors,
        active_generator,
        claim_generator_info,
        signer_issuer,
        signer_subject,
        actions,
        ingredients,
        raw_manifest_json: pretty_json,
    })
}
