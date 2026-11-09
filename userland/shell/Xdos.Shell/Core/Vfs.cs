using System.Text.Json;

namespace Xdos.Shell.Core;

public enum NodeType { File, Dir }

public sealed class FsException : Exception
{
    public string Code { get; }
    public FsException(string code, string message) : base(message) { Code = code; }
}

public sealed class FsEntry
{
    public string Path { get; set; }
    public string Name { get; set; }
    public NodeType Type { get; set; }
    public long Size { get; set; }
    public DateTime Modified { get; set; }
    public bool IsDir => Type == NodeType.Dir;
}

/// <summary>
/// In-memory filesystem with RamFS semantics (the same model the kernel exposes through
/// open/read/write/close). Persisted as JSON under %AppData%\Xdos so files survive restarts.
/// Pure C#: no WPF types, so it can move into a Native AOT userland app unchanged.
/// </summary>
public sealed class Vfs
{
    public const string Home = "/home/user";

    private sealed class Node
    {
        public NodeType Type;
        public DateTime Mtime = DateTime.Now;
        public string Data = "";
        public SortedDictionary<string, Node> Kids = new SortedDictionary<string, Node>(StringComparer.Ordinal);
    }

    public sealed class NodeDto
    {
        public string T { get; set; }
        public long M { get; set; }
        public string D { get; set; }
        public Dictionary<string, NodeDto> K { get; set; }
    }

    private Node root = Seed();
    private bool dirty;
    private readonly string savePath;

    /// <summary>Raised after every mutation (UI thread).</summary>
    public event Action Changed;

    public Vfs(string savePath)
    {
        this.savePath = savePath;
        Load();
    }

    /* ---- paths ----------------------------------------------------------- */

    public static string Normalize(string path, string cwd = Home)
    {
        if (string.IsNullOrEmpty(path)) path = cwd;
        if (path == "~" || path.StartsWith("~/")) path = Home + path.Substring(1);
        string full = path.StartsWith("/") ? path : cwd.TrimEnd('/') + "/" + path;
        var stack = new List<string>();
        foreach (string p in full.Split('/'))
        {
            if (p.Length == 0 || p == ".") continue;
            if (p == "..") { if (stack.Count > 0) stack.RemoveAt(stack.Count - 1); }
            else stack.Add(p);
        }
        return "/" + string.Join("/", stack);
    }

    private static string[] Split(string path) => path.Split('/', StringSplitOptions.RemoveEmptyEntries);
    public static string Base(string path) { var p = Split(path); return p.Length == 0 ? "/" : p[p.Length - 1]; }
    public static string Parent(string path) { var p = Split(path); return "/" + string.Join("/", p.Take(Math.Max(0, p.Length - 1))); }
    public static string Join(string a, string b) => (a == "/" ? "" : a) + "/" + b;

    /* ---- errors ---------------------------------------------------------- */

    private static FsException NoEnt(string p) => new FsException("ENOENT", p + ": No such file or directory");
    private static FsException NotDir(string p) => new FsException("ENOTDIR", p + ": Not a directory");
    private static FsException IsDirErr(string p) => new FsException("EISDIR", p + ": Is a directory");
    private static FsException Exist(string p) => new FsException("EEXIST", p + ": Already exists");
    private static FsException NotEmpty(string p) => new FsException("ENOTEMPTY", p + ": Directory not empty");
    private static FsException Inval(string p, string m) => new FsException("EINVAL", p + ": " + m);

    /* ---- lookup ---------------------------------------------------------- */

    private Node Find(string path)
    {
        Node cur = root;
        string walked = "";
        foreach (string p in Split(path))
        {
            if (cur.Type != NodeType.Dir) throw NotDir(walked.Length == 0 ? "/" : walked);
            walked += "/" + p;
            if (!cur.Kids.TryGetValue(p, out Node next)) throw NoEnt(path);
            cur = next;
        }
        return cur;
    }

    private static long SizeOf(Node n) => n.Type == NodeType.File ? Encoding.UTF8.GetByteCount(n.Data) : n.Kids.Count;

    private FsEntry ToEntry(string path, Node n) => new FsEntry
    {
        Path = path, Name = Base(path), Type = n.Type, Size = SizeOf(n), Modified = n.Mtime,
    };

    public bool Exists(string path) { try { Find(path); return true; } catch (FsException) { return false; } }
    public bool IsDir(string path) { try { return Find(path).Type == NodeType.Dir; } catch (FsException) { return false; } }
    public FsEntry Stat(string path) => ToEntry(path, Find(path));

    public List<FsEntry> List(string path)
    {
        Node n = Find(path);
        if (n.Type != NodeType.Dir) throw NotDir(path);
        return n.Kids.Select(kv => ToEntry(Join(path, kv.Key), kv.Value)).ToList();
    }

