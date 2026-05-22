---
description: Run all 5 stretch quality gates (fmt, clippy, test, audit, mutants) and report results.
---

Run the full stretch quality gate sequence. Stop at the first failure and report exactly what broke.

```bash
cd /home/ops/Project/stretch

echo "=== Gate 1: Format ==="
cargo fmt --check 2>&1 && echo "PASS" || { echo "FAIL — run: cargo fmt"; exit 1; }

echo "=== Gate 2: Lint ==="
cargo clippy --all-targets --all-features -- -D warnings 2>&1 && echo "PASS" || { echo "FAIL"; exit 1; }

echo "=== Gate 3: Tests ==="
cargo test --all 2>&1 && echo "PASS" || { echo "FAIL"; exit 1; }

echo "=== Gate 4: Security ==="
cargo audit 2>&1 && echo "PASS" || { echo "FAIL"; exit 1; }

echo "=== Gate 5: Mutation ==="
cargo mutants --test-tool cargo -- --all 2>&1
```

Report each gate result as PASS/FAIL with any error output. If all 5 pass, print:
"All quality gates passed. Ready to merge."
