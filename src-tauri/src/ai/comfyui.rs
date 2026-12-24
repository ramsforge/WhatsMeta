use std::collections::BTreeSet;

use serde_json::Value;

use crate::models::{ComfyUiData, SamplerSummary};

pub fn parse_comfyui(
    source_location: &str,
    prompt_raw: Option<&str>,
    workflow_raw: Option<&str>,
) -> Option<ComfyUiData> {
    let prompt_val = prompt_raw.and_then(|s| serde_json::from_str::<Value>(s).ok());
    let workflow_val = workflow_raw.and_then(|s| serde_json::from_str::<Value>(s).ok());

    if prompt_val.is_none() && workflow_val.is_none() {
        return None;
    }

    let mut models = BTreeSet::new();
    let mut loras = BTreeSet::new();
    let mut pos_prompts = BTreeSet::new();
    let mut neg_prompts = BTreeSet::new();
    let mut samplers = Vec::new();

    if let Some(Value::Object(nodes)) = prompt_val.as_ref() {
        let mut positive_node_ids = BTreeSet::new();
        let mut negative_node_ids = BTreeSet::new();

        // First pass: find samplers and trace positive/negative links
        for (node_id, node_val) in nodes {
            let class_type = node_val
                .get("class_type")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let inputs = node_val.get("inputs").and_then(|v| v.as_object());

            if class_type.to_ascii_lowercase().contains("sampler") {
                if let Some(inp) = inputs {
                    if let Some(pos_ref) = extract_link_node_id(inp.get("positive")) {
                        positive_node_ids.insert(pos_ref);
                    }
                    if let Some(neg_ref) = extract_link_node_id(inp.get("negative")) {
                        negative_node_ids.insert(neg_ref);
                    }
                    samplers.push(SamplerSummary {
                        node_id: node_id.clone(),
                        sampler: val_as_string(inp.get("sampler_name")),
                        scheduler: val_as_string(inp.get("scheduler")),
                        steps: val_as_string(inp.get("steps")),
                        cfg: val_as_string(inp.get("cfg")),
                        seed: val_as_string(inp.get("seed").or_else(|| inp.get("noise_seed"))),
                    });
                }
            }
        }

        // Second pass: extract models, LoRAs, and text prompts
        for (node_id, node_val) in nodes {
            let class_type = node_val
                .get("class_type")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let lower = class_type.to_ascii_lowercase();
            let Some(inp) = node_val.get("inputs").and_then(|v| v.as_object()) else {
                continue;
            };

            for key in ["ckpt_name", "unet_name", "model_name", "diffusion_model"] {
                if let Some(v) = val_as_string(inp.get(key)) {
                    models.insert(v);
                }
            }

            if lower.contains("lora") {
                if let Some(name) = val_as_string(inp.get("lora_name")) {
                    let strength = val_as_string(inp.get("strength_model"))
                        .map(|s| format!(" (strength: {s})"))
                        .unwrap_or_default();
                    loras.insert(format!("{name}{strength}"));
                }
                for (k, v) in inp {
                    if k.starts_with("lora_") && k != "lora_name" {
                        if let Some(obj) = v.as_object() {
                            if obj.get("on").and_then(|b| b.as_bool()).unwrap_or(true) {
                                if let Some(lora_file) = val_as_string(obj.get("lora")) {
                                    let s = val_as_string(obj.get("strength")).unwrap_or_default();
                                    loras.insert(if s.is_empty() {
                                        lora_file
                                    } else {
                                        format!("{lora_file} ({s})")
                                    });
                                }
                            }
                        }
                    }
                }
            }

            if lower.contains("cliptextencode") || lower.contains("text") {
                for key in ["text", "clip_l", "t5xxl", "string", "prompt"] {
                    if let Some(txt) = val_as_string(inp.get(key)) {
                        let cleaned = txt.trim();
                        if !cleaned.is_empty() {
                            if negative_node_ids.contains(node_id) {
                                neg_prompts.insert(cleaned.to_string());
                            } else if positive_node_ids.contains(node_id) || negative_node_ids.is_empty() {
                                pos_prompts.insert(cleaned.to_string());
                            } else {
                                pos_prompts.insert(cleaned.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    // Fallback extraction from workflow nodes if prompt graph wasn't present
    if let Some(Value::Object(wf)) = workflow_val.as_ref() {
        if let Some(Value::Array(wf_nodes)) = wf.get("nodes") {
            if pos_prompts.is_empty() && models.is_empty() {
                for node in wf_nodes {
                    let ty = node.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    if ty.to_ascii_lowercase().contains("checkpoint") || ty.to_ascii_lowercase().contains("unet") {
                        if let Some(Value::Array(widgets)) = node.get("widgets_values") {
                            if let Some(first) = widgets.first().and_then(|v| v.as_str()) {
                                models.insert(first.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    Some(ComfyUiData {
        source_location: source_location.to_string(),
        prompt_json: prompt_val.map(|v| serde_json::to_string_pretty(&v).unwrap_or_default()),
        workflow_json: workflow_val.map(|v| serde_json::to_string_pretty(&v).unwrap_or_default()),
        extracted_models: models.into_iter().collect(),
        extracted_loras: loras.into_iter().collect(),
        extracted_positive_prompts: pos_prompts.into_iter().collect(),
        extracted_negative_prompts: neg_prompts.into_iter().collect(),
        extracted_samplers: samplers,
    })
}

fn extract_link_node_id(v: Option<&Value>) -> Option<String> {
    let arr = v?.as_array()?;
    let first = arr.first()?;
    if let Some(s) = first.as_str() {
        Some(s.to_string())
    } else {
        first.as_u64().map(|n| n.to_string())
    }
}

fn val_as_string(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}
