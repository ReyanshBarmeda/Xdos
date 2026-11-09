# Xdos Shell (WPF prototype)

Liquid-glass desktop shell for Xdos userland. C# / WPF on .NET 10, Windows only, zero NuGet packages, code-only UI.

This runs on Windows as a prototype of the userland. It does not run inside the Xdos kernel yet.
The kernel is simulated by `Core/KernelBridge.cs`; the core layer (`Core/`) has no WPF dependency
so it can move to a real userland program later.

## Build and run

    dotnet build userland\shell\Xdos.Shell -c Release
    dotnet run --project userland\shell\Xdos.Shell -c Release

## Shortcuts

- Ctrl+Space: Spotlight
- Alt+1..5: Files, Console, Editor, Monitor, Settings
- Alt+W close, Alt+M minimise, Alt+F maximise, F11 fullscreen

## Layout

- `Core/`    Vfs (RamFS, persisted in %AppData%\Xdos), KernelBridge (simulated), ShellSettings, ShellSession (console)
- `Glass/`   Backdrop copy + blur, GlassPanel (tint, rim, sheen, specular, lens), Wallpaper
- `Ui/`      Theme, monoline Icons, controls
- `Desktop/` DesktopWindow, window manager, dock, menubar, Spotlight, quick panel, overlays
- `Apps/`    Files, Console, Editor, System Monitor, Settings

Status: statically reviewed, not yet compiled or run by the author. Report build errors.