    public string Read(string path)
    {
        Node n = Find(path);
        if (n.Type == NodeType.Dir) throw IsDirErr(path);
        return n.Data;
    }

    /* ---- mutation -------------------------------------------------------- */

    private void Touch() { dirty = true; Changed?.Invoke(); }

    public void Write(string path, string data, bool append = false)
    {
        if (path == "/") throw IsDirErr(path);
        Node par = Find(Parent(path));
        if (par.Type != NodeType.Dir) throw NotDir(Parent(path));
        string name = Base(path);
        if (par.Kids.TryGetValue(name, out Node cur))
        {
            if (cur.Type == NodeType.Dir) throw IsDirErr(path);
            cur.Data = append ? cur.Data + data : data;
            cur.Mtime = DateTime.Now;
        }
        else
        {
            par.Kids[name] = new Node { Type = NodeType.File, Data = data };
        }
        par.Mtime = DateTime.Now;
        Touch();
    }

    public void Mkdir(string path, bool parents = false)
    {
        if (path == "/") throw Exist(path);
        string[] parts = Split(path);
        Node cur = root;
        string walked = "";
        for (int i = 0; i < parts.Length; i++)
        {
            string p = parts[i];
            walked += "/" + p;
            bool last = i == parts.Length - 1;
            if (!cur.Kids.TryGetValue(p, out Node next))
            {
                if (!last && !parents) throw NoEnt(walked);
                next = new Node { Type = NodeType.Dir };
                cur.Kids[p] = next;
                cur.Mtime = DateTime.Now;
            }
            else if (last && !parents) throw Exist(path);
            else if (next.Type != NodeType.Dir) throw NotDir(walked);
            cur = next;
        }
        Touch();
    }

    public void Remove(string path, bool recursive = false)
    {
        if (path == "/") throw Inval(path, "refusing to remove /");
        Node par = Find(Parent(path));
        string name = Base(path);
        if (!par.Kids.TryGetValue(name, out Node n)) throw NoEnt(path);
        if (n.Type == NodeType.Dir && n.Kids.Count > 0 && !recursive) throw NotEmpty(path);
        par.Kids.Remove(name);
        par.Mtime = DateTime.Now;
        Touch();
    }

    public string Rename(string from, string to)
    {
        if (from == "/") throw Inval(from, "cannot move /");
        Node n = Find(from);
        string dest = IsDir(to) ? Join(to, Base(from)) : to;
        if (dest == from) return dest;
        if (n.Type == NodeType.Dir && (dest + "/").StartsWith(from + "/")) throw Inval(to, "cannot move a folder into itself");
        Node dpar = Find(Parent(dest));
        if (dpar.Type != NodeType.Dir) throw NotDir(Parent(dest));
        if (dpar.Kids.ContainsKey(Base(dest))) throw Exist(dest);
        Find(Parent(from)).Kids.Remove(Base(from));
        dpar.Kids[Base(dest)] = n;
        n.Mtime = DateTime.Now;
        Touch();
        return dest;
    }

    public string Copy(string from, string to, bool recursive = false)
    {
        Node n = Find(from);
        if (n.Type == NodeType.Dir && !recursive) throw IsDirErr(from);
        string dest = IsDir(to) ? Join(to, Base(from)) : to;
        if (n.Type == NodeType.Dir && (dest + "/").StartsWith(from + "/")) throw Inval(to, "cannot copy a folder into itself");
        Node dpar = Find(Parent(dest));
        if (dpar.Type != NodeType.Dir) throw NotDir(Parent(dest));
        if (dpar.Kids.ContainsKey(Base(dest))) throw Exist(dest);
        dpar.Kids[Base(dest)] = Clone(n);
        dpar.Mtime = DateTime.Now;
        Touch();
        return dest;
    }

    private static Node Clone(Node n)
    {
        var c = new Node { Type = n.Type, Data = n.Data, Mtime = DateTime.Now };
        foreach (var kv in n.Kids) c.Kids[kv.Key] = Clone(kv.Value);
        return c;
    }

    /// <summary>"untitled", "untitled 2", ... (keeps the extension).</summary>
    public string UniqueName(string dirPath, string name)
    {
        if (!Exists(Join(dirPath, name))) return name;
        int dot = name.LastIndexOf('.');
        string stem = dot > 0 ? name.Substring(0, dot) : name;
        string ext = dot > 0 ? name.Substring(dot) : "";
        for (int i = 2; i < 1000; i++)
        {
            string cand = stem + " " + i + ext;
            if (!Exists(Join(dirPath, cand))) return cand;
        }
        return name + DateTime.Now.Ticks;
    }

    /* ---- queries --------------------------------------------------------- */

