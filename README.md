# Collapse Structural Musical Notes (CSMN)

A **fully explicit**, **deterministic**, **cryptographically anchored** tower for musical primitives—starting at **NOTE** and extending upward (INTERVAL / CHORD / SCALE / RHYTHM / MELODY / PROGRESSION / PIECE).

This repository is an MVP that **locks the pattern**:

1. **Universe specification** (schema + inventory JSON)
2. **Canonical encoding** (deterministic bytes)
3. **Validation rules** (explicit constraints)
4. **Digest chain** (SHA-256 over canonical bytes + dependency binding)
5. **Trace artifacts** (replayable `trace.ndjson` + `result.json`)
6. **Executable outputs** (WAV audio render now; MP4 as an optional external wrap)

---

## What ships in v0.1.0

### Implemented layers

- **Layer 1: NOTE**
  - `universe/note_feature_schema_v1.json`
  - `universe/note_inventory_v1.json` (generated inventory covering MIDI 48..72)
  - Rust validator:
    - uniqueness constraints (note name, MIDI)
    - interval-class check (`midi % 12`)
    - equal-temperament frequency check (A4 configurable; fixed at 440Hz in the inventory)

### Render pipeline (audio)

- A minimal melody format (`melody_v1`) that references note names from the NOTE inventory.
- A deterministic WAV renderer (sine synth + short envelope) that produces:
  - `out.wav`
  - `runs/<timestamp>/trace.ndjson`
  - `runs/<timestamp>/result.json`

---

## Repo layout

```
.
├─ crates/
│  ├─ music_core/        # canonical JSON + digests + NOTE validator types
│  └─ music_cli/         # `collapse-music` CLI (validate + render)
├─ universe/             # schemas + inventories (v1)
├─ examples/             # sample melodies
└─ lean/                 # Lean 4 component (Lake project)
```

---

## Determinism contract

### Canonical JSON bytes

All digests are computed from **canonical JSON bytes**:

- UTF-8
- no whitespace
- objects have **keys sorted** (recursively)
- arrays preserve order

In Rust: `music_core::canonical_json_bytes(Value) -> Vec<u8>`.

### Digests

All digests are SHA-256 hex, surfaced as `sha256:<hex>`.

**NOTE universe digest v1**

```
universe_digest = sha256(
  "note_universe_v1\0" ||
  schema_digest.hex ||
  "\0" ||
  inventory_digest.hex
)
```

### Traces

Each run emits:

```
runs/<timestamp>/
  trace.ndjson
  result.json
```

Each trace step includes `step_digest = sha256(canonical_json(step,op,args,pre,post))`.
The run emits `trace_chain_hash = sha256(step_digest_0 || "\n" || step_digest_1 || "\n" || ...)`.

---

## Build

From repo root:

```
cargo build
```

---

## CLI usage

### 1) Validate NOTE universe

```
cargo run -p music_cli -- note-validate --universe-dir universe --runs-dir runs
```

You should see a printed `result.json` object with:

- `note_schema_digest`
- `note_inventory_digest`
- `universe_digest`
- `trace_chain_hash`

### 2) Render audio from a melody JSON

```
cargo run -p music_cli -- render --melody examples/c_major_scale.json --out-wav out.wav --runs-dir runs
```

This produces:

- `out.wav` (audio)
- `runs/<timestamp>/trace.ndjson`
- `runs/<timestamp>/result.json`

---

## MP4 output (optional wrapper)

CSMN deliberately keeps the core tower **pure** (canonical bytes, digests, traces).
If you want an MP4 container, wrap `out.wav` externally with ffmpeg:

```
ffmpeg -y -loop 1 -i assets/cover.png -i out.wav -c:v libx264 -tune stillimage -c:a aac -b:a 192k -shortest out.mp4
```

(Any deterministic video pipeline can be added later as a *layered* artifact that is itself digest-anchored.)

---

## The Lean 4 component

`lean/` is a Lake project proving small correctness facts about the NOTE encoding:

- MIDI note bounds imply pitch class index bounds
- the interval-class definition is consistent: `ic = midi % 12` in `[0..11]`

Build it:

```
cd lean
lake build
```

---

## Extension plan (no hype, only structure)

This repo is intentionally minimal, but the pattern scales linearly:

- **INTERVAL**: derive from NOTE digests + interval rules; inventory over (note_a, note_b, dir)
- **CHORD**: validate stacks against interval sets (triads, sevenths) + spacing constraints
- **SCALE**: validate interval patterns + tonic constraints
- **RHYTHM**: canonical duration units + meter rules + pattern inventory
- **MELODY**: sequences of NOTE + RHYTHM with contour predicates
- **PROGRESSION**: chord sequences with functional constraints
- **PIECE**: form/texture/era annotations bound to all dependent digests

Every layer adds **(schema, rules, inventory, legend)** and binds to the prior layer digests.

---

## License

Dual-licensed under **MIT** or **Apache-2.0**.
