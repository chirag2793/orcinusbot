#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BASELINES="$ROOT_DIR/tests/bench/baselines.json"
CRIT_DIR="$ROOT_DIR/target/criterion"

if [[ ! -f "$BASELINES" ]]; then
  echo "ERROR: missing $BASELINES" >&2
  exit 1
fi

python3 - "$BASELINES" "$CRIT_DIR" <<'PY'
import json, os, sys

baselines_path, crit_dir = sys.argv[1], sys.argv[2]
data = json.load(open(baselines_path))
threshold = float(data["regression_threshold_pct"])
failed = False

for name, meta in data["benchmarks"].items():
    est_path = os.path.join(crit_dir, name, "new", "estimates.json")
    if not os.path.exists(est_path):
        print(f"SKIP: {name} has no Criterion output at {est_path}")
        continue
    est = json.load(open(est_path))
    current = float(est["mean"]["point_estimate"])
    baseline = float(meta["point_estimate_ns"])
    pct = ((current - baseline) / baseline) * 100.0
    print(f"{name}: current={current:.2f}ns baseline={baseline:.2f}ns delta={pct:+.1f}%")
    if pct > threshold:
        print(f"ERROR: {name} regressed by {pct:+.1f}% (limit +{threshold:.1f}%)", file=sys.stderr)
        failed = True

sys.exit(1 if failed else 0)
PY
