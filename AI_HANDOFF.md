# AI HANDOFF

## Current Task
Continue xdos development using AI_TODO.md.

## Rules
- Read workflowMD.md first.
- Read AI_TODO.md before working.
- GitHub is the source of truth.
- Keep changes modular.
- Do not make major architecture changes without agreement.
- Leave a clear handoff for the next AI.

## Handoff
Before finishing, record:
- What was changed
- What was tested
- What remains
- What the next AI should do

---

## Task 0 - make `main` compile (Claude, 2026-10-14)

**Changed:** mechanical compile fixes only, no behaviour change. Added `serial_println`/`print` imports (driver, framebuffer, gui, ipc, mouse, net, pci, syscall, vfs), `Box` import in `driver/mod.rs`, `pub(crate)` on `PageTable::from_phys`, `impl From<MapError> for ElfError`, `crate::task::next_id()` in `scheduler.rs`, `as i64` in `syscall.rs`, borrow split in `mouse.rs`, ASCII-only byte string in `vfs/ramfs.rs`, moved the stray `#[inline]`/doc comment from `MSR_STAR` back onto `set_cs` in `cpu.rs`, dropped two unneeded `mut`.

**Tested:** host type check only: `RUSTC_BOOTSTRAP=1 cargo +stable check --lib --target x86_64-unknown-linux-gnu` finishes with 0 errors (10 `function item to integer cast` warnings, previously hidden behind the errors).

**NOT tested:** the real bare-metal build (`make kernel` on nightly) and any boot. Nightly, QEMU and GRUB were not available in this session.

**Next:** run the real build on Windows and paste the output here. Only merge this branch to `main` if it passes. Then start Step 1 (address-space foundation) per `ROADMAP.md`.
