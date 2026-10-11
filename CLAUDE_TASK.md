# CLAUDE TASK

## Goal
Implement XDOS's own custom Rust memory management safely, in small, verifiable steps. This task is implementation work, not review-only.

## Non-negotiable rules
- Do not copy Linux memory-management code or add Linux-specific APIs/dependencies. Design and implement for the standalone x86_64 XDOS kernel.
- Read `workflowMD.md`, `AI_TODO.md`, `AI_HANDOFF.md`, and `XDOS_PROBLEMS.md` before coding.
- GitHub `main` is the source of truth. Inspect the current source; treat any earlier review/error counts as leads, not guaranteed-current facts.
- Keep changes scoped. Do not combine unrelated scheduler, SMP/APIC, copy-on-write, or NIC work into this task.
- Never claim a build or boot test passed unless it actually ran. Record the exact command and result.
- Do not commit broken, incomplete, or untested work. If the required toolchain is unavailable, report that clearly and do not claim verification.

## Implementation plan

### Task 0 — Restore a compiling baseline
1. Re-check current build errors and relevant files before applying fixes.
2. Fix compile/type errors with minimal, behavior-preserving changes.
3. Build the actual kernel using the project's supported nightly/WSL toolchain (for example, `make kernel` inside WSL).
4. Do not start memory-behavior changes until this build passes.

### Task 1 — Fix virtual-memory mapping and process isolation
Audit and correct the interaction between the boot identity map's 2 MiB huge pages and 4 KiB user mappings. Build process page tables so that:
- Each address space has the required private user mappings while required kernel mappings remain valid.
- Page-table parent entries propagate user permissions correctly at every level.
- Mapping/unmapping a user page cannot accidentally modify shared kernel page tables or another process's mappings.
- Mapping does not depend on unsafe temporary CR3 switching; walk/edit the target address space directly where practical.
- Physical frames and page tables are freed only when ownership is known and it is safe to do so.
- User ELF mappings are validated and page permissions reflect ELF segment permissions as far as the current architecture supports.

Do not attempt process teardown, dynamic heap growth, support beyond 1 GiB, copy-on-write, or SMP as part of Task 1 unless required to safely fix a directly related issue. Record these as follow-up tasks.

## Verification and commits
- Make Task 0 and Task 1 separate, reviewable changes.
- Build after each task. Boot in QEMU and test user-memory isolation when the environment supports it.
- Add or update tests/self-tests where feasible.
- Update `XDOS_PROBLEMS.md` and `AI_HANDOFF.md` with the actual state, test commands, results, limitations, and remaining risks.
- Commit only a complete, tested task, following `workflowMD.md`. If testing cannot be performed, leave changes uncommitted and provide exact next steps.

## Current roadmap after this task
1. Reliable process-memory reclamation and address-space teardown.
2. Dynamic kernel heap growth beyond the current 1 MiB.
3. Support usable physical RAM beyond the current 1 GiB mapping.
4. Preemptive user scheduling, then FPU/SSE state handling.
5. SMP/APIC, copy-on-write fork, and a virtio NIC as later independent projects.

## Expected output
Report:
- What was changed and why.
- Exact build/test commands and their real output/result.
- Commits created (only if complete and tested).
- Known limitations and the next safe task.
