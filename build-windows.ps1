# Build and boot Xdos on Windows, without an MSYS/MinGW or Visual Studio
# toolchain. The pieces:
#
#   * rustup nightly (x86_64-pc-windows-gnu host), plus rust-src and
#     llvm-tools. The GNU-hosted toolchain links host build scripts
#     itself, so no MSVC link.exe is required.
#   * Zig's bundled Clang as the assembler for kernel/boot/*.S (GNU as is not
#     present on a stock Windows box). Install with: pip install ziglang
#   * rust-lld (ships inside the Rust toolchain) as the ELF linker.
#   * WSL with an Alpine distro for grub-mkrescue/xorriso and QEMU:
#       wsl --import alpine C:\wsl\alpine alpine-minirootfs.tar.gz --version 1
#       wsl -d alpine -- apk add grub grub-bios xorriso mtools qemu-system-x86_64
#
# Layout: kernel/ is the Xdos kernel, zeybros/ is the userland layer and
# distro/ holds the GRUB config and theme that are packed into the ISO.
#
# Usage:
#   .\build-windows.ps1            # build + make ISO + boot headless in QEMU
#   .\build-windows.ps1 build      # kernel ELF only (build\xdos.bin)
#   .\build-windows.ps1 iso        # kernel ELF + build\xdos.iso
#   .\build-windows.ps1 run        # boot the existing ISO, print serial log
param(
    [Parameter(Position = 0)]
    [ValidateSet("all", "build", "iso", "run", "clean")]
    [string]$Command = "all",
    [string]$WslDistro = "alpine",
    [string]$Zig = "",
    # Embed the regression .exe fixtures in the ramfs. Never use this for
    # a release ISO; it exists so the QEMU test matrix is reproducible.
    [switch]$TestFixtures,
    # Build the `minimal` kernel profile: no in-kernel desktop, apps or
    # shell; boot only the kernel, initrd and ring-3 ABI self-test.
    [switch]$Minimal
)

$ErrorActionPreference = "Stop"
$Root = $PSScriptRoot
$Build = Join-Path $Root "build"
$Kernel = Join-Path $Root "kernel"
$Distro = Join-Path $Root "distro"
$Toolchain = "nightly-x86_64-pc-windows-gnu"
$Assemblies = @("boot", "long_mode_start", "context_switch", "syscall_entry", "usermode_entry")

function Find-Zig {
    if ($Zig) { return $Zig }
    $fromPython = & python -c "import os, ziglang; print(os.path.join(os.path.dirname(ziglang.__file__), 'zig.exe'))" 2>$null
    if ($LASTEXITCODE -eq 0 -and (Test-Path $fromPython)) { return $fromPython }
    throw "zig.exe not found. Run 'pip install ziglang' or pass -Zig <path>."
}

function Set-BuildEnv {
    # Real git commit count and short hash, embedded by kernel/src/build.rs.
    # A source snapshot without .git keeps the fallback values.
    $count = "0"
    $hash = "unknown"
    $c = & git -C $Root rev-list --count HEAD 2>$null
    if ($LASTEXITCODE -eq 0 -and $c) { $count = "$c".Trim() }
    $h = & git -C $Root rev-parse --short=7 HEAD 2>$null
    if ($LASTEXITCODE -eq 0 -and $h) { $hash = "$h".Trim() }
    $env:XDOS_BUILD_COUNT = $count
    $env:XDOS_BUILD_HASH = $hash
    Write-Host "[build] commit $hash, count $count"
}

function Invoke-Native {
    param([string]$Exe, [string[]]$Arguments, [string]$WorkDir = "")
    $pushed = $false
    if ($WorkDir) { Push-Location $WorkDir; $pushed = $true }
    try {
        & $Exe @Arguments
        if ($LASTEXITCODE -ne 0) { throw "$Exe failed with exit code $LASTEXITCODE" }
    } finally {
        if ($pushed) { Pop-Location }
    }
}

function Invoke-KernelBuild {
    $env:Path = (Join-Path $env:USERPROFILE ".cargo\bin") + ";" + $env:Path
    $env:RUSTUP_TOOLCHAIN = $Toolchain
    Set-BuildEnv
    New-Item -ItemType Directory -Force $Build | Out-Null

    # Boot assembly. Zig's Clang integrated assembler produces ELF objects
    # for x86_64-freestanding-none; boot.S is written to assemble under both
    # GNU as and Clang.
    $zigExe = Find-Zig
    foreach ($name in $Assemblies) {
        Invoke-Native $zigExe @(
            "cc", "-target", "x86_64-freestanding-none", "-c",
            (Join-Path $Kernel "boot\$name.S"), "-o", (Join-Path $Build "$name.o")
        )
    }

    # Rust staticlib for the `xdos` kernel package. The workspace root holds
    # .cargo/config.toml (custom target + build-std), so cargo runs there.
    # -Zjson-target-spec is required by current nightlies for .json targets.
    $cargoArgs = @("-Zjson-target-spec", "build", "--release", "-p", "xdos")
    $features = @()
    if ($Minimal) {
        $cargoArgs += @("--no-default-features")
        $features += "xdos/minimal"
        Write-Host "[xdos] minimal profile (no in-kernel desktop, apps or shell)"
    }
    if ($TestFixtures) {
        $features += "xdos/test-fixtures"
        Write-Host "[xdos] embedding regression fixtures (test build)"
    }
    if ($features.Count -gt 0) {
        $cargoArgs += @("--features", ($features -join ","))
    }
    Invoke-Native "cargo" $cargoArgs $Root

    # Link the Multiboot2 ELF with the toolchain's rust-lld acting as ld.lld.
    $lld = Join-Path $env:USERPROFILE ".rustup\toolchains\$Toolchain\lib\rustlib\x86_64-pc-windows-gnu\bin\rust-lld.exe"
    $objs = $Assemblies | ForEach-Object { Join-Path $Build "$_.o" }
    $lib = Join-Path $Root "target\x86_64-xdos\release\libxdos.a"
    Invoke-Native $lld (@(
        "-flavor", "gnu", "-m", "elf_x86_64", "-n", "-z", "noexecstack",
        "-T", (Join-Path $Kernel "boot\linker.ld"),
        "-o", (Join-Path $Build "xdos.bin")
    ) + $objs + @($lib))
    Write-Host "[xdos] built build\xdos.bin"
}

