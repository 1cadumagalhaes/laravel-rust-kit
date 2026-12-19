# Agent & Orchestration Rules

Read [PRODUCT.md](PRODUCT.md), [ARCHITECTURE.md](ARCHITECTURE.md), and [ROADMAP.md](ROADMAP.md) before starting work.

## Role Hierarchy & Mandatory Model Governance

- **Captain** (parent coordinator thread) owns architecture synthesis, integration into `main`, Olorin ledger acceptance, and operator decisions.
- **Orchestrator threads** run on `providerInstanceId: "antigravity"`, `model: "gemini-pro-orchestrator-neon"` (with `thought_level: "high"`). They plan, delegate, verify outputs, review diffs, and report back — they do not implement large slices directly.
- **Delegated workers** (`delegate_task`) for exploration, implementation, testing, and review MUST use ONLY these models:
  - `providerInstanceId: "pi"`, `model: "cproxy/ocgo/deepseek-v4.1-flash"`, `options: { "thinking": "max" }` (or `"high"`).
  - `providerInstanceId: "pi"`, `model: "cproxy/ollama/deepseek-v4.1-flash"`, `options: { "thinking": "high" }` (NOTE: `"max"` is NOT valid on `ollama`; `"high"` is its highest valid level). Balance load across `ocgo` and `ollama`.
  - `providerInstanceId: "antigravity"`, `model: "gemini-helium"`, `options: { "thought_level": "high" }` (or `"xhigh"`) — or `providerInstanceId: "pi"`, `model: "google-ai-ultra/gemini-helium"`, `options: { "thinking": "high" }` (or `"xhigh"`).
- **Cross-family review:** pair a DeepSeek Flash author with a Gemini Helium reviewer (or vice versa) before accepting non-trivial work.
- **Escalation ban:** Any larger model (e.g., `gemini-4-neon`, `gemini-4-carbon`, `deepseek-v4-pro`, `gpt-*`, `claude-*`, etc.) is **STRICTLY FORBIDDEN** without explicit per-use approval from the Captain / operator, backed by a written justification of why DeepSeek Flash and Helium could not complete the specific task.

## Subagent Kickoff & Hygiene Rules

1. Call `orchestrator_capabilities` once per thread before the first `delegate_task`.
2. Every subagent prompt MUST start with this exact literal first line:
   `You are a subagent. Don't run memo. Read ~/.agents/worker.md first.`
3. Always pass explicit `role` (`research`, `implementation`, `test`, `review`, or `design`), closed allowed/forbidden file paths, shell stdout capped below 12 KB per command, and verifiable completion criteria (exact command + expected output).
4. Use `isolation: "worktree"` for parallel writers inside the same thread.
5. Keep durable artifacts inside the repository (never `/tmp`). Keep `Cargo.lock` committed when pinning dependencies.
6. Never commit `.env*` files or secrets. Never run `git push`. Work only on your assigned branch.
7. Clean up any temporary Docker containers you start before finishing.
8. Only write to Olorin (`olor`) when assigned a `stage_id` / `claim_id` / `generation` / `actor`; submit without `--self-accept` so the reviewer/Captain accepts.
