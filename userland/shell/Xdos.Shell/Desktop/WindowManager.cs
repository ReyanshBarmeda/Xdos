using Xdos.Shell.Apps;
using Xdos.Shell.Glass;

namespace Xdos.Shell.Desktop;

/// <summary>Owns the window canvas, z-order, focus, snapping and the app lifecycle.</summary>
public sealed class WindowManager
{
    public Canvas Layer { get; } = new Canvas();
    public OsWindow Active { get; private set; }
    public IReadOnlyList<OsWindow> Windows => wins;

    /// <summary>Where a dock icon sits (scene coordinates) so windows can fly to and from it.</summary>
    public Func<string, Point?> DockAnchor = id => null;

    /// <summary>Usable desktop area for maximise and snapping.</summary>
    public Func<Rect> Work = () => new Rect(8, 48, 1200, 700);

    public event Action Changed;

    private readonly List<OsWindow> wins = new List<OsWindow>();
    private readonly IDesktop desktop;
    private int cascade;

    public WindowManager(IDesktop desktop)
    {
        this.desktop = desktop;
        Backdrop.LayersBelow = p =>
        {
            var w = p as OsWindow;
            int i = w == null ? -1 : wins.IndexOf(w);
            IEnumerable<OsWindow> below = i < 0 ? wins : wins.Take(i);
            return below.Where(x => x.Visible).Cast<IBackdropSource>().ToList();
        };
        Sys.Kernel.KillRequested += pid =>
        {
            OsWindow w = wins.FirstOrDefault(x => x.Pid == pid);
            if (w != null) Remove(w);
        };
    }

    public bool IsRunning(string appId) => wins.Any(w => w.Def.Id == appId);

    public OsWindow Open(string appId, string arg = null)
    {
        AppDef def = AppRegistry.Get(appId);
        if (def == null) return null;

        if (def.Single)
        {
            OsWindow existing = wins.FirstOrDefault(w => w.Def.Id == appId);
            if (existing != null) { Focus(existing); return existing; }
        }

        AppBase app = def.Create();
        app.Desktop = desktop;
        app.Pid = Sys.Kernel.Spawn(def.Name.ToLowerInvariant(), appId);
        var win = new OsWindow(def, app, arg);

        Rect work = Work();
        double w0 = Math.Min(def.W, Math.Max(OsWindow.MinW, work.Width - 24));
        double h0 = Math.Min(def.H, Math.Max(OsWindow.MinH, work.Height - 24));
        double step = (cascade++ % 7) * 30;
        double x = work.X + Math.Max(0, (work.Width - w0) / 2 - 90) + step;
        double y = work.Y + Math.Max(0, (work.Height - h0) / 2 - 30) + step;
        x = Math.Min(x, work.Right - w0);
        y = Math.Min(y, work.Bottom - h0);
        win.SetFrame(new Rect(Math.Max(work.X, x), Math.Max(work.Y, y), w0, h0));

        win.FocusRequested += Focus;
        win.CloseRequested += Close;
        win.MinimizeRequested += Minimize;
        win.MaximizeRequested += ToggleMaximize;
        win.SnapRequested += Snap;

        Layer.Children.Add(win);
        wins.Add(win);
        Reorder();
        Activate(win);
        win.AnimateOpen(DockAnchor(appId));
        Changed?.Invoke();
        return win;
    }

    public void Focus(OsWindow win)
    {
        if (win == null) return;
        if (win.Minimized) { Restore(win); return; }
        if (Active == win && wins[wins.Count - 1] == win) return;
        wins.Remove(win); wins.Add(win);
        Reorder();
        Activate(win);
        Changed?.Invoke();
    }

    private void Activate(OsWindow win)
    {
        Active = win;
        foreach (OsWindow w in wins) w.SetFocused(w == win);
        if (win != null) { Sys.Kernel.Focus(win.Pid); win.App.Focused(); }
        else Sys.Kernel.Focus(0);
    }

    private void Reorder()
    {
        for (int i = 0; i < wins.Count; i++) Panel.SetZIndex(wins[i], i);
    }

    public void Restore(OsWindow win)
    {
        wins.Remove(win); wins.Add(win);
        Reorder();
        win.AnimateOpen(DockAnchor(win.Def.Id));
        Activate(win);
        Changed?.Invoke();
    }

    public void Minimize(OsWindow win)
    {
        if (win == null || win.Minimized) return;
        win.AnimateMinimize(DockAnchor(win.Def.Id), null);
        if (Active == win) Activate(wins.LastOrDefault(w => w != win && !w.Minimized));
        Changed?.Invoke();
    }

    public void ToggleMaximize(OsWindow win)
    {
        if (win == null) return;
        if (win.Maximized)
        {
            win.Maximized = false;
            win.SetFrame(win.RestoreFrame);
        }
        else
        {
            win.RestoreFrame = win.Frame;
            win.Maximized = true;
            win.SetFrame(Work());
        }
        win.RefreshMaxIcon();
        Focus(win);
    }

    private void Snap(OsWindow win, string side)
    {
        Rect work = Work();
        if (side == "top") { if (!win.Maximized) ToggleMaximize(win); return; }
        double half = (work.Width - 8) / 2;
        win.Maximized = false;
        win.RefreshMaxIcon();
        win.SetFrame(side == "left"
            ? new Rect(work.X, work.Y, half, work.Height)
            : new Rect(work.X + half + 8, work.Y, half, work.Height));
    }

    /// <summary>Called when the desktop is resized: maximised windows follow the work area.</summary>
    public void Relayout()
    {
        Rect work = Work();
        foreach (OsWindow w in wins)
        {
            if (w.Maximized) w.SetFrame(work);
            else if (w.Frame.Right > work.Right + 200 || w.Frame.Bottom > work.Bottom + 200)
                w.SetFrame(new Rect(Math.Max(work.X, Math.Min(w.Frame.X, work.Right - w.Frame.Width)), Math.Max(work.Y, Math.Min(w.Frame.Y, work.Bottom - w.Frame.Height)), w.Frame.Width, w.Frame.Height));
        }
    }

    public void Close(OsWindow win)
    {
        if (win == null) return;
        win.App.ConfirmClose(() => Remove(win));
    }

    private void Remove(OsWindow win)
    {
        if (!wins.Contains(win)) return;
        wins.Remove(win);
        win.App.Closed();
        Sys.Kernel.Exit(win.Pid);
        win.AnimateClose(() => Layer.Children.Remove(win));
        if (Active == win) Activate(wins.LastOrDefault(w => !w.Minimized));
        Changed?.Invoke();
    }

    public void CycleFocus()
    {
        var open = wins.Where(w => !w.Minimized).ToList();
        if (open.Count > 1) Focus(open[0]);
    }
}
