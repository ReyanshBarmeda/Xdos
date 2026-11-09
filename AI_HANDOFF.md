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

### Xdos Shell (WPF prototype), branch shell-wpf-prototype
- Changed: added userland/shell/ (Xdos.Shell WPF project, README.md, .gitignore). No existing files besides this handoff changed.
- Tested: NOT built or run. Only static review by reading code (no .NET SDK was available to the author).
- Not tested: dotnet build, runtime behaviour, glass blur performance.
- Risks: possible compile errors; glass blur/lens cost unmeasured. Kernel is simulated in Core/KernelBridge.cs.
- Next: on Windows with .NET 10 SDK run `dotnet build userland\shell\Xdos.Shell -c Release`, fix errors, run, then merge. After that design the Stage 1 serial bridge to the QEMU kernel; Stage 2/3 go into ROADMAP.md as proposals first.