    public void Walk(Action<string, NodeType> visit, string start = "/")
    {
        void Rec(string path, Node n)
        {
            visit(path, n.Type);
            foreach (var kv in n.Kids.ToList()) Rec(Join(path, kv.Key), kv.Value);
        }
        Rec(start, Find(start));
    }

    public List<FsEntry> Search(string query, int limit = 8)
    {
        var res = new List<FsEntry>();
        string q = query.ToLowerInvariant();
        Walk((path, type) =>
        {
            if (res.Count >= limit || path == "/") return;
            if (Base(path).ToLowerInvariant().Contains(q)) res.Add(Stat(path));
        });
        return res;
    }

    public long TotalBytes()
    {
        long t = 0;
        Walk((p, type) => { if (type == NodeType.File) t += Encoding.UTF8.GetByteCount(Find(p).Data); });
        return t;
    }

    public (int files, int dirs) Count()
    {
        int f = 0, d = 0;
        Walk((p, type) => { if (p == "/") return; if (type == NodeType.File) f++; else d++; });
        return (f, d);
    }

    /* ---- persistence ----------------------------------------------------- */

    private static Node Seed()
    {
        var r = new Node { Type = NodeType.Dir };
        void Put(string path, Node n)
        {
            string[] parts = Split(path);
            Node cur = r;
            for (int i = 0; i < parts.Length - 1; i++)
            {
                if (!cur.Kids.TryGetValue(parts[i], out Node next)) { next = new Node { Type = NodeType.Dir }; cur.Kids[parts[i]] = next; }
                cur = next;
            }
            cur.Kids[parts[parts.Length - 1]] = n;
        }
        Node F(string s) => new Node { Type = NodeType.File, Data = s };
        Node D() => new Node { Type = NodeType.Dir };

        Put("/etc/motd", F("Welcome to Xdos.\n"));
        Put("/etc/xdos.conf", F("kernel=x86_64-xdos\nframebuffer=auto\nshell=compositor\n"));
        Put("/home/user/Documents/welcome.md", F(string.Join("\n", new[]
        {
            "# Welcome to Xdos", "",
            "A liquid-glass desktop written in C#. Everything here is live and editable.", "",
            "## Shortcuts", "",
            "- Ctrl + Space   search apps, files and actions",
            "- Alt + 1..5     open a dock app",
            "- Alt + W / M / F  close / minimise / maximise the focused window",
            "- F11            full screen",
            "- Drag a window to the top edge to maximise, to a side edge to snap", "",
            "## Try this", "",
            "- Open Console and run: help, ls, ps, echo hi > /tmp/hi.txt",
            "- Right-click files, dock icons and the desktop", "",
        })));
        Put("/home/user/Documents/roadmap.txt", F(string.Join("\n", new[]
        {
            "Xdos hardening roadmap", "",
            "1. Preemptive user scheduling (save iret frames)",
            "2. SMP / APIC",
            "3. Copy-on-write fork",
            "4. Real NIC (virtio)", "",
        })));
        Put("/home/user/Downloads", D());
        Put("/home/user/Desktop", D());
        Put("/tmp", D());
        return r;
    }

    private static NodeDto ToDto(Node n)
    {
        var d = new NodeDto { T = n.Type == NodeType.Dir ? "d" : "f", M = new DateTimeOffset(n.Mtime).ToUnixTimeSeconds() };
        if (n.Type == NodeType.File) d.D = n.Data;
        else { d.K = new Dictionary<string, NodeDto>(); foreach (var kv in n.Kids) d.K[kv.Key] = ToDto(kv.Value); }
        return d;
    }

    private static Node FromDto(NodeDto d)
    {
        var n = new Node
        {
            Type = d.T == "d" ? NodeType.Dir : NodeType.File,
            Mtime = DateTimeOffset.FromUnixTimeSeconds(d.M).LocalDateTime,
            Data = d.D ?? "",
        };
        if (n.Type == NodeType.Dir && d.K != null) foreach (var kv in d.K) n.Kids[kv.Key] = FromDto(kv.Value);
        return n;
    }

    private void Load()
    {
        try
        {
            if (savePath != null && File.Exists(savePath))
            {
                var dto = JsonSerializer.Deserialize<NodeDto>(File.ReadAllText(savePath));
                if (dto != null && dto.T == "d") root = FromDto(dto);
            }
        }
        catch (Exception) { root = Seed(); }
    }

    /// <summary>Write to disk if anything changed. Called from a UI timer and on exit.</summary>
    public void SaveIfDirty()
    {
        if (!dirty || savePath == null) return;
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(savePath));
            File.WriteAllText(savePath, JsonSerializer.Serialize(ToDto(root)));
            dirty = false;
        }
        catch (Exception) { /* read-only profile etc.: stay in memory */ }
    }

    public void Reset()
    {
        root = Seed();
        Touch();
        SaveIfDirty();
    }
}
