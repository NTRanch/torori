#!/usr/bin/env python3
"""validate_sfx_spec.py — validator for `sfx-spec/1` documents.

Modelled on the voice-record/1 discipline (local-voice-pipeline §6):
field-strict canonical JSON — sorted keys, compact separators, no
trailing newline; non-canonical bytes refuse. The freeze hash is the
sha256 of the canonical bytes of the document with the `freeze_hash`
field removed (a document cannot hash its own hash field).

Layers, in order (first refusal wins, and says which layer refused):
  1. JSON parses; duplicate keys refuse (a plain json.loads would
     silently keep the last value — a spec must not mean two things).
  2. Bytes are exactly the canonical serialisation.
  3. JSON Schema (sfx-spec-1.schema.json beside this script) — checked
     with the `jsonschema` package when it is importable, otherwise a
     hand-rolled structural pass over the same contract (required
     fields, enums, patterns, closed objects). Either way the
     cross-field laws in layer 4 are hand-rolled here.
  4. Cross-field laws from PLAN.md §§2/3/5:
     - spec_id prefix matches category
     - form/category shape: SX-04/SX-06 are one-shots, never loops;
       SX-02 is loop-shaped
     - loop carries loop_period_s and no duration_target_s;
       one-shot carries duration_target_s and no loop_period_s
     - grade ladder: ids distinct and in ladder order; coupling
       matches the PLAN §5 table (coupled / partial / independent)
     - demand: at least one citation across girls/positions/scene_types
     - provenance/tier/shipping law: synthesis iff clean_room_synthesis;
       external-licence requires licence_id + evidence_path and
       shipping_mode composition-only; corpus analysis sources must
       be §3-screened 'cleared'
     - freeze hash recomputes

Usage:
  validate_sfx_spec.py SPEC.json [SPEC.json ...]
  validate_sfx_spec.py --freeze SPEC.json   # print the freeze hash a
                                            # document should carry
  validate_sfx_spec.py --canonicalise SPEC.json
                                            # rewrite in canonical form
                                            # with a fresh freeze hash

Exit codes: 0 = every spec valid · 1 = a spec refused · 2 = a path
that does not exist or an unreadable schema.
"""

import hashlib
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
SCHEMA_PATH = os.path.join(HERE, "sfx-spec-1.schema.json")

CATEGORIES = ["SX-%02d" % n for n in range(1, 15)]

# Ladder vocabulary of record (local-nsfw-face-states). Order here is
# the escalation order grade runs must follow; iki-kake-even/uneven
# share the iki-kake rung.
LADDER_ORDER = [
    "neutral", "hanme", "iki-gao", "iki-kake", "iki-kake-even",
    "iki-kake-uneven", "ahegao", "torogao", "ahetoro", "mesugao",
    "pleading", "fucked-silly", "crying", "scared", "trance-spiral",
    "trance-vacant", "corpus-peak", "defiance", "compelled-shock",
    "gagging",
]
LADDER_RUNG = {name: i for i, name in enumerate(LADDER_ORDER)}
# iki-kake-even/uneven share iki-kake's rung.
LADDER_RUNG["iki-kake-even"] = LADDER_RUNG["iki-kake"]
LADDER_RUNG["iki-kake-uneven"] = LADDER_RUNG["iki-kake"]

# PLAN §5 coupling table.
COUPLED = {"SX-02", "SX-03", "SX-04", "SX-06"}
PARTIAL = {"SX-05", "SX-11", "SX-13"}
ONE_SHOT_ONLY = {"SX-04", "SX-06"}   # PLAN §2: event one-shots, never loops
LOOP_SHAPED = {"SX-02"}              # PLAN §2: loop-shaped demand


def canonical_bytes(obj):
    """voice-record/1 canonical form: sorted keys, compact separators,
    UTF-8, no trailing newline."""
    return json.dumps(obj, sort_keys=True, separators=(",", ":"),
                      ensure_ascii=False).encode("utf-8")


def freeze_hash(obj):
    body = {k: v for k, v in obj.items() if k != "freeze_hash"}
    return hashlib.sha256(canonical_bytes(body)).hexdigest()


def _no_dupes(pairs):
    out = {}
    for k, v in pairs:
        if k in out:
            raise ValueError("duplicate key %r" % k)
        out[k] = v
    return out


class Refuse(Exception):
    pass


# ---------------------------------------------------------------------------
# Layer 3 fallback: hand-rolled structural pass (used only when the
# jsonschema package is not importable). Mirrors the schema's required
# fields, enums, patterns and closed objects; layer 4 runs either way.
# ---------------------------------------------------------------------------

