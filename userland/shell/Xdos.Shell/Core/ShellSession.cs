namespace Xdos.Shell.Core;

public enum LineKind { Out, Err, Info, Dir, Cmd }

public sealed class Seg
{
    public string Text;
    public LineKind Kind;
    public Seg(string text, LineKind kind = LineKind.Out) { Text = text; Kind = kind; }
}

public sealed class OutLine
{
    public List<Seg> Segs = new List<Seg>();
    public string Plain => string.Concat(Segs.Select(s => s.Text));
    public OutLine(string text, LineKind kind = LineKind.Out) { Segs.Add(new Seg(text, kind)); }
    public OutLine() { }
}

/// <summary>What the console may ask the desktop to do.</summary>
public interface IShellHost
{
    void OpenApp(string appId);
    void OpenPath(string path);
    void OpenEditor(string path);
    void SetTheme(string theme);
    IReadOnlyList<string> AppIds { get; }
}

/// <summary>
/// The Xdos console interpreter: a tiny shell over the VFS and kernel bridge.
/// Pure C# (no WPF) so it can be reused by a real in-kernel console later.
/// </summary>
public sealed class ShellSession
{
    private readonly Vfs fs;
    private readonly KernelBridge kernel;
    private readonly IShellHost host;

    public string Cwd { get; private set; } = Vfs.Home;
    public List<string> History { get; } = new List<string>();
    public bool ClearRequested { get; private set; }

    private static readonly string[] Commands =
    {
        "cat", "cd", "clear", "cp", "date", "echo", "edit", "find", "free", "grep", "help", "history",
        "kill", "ls", "mkdir", "mv", "open", "ps", "pwd", "rm", "sysinfo", "theme", "touch", "uname",
        "uptime", "version", "whoami",
    };

    public ShellSession(Vfs fs, KernelBridge kernel, IShellHost host, string cwd = null)
    {
        this.fs = fs; this.kernel = kernel; this.host = host;
        if (!string.IsNullOrEmpty(cwd) && fs.IsDir(cwd)) Cwd = cwd;
    }

    public string PromptPath
    {
        get
        {
            if (Cwd == Vfs.Home) return "~";
            if (Cwd.StartsWith(Vfs.Home + "/")) return "~" + Cwd.Substring(Vfs.Home.Length);
            return Cwd;
        }
    }

    /* ---- tokenizer ------------------------------------------------------- */

    private sealed class Token { public string Text; public bool Op; }

    private static List<Token> Tokenize(string line)
    {
        var res = new List<Token>();
        var sb = new StringBuilder();
        bool any = false;
        char quote = '\0';
        void Flush() { if (any) { res.Add(new Token { Text = sb.ToString() }); sb.Clear(); any = false; } }
        for (int i = 0; i < line.Length; i++)
        {
            char c = line[i];
            if (quote != '\0')
            {
                if (c == quote) quote = '\0'; else sb.Append(c);
            }
            else if (c == '"' || c == '\'') { quote = c; any = true; }
            else if (char.IsWhiteSpace(c)) Flush();
            else if (c == '>')
            {
                Flush();
                bool two = i + 1 < line.Length && line[i + 1] == '>';
                res.Add(new Token { Text = two ? ">>" : ">", Op = true });
                if (two) i++;
            }
            else { sb.Append(c); any = true; }
        }
        Flush();
        return res;
    }

    /* ---- run ------------------------------------------------------------- */

    public List<OutLine> Run(string line)
    {
        ClearRequested = false;
        var output = new List<OutLine>();
        line = line.Trim();
        if (line.Length == 0) return output;
        History.Add(line);

        List<Token> toks = Tokenize(line);
        string redirect = null; bool append = false;
        int ri = toks.FindLastIndex(t => t.Op);
        if (ri >= 0)
        {
            if (ri == toks.Count - 1) { output.Add(new OutLine("xdos: syntax error: expected a file after '>'", LineKind.Err)); return output; }
            redirect = toks[ri + 1].Text;
            append = toks[ri].Text == ">>";
            toks = toks.Take(ri).ToList();
        }
        if (toks.Count == 0) return output;

        string cmd = toks[0].Text;
        List<string> args = toks.Skip(1).Select(t => t.Text).ToList();
        try { Dispatch(cmd, args, output); }
        catch (FsException e) { output.Add(new OutLine(cmd + ": " + e.Message, LineKind.Err)); }

        if (redirect != null)
        {
            string text = string.Join("\n", output.Where(o => o.Segs.All(s => s.Kind != LineKind.Err)).Select(o => o.Plain));
            var errs = output.Where(o => o.Segs.Any(s => s.Kind == LineKind.Err)).ToList();
            output.Clear();
            output.AddRange(errs);
            if (errs.Count == 0)
            {
                try { fs.Write(Vfs.Normalize(redirect, Cwd), text + (text.Length > 0 ? "\n" : ""), append); }
                catch (FsException e) { output.Add(new OutLine("xdos: " + e.Message, LineKind.Err)); }
            }
        }
        return output;
    }