function Invoke-UserlandBuild {
    $env:Path = (Join-Path $env:USERPROFILE ".cargo\bin") + ";" + $env:Path
    $env:RUSTUP_TOOLCHAIN = $Toolchain
    Set-BuildEnv
    $lld = Join-Path $env:USERPROFILE ".rustup\toolchains\$Toolchain\lib\rustlib\x86_64-pc-windows-gnu\bin\rust-lld.exe"
    $programs = @(
        @{ Pkg = "zeybros-smoke"; Linker = "zeybros\smoke\linker.ld" },
        @{ Pkg = "zeybros-desktop"; Linker = "zeybros\desktop\linker.ld" }
    )
    $initrdArgs = @((Join-Path $Build "zeybros.initrd"))
    foreach ($prog in $programs) {
        $linker = (Join-Path $Root $prog.Linker) -replace '\\', '/'
        Invoke-Native "cargo" @(
            "rustc", "-Zjson-target-spec", "--release", "-p", $prog.Pkg,
            "--bin", $prog.Pkg, "--",
            "-C", "linker=$lld", "-C", "link-arg=-T$linker"
        ) $Root
        $bin = Join-Path $Root "target\x86_64-xdos\release\$($prog.Pkg)"
        if (-not (Test-Path $bin)) { throw "$($prog.Pkg) binary was not produced at $bin" }
        $initrdArgs += "/bin/$($prog.Pkg)=$bin"
    }
    Invoke-Native "python" (@((Join-Path $Root "tools\make-initrd.py")) + $initrdArgs)
    Write-Host "[zeybros] built ring-3 userland (smoke, desktop) and build\zeybros.initrd"
}

function Invoke-IsoBuild {
    $script = @"
set -e
cd "$(ConvertTo-WslPath)"
mkdir -p build/isofiles/boot/grub
cp build/xdos.bin build/isofiles/boot/xdos.bin
cp build/zeybros.initrd build/isofiles/boot/zeybros.initrd
cp distro/grub.cfg build/isofiles/boot/grub/grub.cfg
rm -rf build/isofiles/boot/grub/theme
cp -r distro/theme build/isofiles/boot/grub/theme
# grub-mkrescue bundles /boot/grub/fonts/unicode.pf2 automatically.
grub-mkrescue -o build/xdos.iso build/isofiles >/dev/null 2>&1
ls -l build/xdos.iso
"@
    & wsl.exe -d $WslDistro -- sh -c $script
    if ($LASTEXITCODE -ne 0) { throw "grub-mkrescue failed in WSL distro '$WslDistro'" }
}

function ConvertTo-WslPath {
    $p = $Root -replace '\\', '/'
    return "/mnt/" + $p.Substring(0, 1).ToLower() + $p.Substring(2)
}

function Invoke-Qemu {
    $script = @"
set -e
cd "$(ConvertTo-WslPath)"
rm -f build/serial.log
# Run for 30 s, then print the serial log. Unaccelerated TCG in WSL can
# take ~15 s just to get through the GRUB menu timeout and kernel init,
# so shorter runs used to exit before the desktop came up.
timeout 35 qemu-system-x86_64 -cdrom build/xdos.iso -m 256M -display none \
    -serial file:build/serial.log -monitor none -no-reboot >/dev/null 2>&1 || true
tr -d '\r' < build/serial.log | grep -v '^\[task [AB]\] tick' | tail -60
"@
    & wsl.exe -d $WslDistro -- sh -c $script
}

if ($Command -eq "clean") {
    Remove-Item -Recurse -Force (Join-Path $Root "build"), (Join-Path $Root "target") -ErrorAction SilentlyContinue
    return
}
if ($Command -in @("all", "build", "iso")) {
    Invoke-KernelBuild
    Invoke-UserlandBuild
}
if ($Command -in @("all", "iso")) { Invoke-IsoBuild }
if ($Command -in @("all", "run")) {
    if (-not (Test-Path (Join-Path $Build "xdos.iso"))) { Invoke-IsoBuild }
    Invoke-Qemu
}
