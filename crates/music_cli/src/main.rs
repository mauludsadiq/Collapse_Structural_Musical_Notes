use anyhow::{anyhow, Result};
use clap::{Parser, Subcommand};
use music_core::{
    chain_hash, digest_json_file, load_note_inventory, now_utc_rfc3339, note_universe_digest,
    step_digest, RunResult, TraceStep,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{fs, path::{Path, PathBuf}};

#[derive(Parser, Debug)]
#[command(name="collapse-music")]
#[command(about="Collapse Structural Musical Notes - deterministic, digest-anchored music primitives", long_about=None)]
struct Cli {
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Validate NOTE universe JSONs and emit a deterministic run/ trace
    NoteValidate {
        /// universe directory (contains note_feature_schema_v1.json and note_inventory_v1.json)
        #[arg(long, default_value="universe")]
        universe_dir: PathBuf,
        /// output runs directory
        #[arg(long, default_value="runs")]
        runs_dir: PathBuf,
    },

    /// Render a simple melody JSON (examples/*.json) to WAV (and a run trace)
    Render {
        /// melody JSON path
        #[arg(long)]
        melody: PathBuf,
        /// universe directory (for note lookup)
        #[arg(long, default_value="universe")]
        universe_dir: PathBuf,
        /// output wav path
        #[arg(long, default_value="out.wav")]
        out_wav: PathBuf,
        /// runs directory
        #[arg(long, default_value="runs")]
        runs_dir: PathBuf,
        /// sample rate
        #[arg(long, default_value_t=44100)]
        sample_rate: u32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MelodyV1 {
    version: String,
    title: String,
    a4_hz: f64,
    bpm: u32,
    events: Vec<MelEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MelEvent {
    note: String,
    dur_beats: f64,
}

fn ensure_dir(p: &Path) -> Result<()> {
    fs::create_dir_all(p)?;
    Ok(())
}

fn run_dir(runs_dir: &Path) -> Result<PathBuf> {
    let ts = chrono::Utc::now().format("%Y%m%d_%H%M%SZ").to_string();
    let p = runs_dir.join(ts);
    ensure_dir(&p)?;
    Ok(p)
}

fn write_trace(run_dir: &Path, steps: &[TraceStep]) -> Result<String> {
    let mut out = String::new();
    let mut digests: Vec<String> = Vec::with_capacity(steps.len());
    for s in steps {
        let line = serde_json::to_string(s)?;
        out.push_str(&line);
        out.push('\n');
        digests.push(s.step_digest.clone());
    }
    fs::write(run_dir.join("trace.ndjson"), out.as_bytes())?;
    Ok(chain_hash(&digests))
}

fn cmd_note_validate(universe_dir: &Path, runs_dir: &Path) -> Result<()> {
    ensure_dir(runs_dir)?;
    let run = run_dir(runs_dir)?;

    let schema_path = universe_dir.join("note_feature_schema_v1.json");
    let inv_path = universe_dir.join("note_inventory_v1.json");

    let schema_digest = digest_json_file(&schema_path)?;
    let inv_digest = digest_json_file(&inv_path)?;

    // parse + validate inventory
    let inv = load_note_inventory(&inv_path)?;
    let universe_digest = note_universe_digest(&schema_digest, &inv_digest);

    let mut steps: Vec<TraceStep> = Vec::new();

    // step 0: load schema
    let args0 = json!({"path": schema_path.to_string_lossy()});
    let pre0 = json!({});
    let post0 = json!({"schema_digest": schema_digest.prefixed()});
    let d0 = step_digest(0, "LOAD_NOTE_SCHEMA", &args0, &pre0, &post0)?;
    steps.push(TraceStep{ step:0, op:"LOAD_NOTE_SCHEMA".into(), args:args0, pre:pre0, post:post0, step_digest:d0 });

    // step 1: load inventory
    let args1 = json!({"path": inv_path.to_string_lossy()});
    let pre1 = json!({"schema_digest": schema_digest.prefixed()});
    let post1 = json!({"inventory_digest": inv_digest.prefixed(), "count": inv.notes.len()});
    let d1 = step_digest(1, "LOAD_NOTE_INVENTORY", &args1, &pre1, &post1)?;
    steps.push(TraceStep{ step:1, op:"LOAD_NOTE_INVENTORY".into(), args:args1, pre:pre1, post:post1, step_digest:d1 });

    // step 2: finalize universe digest
    let args2 = json!({"layer":"NOTE"});
    let pre2 = json!({"schema_digest": schema_digest.prefixed(), "inventory_digest": inv_digest.prefixed()});
    let post2 = json!({"universe_digest": universe_digest.prefixed()});
    let d2 = step_digest(2, "FINALIZE_NOTE_UNIVERSE", &args2, &pre2, &post2)?;
    steps.push(TraceStep{ step:2, op:"FINALIZE_NOTE_UNIVERSE".into(), args:args2, pre:pre2, post:post2, step_digest:d2 });

    let chain = write_trace(&run, &steps)?;

    let result = RunResult {
        verdict: "OK".into(),
        layer: "NOTE".into(),
        started_at_utc: now_utc_rfc3339(),
        note_schema_digest: schema_digest.prefixed(),
        note_inventory_digest: inv_digest.prefixed(),
        universe_digest: universe_digest.prefixed(),
        count: inv.notes.len() as u64,
        trace_chain_hash: format!("sha256:{}", chain),
    };
    fs::write(run.join("result.json"), serde_json::to_vec_pretty(&result)?)?;

    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

fn sine(f: f64, t: f64) -> f64 {
    (2.0 * std::f64::consts::PI * f * t).sin()
}

fn render_wav(out: &Path, samples: &[i16], sample_rate: u32) -> Result<()> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(out, spec)?;
    for &s in samples {
        w.write_sample(s)?;
    }
    w.finalize()?;
    Ok(())
}

fn cmd_render(melody_path: &Path, universe_dir: &Path, out_wav: &Path, runs_dir: &Path, sample_rate: u32) -> Result<()> {
    ensure_dir(runs_dir)?;
    let run = run_dir(runs_dir)?;
    if let Some(parent) = out_wav.parent() { ensure_dir(parent)?; }

    let schema_path = universe_dir.join("note_feature_schema_v1.json");
    let inv_path = universe_dir.join("note_inventory_v1.json");

    let schema_digest = digest_json_file(&schema_path)?;
    let inv_digest = digest_json_file(&inv_path)?;
    let universe_digest = note_universe_digest(&schema_digest, &inv_digest);

    let inv = load_note_inventory(&inv_path)?;

    let mel_bytes = fs::read(melody_path)?;
    let mel: MelodyV1 = serde_json::from_slice(&mel_bytes)?;
    if mel.version != "melody_v1" {
        return Err(anyhow!("unsupported melody version: {}", mel.version));
    }

    // build note lookup
    let mut note_to_freq = std::collections::BTreeMap::<String, f64>::new();
    for n in inv.notes {
        note_to_freq.insert(n.name, n.frequency_hz);
    }

    let beat_sec = 60.0 / (mel.bpm as f64);
    let mut samples: Vec<i16> = Vec::new();
    let mut cursor = 0.0f64;
    let amp = 0.25f64;

    for ev in &mel.events {
        let f = *note_to_freq
            .get(&ev.note)
            .ok_or_else(|| anyhow!("melody references unknown note: {}", ev.note))?;
        let dur = ev.dur_beats * beat_sec;
        let n = (dur * sample_rate as f64).round() as usize;
        for i in 0..n {
            let t = cursor + (i as f64 / sample_rate as f64);
            // simple envelope to avoid clicks
            let env = {
                let a = (i as f64 / n.max(1) as f64).min(1.0);
                let r = ((n - 1 - i) as f64 / n.max(1) as f64).min(1.0);
                let fade = 0.02;
                let atk = (a / fade).min(1.0);
                let rel = (r / fade).min(1.0);
                atk.min(rel)
            };
            let x = amp * env * sine(f, t);
            let s = (x * i16::MAX as f64) as i16;
            samples.push(s);
        }
        cursor += dur;
        // tiny silence
        let gap = (0.005 * sample_rate as f64) as usize;
        samples.extend(std::iter::repeat(0i16).take(gap));
    }

    render_wav(out_wav, &samples, sample_rate)?;

    // trace
    let mut steps: Vec<TraceStep> = Vec::new();

    let args0 = json!({"path": schema_path.to_string_lossy()});
    let pre0 = json!({});
    let post0 = json!({"schema_digest": schema_digest.prefixed()});
    let d0 = step_digest(0, "LOAD_NOTE_SCHEMA", &args0, &pre0, &post0)?;
    steps.push(TraceStep{ step:0, op:"LOAD_NOTE_SCHEMA".into(), args:args0, pre:pre0, post:post0, step_digest:d0 });

    let args1 = json!({"path": inv_path.to_string_lossy()});
    let pre1 = json!({"schema_digest": schema_digest.prefixed()});
    let post1 = json!({"inventory_digest": inv_digest.prefixed()});
    let d1 = step_digest(1, "LOAD_NOTE_INVENTORY", &args1, &pre1, &post1)?;
    steps.push(TraceStep{ step:1, op:"LOAD_NOTE_INVENTORY".into(), args:args1, pre:pre1, post:post1, step_digest:d1 });

    let args2 = json!({"path": melody_path.to_string_lossy(), "title": mel.title, "bpm": mel.bpm});
    let pre2 = json!({"universe_digest": universe_digest.prefixed()});
    let post2 = json!({"events": mel.events.len(), "out_wav": out_wav.to_string_lossy(), "sample_rate": sample_rate});
    let d2 = step_digest(2, "RENDER_MELODY_WAV", &args2, &pre2, &post2)?;
    steps.push(TraceStep{ step:2, op:"RENDER_MELODY_WAV".into(), args:args2, pre:pre2, post:post2, step_digest:d2 });

    let chain = write_trace(&run, &steps)?;

    let result = json!({
        "verdict":"OK",
        "layer":"RENDER",
        "started_at_utc": now_utc_rfc3339(),
        "note_schema_digest": schema_digest.prefixed(),
        "note_inventory_digest": inv_digest.prefixed(),
        "universe_digest": universe_digest.prefixed(),
        "out_wav": out_wav.to_string_lossy(),
        "trace_chain_hash": format!("sha256:{}", chain)
    });
    fs::write(run.join("result.json"), serde_json::to_vec_pretty(&result)?)?;

    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Command::NoteValidate { universe_dir, runs_dir } => cmd_note_validate(&universe_dir, &runs_dir),
        Command::Render { melody, universe_dir, out_wav, runs_dir, sample_rate } => {
            cmd_render(&melody, &universe_dir, &out_wav, &runs_dir, sample_rate)
        }
    }
}
