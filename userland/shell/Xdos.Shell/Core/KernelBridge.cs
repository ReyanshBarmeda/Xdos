namespace Xdos.Shell.Core;

public enum ProcKind { Kernel, Service, App }

public sealed class Proc
{
    public int Pid { get; set; }
    public string Name { get; set; }
    public ProcKind Kind { get; set; }
    public string AppId { get; set; }
    public double Cpu { get; set; }
    public double Base { get; set; }
    public double MemMb { get; set; }
    public double Burst { get; set; }
    public string State { get; set; } = "running";
}

public sealed class KillResult
{
    public bool Ok;
    public string Error;
}

/// <summary>
/// The only door between the shell and the kernel. Today it is a faithful simulation
/// (process table + telemetry) so the shell is fully usable on a PC. To go live,
/// reimplement these members on top of the Xdos syscall ABI
/// (getpid / exit / ipc_send / ipc_recv in userland/abi/syscall_numbers.json) and keep the shape.
/// </summary>
public sealed class KernelBridge
{
    public const double TotalMemMb = 1024;      // the kernel identity-maps 1 GiB today
    public const int HistoryLength = 90;
    public const string BridgeName = "simulated (Windows host)";

    private readonly Dictionary<int, Proc> procs = new Dictionary<int, Proc>();
    private readonly Random rng = new Random();
    private readonly DateTime started = DateTime.Now;
    private int nextPid = 16;
    private int focusPid;

    public List<double> CpuHistory { get; } = new List<double>();
    public List<double> MemHistory { get; } = new List<double>();

    public event Action Tick;
    public event Action<int> KillRequested;

    public KernelBridge()
    {
        // Core services, named after real kernel subsystems.
        Add(1, "kernel", ProcKind.Kernel, 1.2, 12.4);
        Add(2, "scheduler", ProcKind.Service, 0.4, 0.6);
        Add(3, "ramfs", ProcKind.Service, 0.3, 0.5);
        Add(4, "framebuffer", ProcKind.Service, 0.9, 0);
        Add(5, "keyboard", ProcKind.Service, 0.1, 0.1);
        Add(6, "mouse", ProcKind.Service, 0.1, 0.1);
        Add(7, "pit", ProcKind.Service, 0.2, 0.1);
        Add(8, "shell", ProcKind.Service, 2.4, 28);
    }

    private void Add(int pid, string name, ProcKind kind, double cpu, double mem, string appId = null)
    {
        procs[pid] = new Proc { Pid = pid, Name = name, Kind = kind, Cpu = cpu, Base = cpu, MemMb = mem, AppId = appId };
    }

    public TimeSpan Uptime => DateTime.Now - started;

    /// <summary>Create a process for a window; returns its pid.</summary>
    public int Spawn(string name, string appId)
    {
        int pid = nextPid++;
        Add(pid, name, ProcKind.App, 0.25, 10 + rng.NextDouble() * 12, appId);
        return pid;
    }

    public void Exit(int pid) { procs.Remove(pid); }

    /// <summary>Terminate a user process. The kernel and services are protected.</summary>
    public KillResult Kill(int pid)
    {
        if (!procs.TryGetValue(pid, out Proc p)) return new KillResult { Ok = false, Error = "kill: (" + pid + ") - No such process" };
        if (p.Kind != ProcKind.App) return new KillResult { Ok = false, Error = "kill: (" + pid + ") - Operation not permitted" };
        KillRequested?.Invoke(pid);
        return new KillResult { Ok = true };
    }

    public List<Proc> Ps() => procs.Values.OrderBy(p => p.Pid).ToList();
    public Proc Get(int pid) => procs.TryGetValue(pid, out Proc p) ? p : null;
    public void Activity(int pid, double amount = 1) { if (procs.TryGetValue(pid, out Proc p)) p.Burst += amount; }
    public void Focus(int pid) { focusPid = pid; }
    public double MemUsed() => procs.Values.Sum(p => p.MemMb);
    public double LatestCpu => CpuHistory.Count > 0 ? CpuHistory[CpuHistory.Count - 1] : 0;
    public double LatestMem => MemHistory.Count > 0 ? MemHistory[MemHistory.Count - 1] : MemUsed();

    /// <summary>Advance telemetry by one second. fbMb = size of the (double-buffered) framebuffer.</summary>
    public void Sample(double fbMb, long fsBytes)
    {
        procs[4].MemMb = fbMb;
        procs[3].MemMb = 0.5 + fsBytes / 1048576.0;
        double total = 0, mem = 0;
        foreach (Proc p in procs.Values)
        {
            double focusBonus = p.Pid == focusPid ? 1.6 : 0;
            double target = p.Base + focusBonus + p.Burst;
            p.Cpu = Math.Max(0, p.Cpu * 0.55 + target * 0.45 + (rng.NextDouble() - 0.5) * (p.Base * 0.5 + 0.15));
            p.Burst *= 0.45;
            p.State = p.Cpu > 0.35 ? "running" : "sleeping";
            total += p.Cpu;
            mem += p.MemMb;
        }
        total = Math.Min(100, total);
        CpuHistory.Add(total); MemHistory.Add(mem);
        if (CpuHistory.Count > HistoryLength) { CpuHistory.RemoveAt(0); MemHistory.RemoveAt(0); }
        Tick?.Invoke();
    }
}
