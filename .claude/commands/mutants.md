---
description: Run cargo mutants on changed src/ files and invoke the mutation-gate agent on any survivors.
---

Run mutation tests on the changed files in this branch:

```bash
cd /home/ops/Project/stretch
# Find changed Rust source files
CHANGED=$(git diff --name-only HEAD~1 HEAD 2>/dev/null | grep '\.rs$' | head -20)
echo "Changed Rust files: $CHANGED"

if [ -z "$CHANGED" ]; then
  echo "No Rust changes detected."
  exit 0
fi

cargo mutants --test-tool cargo -- --all 2>&1 | tee /tmp/stretch-mutants.log
```

Then read `/tmp/stretch-mutants.log`. If there are survivors:
1. Show the full list of survivors to the user
2. Use the `mutation-gate` agent to analyze each survivor and write a test to kill it
3. Apply the generated tests
4. Re-run `cargo mutants` to confirm 0 survivors

If 0 survivors: report "Mutation gate: PASS — 0 survivors."