    private static void Out(List<OutLine> o, string text, LineKind k = LineKind.Out)
    {
        foreach (string l in text.Split('\n')) o.Add(new OutLine(l, k));
    }
    private static void Err(List<OutLine> o, string text) => Out(o, text, LineKind.Err);
    private string P(string p) => Vfs.Normalize(p, Cwd);

    private void Dispatch(string cmd, List<string> a, List<OutLine> o)
    {
        switch (cmd)
        {
            case "help":
                Out(o, "Commands:", LineKind.Info);
                Out(o, "  ls [-l] [path]    list files          cd [path]       change directory   pwd");
                Out(o, "  cat <file>        print a file        echo <text>     print text (use > or >> to write a file)");
                Out(o, "  mkdir [-p] <dir>  make folders        touch <file>    create / update    rm [-r] <path>");
                Out(o, "  mv <from> <to>    move / rename       cp [-r] <a> <b> copy               grep [-i] <text> <file>");
                Out(o, "  find <name>       search by name      ps              process table      kill <pid>");
                Out(o, "  free  uptime  uname  whoami  date  version  sysinfo  history  clear");
                Out(o, "  open <app|path>   open an app (files console editor monitor settings) or a path");
                Out(o, "  edit <file>       open in the editor  theme dark|light|auto");
                Out(o, "Tab completes commands and paths. Up / Down browse history. Ctrl+L clears.", LineKind.Info);
                break;

            case "pwd": Out(o, Cwd); break;

            case "cd":
            {
                string target = P(a.Count > 0 ? a[0] : "~");
                if (!fs.Exists(target)) Err(o, "cd: " + target + ": No such file or directory");
                else if (!fs.IsDir(target)) Err(o, "cd: " + target + ": Not a directory");
                else Cwd = target;
                break;
            }

            case "ls": Ls(a, o); break;

            case "cat":
                if (a.Count == 0) Err(o, "cat: missing file operand");
                foreach (string f in a)
                {
                    string text = fs.Read(P(f));
                    string[] lines = text.Split('\n');
                    int n = lines.Length - (text.EndsWith("\n") ? 1 : 0);
                    for (int i = 0; i < n; i++) o.Add(new OutLine(lines[i]));
                }
                break;

            case "echo": Out(o, string.Join(" ", a)); break;

            case "mkdir":
            {
                bool parents = a.Contains("-p");
                var dirs = a.Where(x => x != "-p").ToList();
                if (dirs.Count == 0) Err(o, "mkdir: missing operand");
                foreach (string d in dirs) fs.Mkdir(P(d), parents);
                break;
            }

            case "touch":
                if (a.Count == 0) Err(o, "touch: missing file operand");
                foreach (string f in a)
                {
                    string p = P(f);
                    if (fs.Exists(p)) { if (!fs.IsDir(p)) fs.Write(p, fs.Read(p)); }
                    else fs.Write(p, "");
                }
                break;

            case "rm":
            {
                bool rec = a.Contains("-r") || a.Contains("-rf") || a.Contains("-fr");
                bool force = a.Contains("-f") || a.Contains("-rf") || a.Contains("-fr");
                var targets = a.Where(x => !x.StartsWith("-")).ToList();
                if (targets.Count == 0) Err(o, "rm: missing operand");
                foreach (string t in targets)
                {
                    string p = P(t);
                    if (!fs.Exists(p)) { if (!force) Err(o, "rm: " + p + ": No such file or directory"); continue; }
                    if (fs.IsDir(p) && !rec) { Err(o, "rm: " + p + ": Is a directory (use -r)"); continue; }
                    fs.Remove(p, rec);
                }
                break;
            }

            case "mv":
                if (a.Count != 2) Err(o, "usage: mv <from> <to>"); else fs.Rename(P(a[0]), P(a[1]));
                break;

            case "cp":
            {
                bool rec = a.Contains("-r");
                var t = a.Where(x => x != "-r").ToList();
                if (t.Count != 2) Err(o, "usage: cp [-r] <from> <to>"); else fs.Copy(P(t[0]), P(t[1]), rec);
                break;
            }

            case "clear": ClearRequested = true; break;

            case "ps":
                Out(o, "  PID  NAME          KIND      CPU%    MEM", LineKind.Info);
                foreach (Proc p in kernel.Ps())
                    Out(o, p.Pid.ToString().PadLeft(5) + "  " + p.Name.PadRight(12) + "  " + p.Kind.ToString().ToLowerInvariant().PadRight(8) + "  " + p.Cpu.ToString("0.0").PadLeft(5) + "  " + p.MemMb.ToString("0.0").PadLeft(6) + " MB");
                break;

            case "kill":
            {
                if (a.Count != 1 || !int.TryParse(a[0], out int pid)) { Err(o, "usage: kill <pid>"); break; }
                KillResult r = kernel.Kill(pid);
                if (!r.Ok) Err(o, r.Error); else Out(o, "terminated " + pid, LineKind.Info);
                break;
            }

            case "free":
            {
                double used = kernel.MemUsed();
                Out(o, "              total      used      free", LineKind.Info);
                Out(o, "Mem:    " + KernelBridge.TotalMemMb.ToString("0").PadLeft(8) + " MB" + used.ToString("0").PadLeft(7) + " MB" + (KernelBridge.TotalMemMb - used).ToString("0").PadLeft(7) + " MB");
                break;
            }

            case "uptime": Out(o, "up " + FormatUptime(kernel.Uptime) + ", " + kernel.Ps().Count(p => p.Kind == ProcKind.App) + " apps, " + kernel.Ps().Count + " processes"); break;
            case "uname": Out(o, a.Contains("-a") ? "Xdos x86_64-xdos shell (bridge: " + KernelBridge.BridgeName + ")" : "Xdos"); break;
            case "whoami": Out(o, "user"); break;
            case "date": Out(o, DateTime.Now.ToString("ddd MMM d HH:mm:ss yyyy")); break;
            case "version": Out(o, "Xdos Shell 1.0.0 (C# / WPF) - kernel bridge: " + KernelBridge.BridgeName); break;

            case "sysinfo":
            {
                var (files, dirs) = fs.Count();
                Out(o, "Shell      Xdos Shell 1.0.0 (C# / WPF)");
                Out(o, "Kernel     x86_64-xdos via bridge: " + KernelBridge.BridgeName);
                Out(o, "Memory     " + kernel.MemUsed().ToString("0") + " / " + KernelBridge.TotalMemMb + " MB");
                Out(o, "Processes  " + kernel.Ps().Count);
                Out(o, "RamFS      " + files + " files, " + dirs + " folders, " + fs.TotalBytes() + " bytes");
                break;
            }

            case "history":
                for (int i = 0; i < History.Count; i++) Out(o, (i + 1).ToString().PadLeft(4) + "  " + History[i]);
                break;

            case "theme":
                if (a.Count == 1 && (a[0] == "dark" || a[0] == "light" || a[0] == "auto")) { host.SetTheme(a[0]); Out(o, "theme: " + a[0], LineKind.Info); }
                else Err(o, "usage: theme dark|light|auto");
                break;

            case "open":
            {
                if (a.Count == 0) { Err(o, "usage: open <app|path>"); break; }
                if (host.AppIds.Contains(a[0])) { host.OpenApp(a[0]); break; }
                string p = P(a[0]);
                if (fs.Exists(p)) host.OpenPath(p); else Err(o, "open: " + a[0] + ": no such app or path");
                break;
            }

            case "edit":
                if (a.Count == 0) host.OpenEditor(null); else host.OpenEditor(P(a[0]));
                break;

            case "grep":
            {
                bool ci = a.Contains("-i");
                var t = a.Where(x => x != "-i").ToList();
                if (t.Count < 2) { Err(o, "usage: grep [-i] <text> <file...>"); break; }
                string needle = t[0];
                var cmp = ci ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal;
                foreach (string f in t.Skip(1))
                {
                    string[] lines = fs.Read(P(f)).Split('\n');
                    for (int i = 0; i < lines.Length; i++)
                        if (lines[i].IndexOf(needle, cmp) >= 0)
                            Out(o, (t.Count > 2 ? f + ":" : "") + (i + 1) + ": " + lines[i]);
                }
                break;
            }

            case "find":
                if (a.Count != 1) { Err(o, "usage: find <name>"); break; }
                foreach (FsEntry e in fs.Search(a[0], 200)) o.Add(new OutLine(e.Path + (e.IsDir ? "/" : ""), e.IsDir ? LineKind.Dir : LineKind.Out));
                break;

            default:
                Err(o, "xdos: command not found: " + cmd + "  (try 'help')");
                break;
        }
    }