def structural_pass(doc):
    import re
    if not isinstance(doc, dict):
        raise Refuse("schema: document is not a JSON object")
    required = ["format", "spec_id", "category", "form",
                "envelope_targets", "spectral_targets", "grade_ladder",
                "tier", "shipping_mode", "demand", "analysis_sources",
                "provenance", "freeze_hash"]
    allowed = set(required) | {"loop_period_s", "duration_target_s"}
    for k in doc:
        if k not in allowed:
            raise Refuse("schema: unexpected field %r (closed object)" % k)
    for k in required:
        if k not in doc:
            raise Refuse("schema: missing required field %r" % k)
    if doc["format"] != "sfx-spec/1":
        raise Refuse("schema: format must be 'sfx-spec/1'")
    if doc["category"] not in CATEGORIES:
        raise Refuse("schema: category %r not in SX-01..SX-14"
                     % (doc["category"],))
    if doc["form"] not in ("loop", "one-shot"):
        raise Refuse("schema: form must be 'loop' or 'one-shot'")
    if doc["tier"] not in ("source_of_truth", "clean_room_synthesis"):
        raise Refuse("schema: bad tier %r" % (doc["tier"],))
    if doc["shipping_mode"] not in ("standalone", "composition-only"):
        raise Refuse("schema: bad shipping_mode %r" % (doc["shipping_mode"],))
    if not re.match(r"^sx(0[1-9]|1[0-4])-[a-z0-9]+(-[a-z0-9]+)*$",
                    doc["spec_id"]):
        raise Refuse("schema: spec_id %r does not match its pattern"
                     % (doc["spec_id"],))
    if not re.match(r"^[0-9a-f]{64}$", doc["freeze_hash"]):
        raise Refuse("schema: freeze_hash is not a sha256 hex digest")
    states = doc["grade_ladder"].get("states")
    if not isinstance(states, list):
        raise Refuse("schema: grade_ladder.states must be an array")
    for s in states:
        if s not in LADDER_ORDER:
            raise Refuse("schema: unknown ladder state id %r" % (s,))


def schema_pass(doc, schema):
    try:
        import jsonschema
    except ImportError:
        structural_pass(doc)
        return "hand-rolled structural pass (jsonschema not importable)"
    v = jsonschema.Draft202012Validator(schema)
    errs = sorted(v.iter_errors(doc), key=lambda e: list(e.path))
    if errs:
        e = errs[0]
        where = "/".join(str(p) for p in e.path) or "<root>"
        raise Refuse("schema: %s at %s" % (e.message, where))
    return "jsonschema Draft 2020-12"


# ---------------------------------------------------------------------------
# Layer 4: cross-field laws.
# ---------------------------------------------------------------------------

def _check_range(name, band):
    if band["min"] > band["max"]:
        raise Refuse("law: %s band has min > max (%s > %s)"
                     % (name, band["min"], band["max"]))


def cross_field_pass(doc):
    cat = doc["category"]
    if not doc["spec_id"].startswith("sx" + cat[3:] + "-"):
        raise Refuse("law: spec_id %r does not carry its category %s"
                     % (doc["spec_id"], cat))

    form = doc["form"]
    if cat in ONE_SHOT_ONLY and form != "one-shot":
        raise Refuse("law: %s is an event one-shot category, never a "
                     "loop (PLAN §2)" % cat)
    if cat in LOOP_SHAPED and form != "loop":
        raise Refuse("law: %s demand is loop-shaped (PLAN §2)" % cat)
    if form == "loop":
        if "loop_period_s" not in doc:
            raise Refuse("law: a loop spec must carry loop_period_s")
        if "duration_target_s" in doc:
            raise Refuse("law: a loop spec must not carry "
                         "duration_target_s (use loop_period_s)")
    else:
        if "duration_target_s" not in doc:
            raise Refuse("law: a one-shot spec must carry "
                         "duration_target_s")
        if "loop_period_s" in doc:
            raise Refuse("law: a one-shot spec must not carry "
                         "loop_period_s")

    env = doc["envelope_targets"]
    for k in ("attack_ms", "decay_ms", "tail_ms", "peak_dbfs"):
        _check_range("envelope_targets." + k, env[k])
    _check_range("envelope_targets.sustain_level", env["sustain_level"])
    spec = doc["spectral_targets"]
    _check_range("spectral_targets.centroid_hz", spec["centroid_hz"])
    if "rolloff_hz" in spec:
        _check_range("spectral_targets.rolloff_hz", spec["rolloff_hz"])
    for b in spec["bands"]:
        lo, hi = b["band_hz"]
        if lo >= hi:
            raise Refuse("law: spectral band [%s, %s] is empty"
                         % (lo, hi))
        _check_range("band energy_fraction", b["energy_fraction"])

    ladder = doc["grade_ladder"]
    states = ladder["states"]
    for s in states:
        if s not in LADDER_RUNG:
            raise Refuse("law: unknown ladder state id %r — the "
                         "vocabulary is local-nsfw-face-states, "
                         "nothing else" % (s,))
    if len(set(states)) != len(states):
        raise Refuse("law: grade ladder states must be distinct")
    rungs = [LADDER_RUNG[s] for s in states]
    if rungs != sorted(rungs):
        raise Refuse("law: grade ladder %s is not in ladder order"
                     % (states,))
    if cat in COUPLED:
        if not ladder["expression_coupled"]:
            raise Refuse("law: %s is expression-coupled (PLAN §5) — "
                         "expression_coupled must be true" % cat)
        if len(states) < 2:
            raise Refuse("law: %s is expression-coupled (PLAN §5) — "
                         "a grade run needs at least 2 ladder states"
                         % cat)
    elif cat in PARTIAL:
        if ladder["expression_coupled"] and len(states) < 2:
            raise Refuse("law: %s is partially coupled (PLAN §5) — a "
                         "coupled run needs at least 2 ladder states"
                         % cat)
    else:
        if ladder["expression_coupled"] or states:
            raise Refuse("law: %s is expression-independent (PLAN §5) "
                         "— expression_coupled must be false and the "
                         "run empty" % cat)

    d = doc["demand"]
    if not (d["girls"] or d["positions"] or d["scene_types"]):
        raise Refuse("law: demand cites nothing — a spec with no "
                     "demand citation is invention (PLAN §2)")

    for src in doc["analysis_sources"]:
        if src["kind"] in ("game-corpus", "video-corpus") \
                and src["screen"] != "cleared":
            raise Refuse("law: corpus analysis source %r is not "
                         "§3-screened 'cleared' — ambiguity fails "
                         "closed" % (src["id"],))
    if doc["tier"] == "clean_room_synthesis" and not doc["analysis_sources"]:
        raise Refuse("law: a clean-room spec cites no analysis source "
                     "— use one 'none-parametric' entry for a purely "
                     "parametric spec")

    prov = doc["provenance"]
    if (prov["type"] == "synthesis") != (doc["tier"] == "clean_room_synthesis"):
        raise Refuse("law: provenance type 'synthesis' and tier "
                     "'clean_room_synthesis' must agree")
    if prov["type"] == "synthesis":
        if prov["recipe"] is None or prov["seed"] is None:
            raise Refuse("law: synthesis provenance needs recipe + seed "
                         "(the twin-run discipline)")
        if prov["licence_id"] is not None or prov["evidence_path"] is not None:
            raise Refuse("law: synthesis provenance carries no licence "
                         "fields — a synthesised file has no licence")
    if prov["type"] == "external-licence":
        if prov["licence_id"] is None or prov["evidence_path"] is None:
            raise Refuse("law: external-licence provenance needs "
                         "licence_id + evidence_path")
        if doc["shipping_mode"] != "composition-only":
            raise Refuse("law: externally sourced audio is "
                         "composition-only, never standalone "
                         "(PLAN §3)")


