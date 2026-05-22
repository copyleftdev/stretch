# stretch — MCP Control Plane Kernel

Named after IBM Project Stretch (IBM 7030, 1961): the machine that pioneered pipelining,
byte-addressable memory, and hardware interrupts. It "failed" its 100x performance target,
delivered 30x — and became the architectural foundation of every IBM system that followed.
This kernel is built in the same spirit: it exists to enable others.

---

## Architecture

```
stretch-api        HTTP/REST gateway (Axum)
    ↓
stretch-core       Intent routing + policy engine (kernel)
    ↓
stretch-mcp        MCP federation gateway (aggregates N upstream servers)
stretch-claude     Anthropic Opus 4.7 reasoning layer
stretch-auth       RBAC + OIDC + secret vaults
stretch-observe    OTLP telemetry + structured tracing
```

**Data flow:** every external call becomes an `Intent`. The kernel applies the `PolicyChain`
before routing. Denied intents never reach tools. The `FederationGateway` merges tool
namespaces from upstream MCP servers — first registrant wins on collision.

---

## Claude Integration Rules (CRITICAL — READ BEFORE ANY LLM CODE)

- **Default model: `claude-opus-4-7`** — never downgrade without explicit instruction.
- **Thinking on Opus 4.7:** `thinking: {type: "adaptive"}` ONLY. `budget_tokens` is REMOVED
  on Opus 4.7 and will 400. Do not use it.
- **Sampling params on Opus 4.7:** `temperature`, `top_p`, `top_k` are REMOVED and will 400.
  Do not pass them.
- **Effort:** default `xhigh` for Opus 4.7 agentic work. Use `output_config: {effort: "xhigh"}`.
- **Thinking display:** set `thinking.display = "summarized"` so streaming shows reasoning.
  Default is `"omitted"` — invisible to users.
- **Prompt caching:** render order is `tools → system → messages`. Put stable content first.
  Maximum 4 `cache_control` breakpoints. Minimum 4096 tokens for Opus 4.7 cache eligibility.
- **Tool runner:** use `ToolRunner` in `stretch-claude`. Do NOT write manual agentic loops
  unless a policy gate or approval step requires it.
- **Managed Agents:** create once (`POST /v1/agents`), reference by ID in sessions.
  Do NOT call `agents.create` in the hot path.
- **Compaction:** preserve `response.content` blocks (not just text) when appending to
  messages in long sessions. Compaction blocks must survive to the next request.

---

## Quality Gates — Non-Negotiable

Every PR and every issue is BLOCKED until ALL gates pass. There are no exceptions.

### Gate 1 — Format
```bash
cargo fmt --check
```
Fix with: `cargo fmt`

### Gate 2 — Lint
```bash
cargo clippy --all-targets --all-features -- -D warnings
```
Zero allowed warnings. Fix every clippy diagnostic before touching anything else.

### Gate 3 — Test
```bash
cargo test --all
```
All tests must pass. No `#[ignore]` without a tracked issue citing the exact reason.

### Gate 4 — Security
```bash
cargo audit
```
Zero unresolved vulnerabilities. Bump the dep or add a justified `[ignore]` to `audit.toml`.

### Gate 5 — Mutation (THE HARDEST GATE)
```bash
cargo mutants --test-tool cargo -- --all
```
**0 survivors on changed `src/` files.** A survivor means a real code path has no test.
Write the test. Do not delete code to make mutants disappear.

This is the completion criterion for every issue: if `cargo mutants` shows survivors on
lines you changed, the issue is NOT done.

---

## Coding Rules

1. **No unsafe.** Every `unsafe` block requires a written justification comment citing the
   specific invariant being upheld and why safe Rust cannot express it.
2. **Errors are typed.** Use `thiserror` crate. No `anyhow` in library crates except as a
   transparent wrapper for the `Other` variant. `anyhow` is fine in binaries.
3. **No unwrap/expect in non-test code** unless the invariant is *statically provable*
   (e.g., `Mutex::lock` on a fresh lock before any async). Comment why.
4. **Async traits via `async-trait`.** Until RPITIT stabilizes in 1.75+ stable, all async
   trait methods use `#[async_trait]`.
5. **Span every public async fn** that crosses a crate boundary with `#[instrument]`.
6. **No magic strings.** Tool names, metric names, header names — constants, not literals.
7. **No dead code committed.** `#[allow(dead_code)]` is forbidden in non-test code.
8. **Doc the WHY, not the WHAT.** Well-named code explains itself. Comments explain
   non-obvious invariants, workarounds for specific bugs, or constraints not visible in code.

---

## Dependency Policy

- Do not add a new dependency without documenting WHY the existing deps are insufficient.
- Prefer workspace dependencies — all versions are pinned in `[workspace.dependencies]`.
- No `git` dependencies in production code.
- Run `cargo audit` after every dep change.

---

## Branch / PR Rules

- Every PR must include a test that would have caught the bug (if a fix) or validates
  the new behavior (if a feature).
- PR titles: `<type>(<crate>): <description>` — e.g. `fix(stretch-core): handle NoRoute for agent_delegate`
- `cargo mutants` 0-survivors gate must pass in CI before merge.

---

## Environment Variables

| Variable | Required | Description |
|---|---|---|
| `ANTHROPIC_API_KEY` | yes | Opus 4.7 API key |
| `STRETCH_JWT_SECRET` | yes | HS256 secret for token validation |
| `STRETCH_BIND` | no | Server bind address (default: `0.0.0.0:8080`) |
| `OTLP_ENDPOINT` | no | OpenTelemetry collector endpoint |
| `LOG_JSON` | no | Set to `1` for JSON log format |
| `RUST_LOG` | no | Log filter (default: `stretch=debug,info`) |