    private void Ls(List<string> a, List<OutLine> o)
    {
        bool longFmt = a.Contains("-l") || a.Contains("-la") || a.Contains("-al");
        var paths = a.Where(x => !x.StartsWith("-")).ToList();
        if (paths.Count == 0) paths.Add(".");
        foreach (string raw in paths)
        {
            string p = P(raw);
            List<FsEntry> entries;
            if (!fs.Exists(p)) { Err(o, "ls: " + raw + ": No such file or directory"); continue; }
            if (fs.IsDir(p)) { entries = fs.List(p); if (paths.Count > 1) Out(o, p + ":", LineKind.Info); }
            else entries = new List<FsEntry> { fs.Stat(p) };
            entries = entries.OrderByDescending(e => e.IsDir).ThenBy(e => e.Name, StringComparer.OrdinalIgnoreCase).ToList();
            if (longFmt)
            {
                foreach (FsEntry e in entries)
                {
                    var line = new OutLine();
                    line.Segs.Add(new Seg((e.IsDir ? "d" : "-") + "rw-  " + (e.IsDir ? e.Size + " items" : e.Size + " B").PadLeft(10) + "  " + e.Modified.ToString("MMM dd HH:mm") + "  ", LineKind.Info));
                    line.Segs.Add(new Seg(e.Name + (e.IsDir ? "/" : ""), e.IsDir ? LineKind.Dir : LineKind.Out));
                    o.Add(line);
                }
            }
            else if (entries.Count > 0)
            {
                var line = new OutLine();
                foreach (FsEntry e in entries)
                {
                    line.Segs.Add(new Seg(e.Name + (e.IsDir ? "/" : ""), e.IsDir ? LineKind.Dir : LineKind.Out));
                    line.Segs.Add(new Seg("   "));
                }
                o.Add(line);
            }
        }
    }