def validate_bytes(raw, schema):
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError as e:
        raise Refuse("parse: not UTF-8 (%s)" % e)
    try:
        doc = json.loads(text, object_pairs_hook=_no_dupes)
    except ValueError as e:
        raise Refuse("parse: %s" % e)
    if raw != canonical_bytes(doc):
        raise Refuse("canonical: bytes are not the canonical form "
                     "(sorted keys, compact separators, no trailing "
                     "newline) — non-canonical bytes refuse, on the "
                     "voice-record/1 discipline")
    layer = schema_pass(doc, schema)
    cross_field_pass(doc)
    want = freeze_hash(doc)
    if doc["freeze_hash"] != want:
        raise Refuse("freeze: freeze_hash %s does not recompute "
                     "(expected %s)" % (doc["freeze_hash"], want))
    return layer


def main(argv=None):
    argv = list(sys.argv[1:] if argv is None else argv)
    mode = "validate"
    if argv and argv[0] in ("--freeze", "--canonicalise"):
        mode = argv.pop(0)[2:]
    if not argv:
        print(__doc__, file=sys.stderr)
        return 2
    try:
        with open(SCHEMA_PATH, "rb") as f:
            schema = json.loads(f.read().decode("utf-8"))
    except (OSError, ValueError) as e:
        print("schema unreadable: %s" % e, file=sys.stderr)
        return 2
    rc = 0
    for path in argv:
        if not os.path.exists(path):
            print("path does not exist: %s" % path, file=sys.stderr)
            rc = 2
            continue
        with open(path, "rb") as f:
            raw = f.read()
        if mode == "freeze":
            try:
                doc = json.loads(raw.decode("utf-8"),
                                 object_pairs_hook=_no_dupes)
            except ValueError as e:
                print("REFUSE %s — parse: %s" % (path, e))
                rc = 1
                continue
            print("%s  %s" % (freeze_hash(doc), path))
            continue
        if mode == "canonicalise":
            try:
                doc = json.loads(raw.decode("utf-8"),
                                 object_pairs_hook=_no_dupes)
                doc["freeze_hash"] = freeze_hash(doc)
                layer = schema_pass(doc, schema)
                cross_field_pass(doc)
            except (ValueError, Refuse) as e:
                print("REFUSE %s — %s" % (path, e))
                rc = 1
                continue
            with open(path, "wb") as f:
                f.write(canonical_bytes(doc))
            print("WROTE  %s (canonical, freeze %s, %s)"
                  % (path, doc["freeze_hash"], layer))
            continue
        try:
            layer = validate_bytes(raw, schema)
        except Refuse as e:
            print("REFUSE %s — %s" % (path, e))
            rc = 1
            continue
        doc = json.loads(raw.decode("utf-8"))
        print("ACCEPT %s (%s, %s, freeze %s)"
              % (path, doc["spec_id"], layer, doc["freeze_hash"]))
    return rc


if __name__ == "__main__":
    sys.exit(main())
