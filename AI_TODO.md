# AI TODO

## Claude
- **Priority: design and review XDOS's custom Rust memory manager.** Do not copy Linux memory-management code or add Linux-specific dependencies/APIs.
- Audit `src/memory.rs`, `src/allocator.rs`, `src/address_space.rs`, `src/task.rs`, `src/elf.rs`, and `src/security.rs` for memory-safety and correctness issues.
- First investigate and propose fixes for page-table mapping and per-process memory isolation; identify the current huge-page/4 KiB mapping interactions and shared page-table risks.
- Then propose a staged plan for: robust physical-frame allocation/freeing, correct virtual mappings and permissions, reclaiming a process's pages/page tables on exit, growing the kernel heap beyond 1 MiB, and eventually supporting usable RAM beyond the current 1 GiB mapping.
- **Review/design first:** report concrete risks, priorities, and a test plan before major code edits. Preserve the existing XDOS architecture and do not claim the implementation works until it is built and tested.
- Review and design low-level Rust/kernel code.
- Check Rust safety, borrow checker, and x86_64 assembly logic.
- Review architecture before major low-level changes.

## Cursor
- Execute approved multi-file code changes.
- Apply tasks from AI handoffs.
- Keep changes aligned with the existing xdos architecture.

## ChatGPT
- Brainstorm architecture and implementation ideas.
- Handle C#, .NET, build scripts, automation, and tooling.
- Review Claude/Cursor work when requested.
- Create clear handoffs for the next AI.

## Other AI
- Read the project documentation before making changes.
- Follow the existing architecture.
- Do not overwrite architectural decisions without discussion.
- Leave a clear handoff for the next AI.

## Shared Rules
- GitHub is the shared source of truth.
- Keep changes modular.
- Document important decisions.
- Do not make major architectural changes without agreement.
