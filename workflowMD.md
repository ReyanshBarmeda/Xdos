# XDOS AI Workflow

## 1. Source of truth
- GitHub is the shared source of truth for XDOS.
- Work only in the XDOS repository and confirm the repository root and current branch before editing.
- Never assume a local clone is up to date. Check the branch/status and inspect relevant history before syncing.

## 2. Read before working
1. Read this file first.
2. Read `CLAUDE_TASK.md` and `AI_TODO.md` for the current task and AI roles.
3. Read `AI_HANDOFF.md` for the latest handoff.
4. Read `XDOS_PROBLEMS.md` and `ROADMAP.md` before kernel or architecture work.
5. Consult `README.md` and the relevant source/build documentation as needed.

If a referenced document is missing or instructions conflict, stop and report the gap rather than inventing prior decisions.

## 3. Protect existing work
- Start by checking `git status --short --branch` and the current branch.
- Preserve existing user changes. Do not overwrite, discard, or reformat unrelated work.
- Do not use destructive commands such as `git reset --hard`, `git clean`, forced checkout, or force-push unless the user explicitly approves a specific plan.
- Before restoring or deleting files, inspect their history and verify which version belongs to the current XDOS architecture.
- Keep changes small, modular, and limited to the agreed task.

## 4. Make changes carefully
- Follow the existing architecture and coding style.
- Do not make major architecture/API changes without discussing the plan first.
- For Rust kernel, memory, scheduling, interrupt, or assembly changes, inspect call sites and invariants before editing; explain safety assumptions and edge cases.
- If the task says review or planning only, do not implement code.
- Do not claim a build or test passed unless it was actually run and its result checked.

## 5. Problems and roadmap
- Read `XDOS_PROBLEMS.md` before kernel work.
- Add newly discovered, relevant problems to `XDOS_PROBLEMS.md`, including affected file, impact, and suggested fix.
- Mark an issue fixed only after verifying the fix.
- Update `ROADMAP.md` only when the status genuinely changes and the evidence supports it.

## 6. Build and test
- Choose checks that match the changed files and the documented build environment.
- If a required toolchain, WSL setup, emulator, or test is unavailable, state that clearly and list what remains unverified.
- Never conceal failures or replace a failed test with an unsupported success claim.

## 7. Git and commits
- Do not commit incomplete, broken, or half-implemented work just to save progress.
- Commit only when the task is complete and the relevant checks have passed. If checks cannot be run or the task cannot be completed safely, report the blocker and ask before committing.
- Never amend or rewrite published history, and never force-push, without explicit approval.
- Before a commit, review `git diff` and `git status` to ensure only intended files are included.

## 8. Handoff before finishing
Update `AI_HANDOFF.md` when the work changes project state or leaves a follow-up task. Record:
- What changed (including file paths)
- What was tested and the actual results
- What was not tested and why
- Known risks or remaining problems
- The exact next task for the next AI or developer

Keep the final response factual and concise. State whether files were changed, tests were run, and whether a commit was made.