    private static string FormatUptime(TimeSpan t)
    {
        if (t.TotalHours >= 1) return (int)t.TotalHours + "h " + t.Minutes.ToString("00") + "m";
        if (t.TotalMinutes >= 1) return t.Minutes + "m " + t.Seconds.ToString("00") + "s";
        return t.Seconds + "s";
    }

    /* ---- tab completion -------------------------------------------------- */

    /// <summary>Returns the completed line and, when ambiguous, the candidates to show.</summary>
    public (string line, List<string> options) Complete(string line)
    {
        int sp = line.LastIndexOf(' ');
        string head = sp >= 0 ? line.Substring(0, sp + 1) : "";
        string word = sp >= 0 ? line.Substring(sp + 1) : line;
        var options = new List<string>();

        if (sp < 0)
        {
            options = Commands.Where(c => c.StartsWith(word, StringComparison.Ordinal)).ToList();
        }
        else
        {
            int slash = word.LastIndexOf('/');
            string dirPart = slash >= 0 ? word.Substring(0, slash + 1) : "";
            string namePart = slash >= 0 ? word.Substring(slash + 1) : word;
            string dirPath = P(dirPart.Length == 0 ? "." : dirPart);
            try
            {
                if (fs.IsDir(dirPath))
                    options = fs.List(dirPath)
                        .Where(e => e.Name.StartsWith(namePart, StringComparison.OrdinalIgnoreCase))
                        .Select(e => dirPart + e.Name + (e.IsDir ? "/" : "")).ToList();
            }
            catch (FsException) { /* nothing to complete */ }
        }
        if (options.Count == 0) return (line, options);
        if (options.Count == 1) return (head + options[0] + (sp < 0 ? " " : ""), new List<string>());

        string common = options[0];
        foreach (string s in options) { int i = 0; while (i < common.Length && i < s.Length && char.ToLowerInvariant(common[i]) == char.ToLowerInvariant(s[i])) i++; common = common.Substring(0, i); }
        return (head + (common.Length > word.Length ? common : word), options);
    }
}
