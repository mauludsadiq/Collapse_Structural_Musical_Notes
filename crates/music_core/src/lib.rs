use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest as ShaDigest, Sha256};
use std::{collections::BTreeMap, fs, path::Path};

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

/// Canonical JSON bytes:
/// - objects have keys sorted lexicographically (recursively)
/// - arrays preserve order
/// - numbers are serialized by serde_json (assumes inputs are exact JSON numbers)
/// - UTF-8, no whitespace, no trailing newline
pub fn canonical_json_bytes(v: &Value) -> Result<Vec<u8>> {
    let canon = canonicalize_value(v)?;
    let s = serde_json::to_string(&canon)?;
    Ok(s.into_bytes())
}

fn canonicalize_value(v: &Value) -> Result<Value> {
    match v {
        Value::Object(map) => {
            let mut bt: BTreeMap<String, Value> = BTreeMap::new();
            for (k, vv) in map {
                bt.insert(k.clone(), canonicalize_value(vv)?);
            }
            let mut out = serde_json::Map::new();
            for (k, vv) in bt {
                out.insert(k, vv);
            }
            Ok(Value::Object(out))
        }
        Value::Array(arr) => {
            let mut out = Vec::with_capacity(arr.len());
            for vv in arr {
                out.push(canonicalize_value(vv)?);
            }
            Ok(Value::Array(out))
        }
        _ => Ok(v.clone()),
    }
}

pub fn read_json(path: &Path) -> Result<Value> {
    let bytes = fs::read(path)?;
    let v: Value = serde_json::from_slice(&bytes)?;
    Ok(v)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HashDigest {
    pub algo: String,
    pub hex: String,
}

impl HashDigest {
    pub fn sha256(bytes: &[u8]) -> Self {
        Self {
            algo: "sha256".to_string(),
            hex: sha256_hex(bytes),
        }
    }
    pub fn prefixed(&self) -> String {
        format!("{}:{}", self.algo, self.hex)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: u32,
    pub name: String,
    pub pitch_class: String,
    pub octave: i32,
    pub accidental: String,
    pub midi_note: u8,
    pub frequency_hz: f64,
    pub interval_class: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteInventory {
    pub version: String,
    pub tuning: Tuning,
    pub notes: Vec<Note>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tuning {
    pub system: String,
    pub A4_hz: f64,
}

pub fn load_note_inventory(path: &Path) -> Result<NoteInventory> {
    let v = read_json(path)?;
    let inv: NoteInventory = serde_json::from_value(v)?;
    validate_note_inventory(&inv)?;
    Ok(inv)
}

pub fn validate_note_inventory(inv: &NoteInventory) -> Result<()> {
    if inv.version.trim().is_empty() {
        return Err(anyhow!("note inventory: missing version"));
    }
    if inv.tuning.system != "equal_temperament" {
        return Err(anyhow!("note inventory: only equal_temperament supported in v0.1.0"));
    }
    if !(400.0..=480.0).contains(&inv.tuning.A4_hz) {
        return Err(anyhow!("note inventory: A4_hz out of supported range [400,480]"));
    }

    // deterministic uniqueness constraints
    let mut seen_name = std::collections::BTreeSet::new();
    let mut seen_midi = std::collections::BTreeSet::new();

    for n in &inv.notes {
        if n.name.trim().is_empty() {
            return Err(anyhow!("note inventory: note has empty name (id={})", n.id));
        }
        if !seen_name.insert(n.name.clone()) {
            return Err(anyhow!("note inventory: duplicate note name {}", n.name));
        }
        if !seen_midi.insert(n.midi_note) {
            return Err(anyhow!("note inventory: duplicate midi_note {}", n.midi_note));
        }
        if n.midi_note > 127 {
            return Err(anyhow!("note inventory: midi_note out of range {}", n.midi_note));
        }
        if n.interval_class != (n.midi_note % 12) {
            return Err(anyhow!("note inventory: interval_class mismatch for {}", n.name));
        }
        // equal temperament frequency check within loose tolerance
        let expected = inv.tuning.A4_hz * 2f64.powf((n.midi_note as f64 - 69.0) / 12.0);
        let rel = ((n.frequency_hz - expected) / expected).abs();
        if rel > 1e-4 {
            return Err(anyhow!(
                "note inventory: frequency mismatch for {} (got {}, expected {})",
                n.name,
                n.frequency_hz,
                expected
            ));
        }
    }
    Ok(())
}

pub fn digest_json_file(path: &Path) -> Result<HashDigest> {
    let v = read_json(path)?;
    let bytes = canonical_json_bytes(&v)?;
    Ok(HashDigest::sha256(&bytes))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceStep {
    pub step: u64,
    pub op: String,
    pub args: Value,
    pub pre: Value,
    pub post: Value,
    pub step_digest: String,
}

pub fn step_digest(step: u64, op: &str, args: &Value, pre: &Value, post: &Value) -> Result<String> {
    // canonicalize the step object, then sha256
    let step_obj = serde_json::json!({
        "step": step,
        "op": op,
        "args": args,
        "pre": pre,
        "post": post
    });
    let bytes = canonical_json_bytes(&step_obj)?;
    Ok(HashDigest::sha256(&bytes).hex)
}

pub fn chain_hash(step_digests_hex: &[String]) -> String {
    let mut h = Sha256::new();
    for d in step_digests_hex {
        h.update(d.as_bytes());
        h.update(b"\n");
    }
    hex::encode(h.finalize())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunResult {
    pub verdict: String,
    pub layer: String,
    pub started_at_utc: String,
    pub note_schema_digest: String,
    pub note_inventory_digest: String,
    pub universe_digest: String,
    pub count: u64,
    pub trace_chain_hash: String,
}

pub fn now_utc_rfc3339() -> String {
    let now: DateTime<Utc> = Utc::now();
    now.to_rfc3339()
}

/// NOTE layer universe digest v1:
/// sha256("note_universe_v1" || schema_digest || inventory_digest)
pub fn note_universe_digest(schema_digest: &HashDigest, inventory_digest: &HashDigest) -> HashDigest {
    let mut h = Sha256::new();
    h.update(b"note_universe_v1\0");
    h.update(schema_digest.hex.as_bytes());
    h.update(b"\0");
    h.update(inventory_digest.hex.as_bytes());
    HashDigest {
        algo: "sha256".to_string(),
        hex: hex::encode(h.finalize()),
    }
}

// small internal hex helper (kept here to avoid external dependency drift)
mod hex {
    pub fn encode(bytes: impl AsRef<[u8]>) -> String {
        const LUT: &[u8; 16] = b"0123456789abcdef";
        let b = bytes.as_ref();
        let mut out = Vec::with_capacity(b.len() * 2);
        for &x in b {
            out.push(LUT[(x >> 4) as usize]);
            out.push(LUT[(x & 0x0f) as usize]);
        }
        unsafe { String::from_utf8_unchecked(out) }
    }
}
