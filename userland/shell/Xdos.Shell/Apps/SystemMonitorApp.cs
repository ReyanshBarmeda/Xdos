using Xdos.Shell.Core;
using Xdos.Shell.Ui;

namespace Xdos.Shell.Apps;

/// <summary>Area chart for a 0..max series.</summary>
public sealed class Spark : FrameworkElement
{
    private readonly Func<IReadOnlyList<double>> source;
    private readonly double max;

    public Spark(Func<IReadOnlyList<double>> source, double max)
    {
        this.source = source; this.max = max;
        Height = 70; IsHitTestVisible = false;
    }

    protected override void OnRender(DrawingContext dc)
    {
        IReadOnlyList<double> v = source();
        double w = ActualWidth, h = ActualHeight;
        if (w < 4 || h < 4) return;
        Color acc = Theme.Accent;
        dc.DrawLine(new Pen(new SolidColorBrush(Color.FromArgb(40, 128, 128, 128)), 1), new Point(0, h - 0.5), new Point(w, h - 0.5));
        if (v.Count < 2) return;
        double step = w / (KernelBridge.HistoryLength - 1);
        double x0 = w - (v.Count - 1) * step;
        var pts = new List<Point>();
        for (int i = 0; i < v.Count; i++) pts.Add(new Point(x0 + i * step, h - 2 - Math.Max(0, Math.Min(1, v[i] / max)) * (h - 6)));

        var area = new StreamGeometry();
        using (StreamGeometryContext c = area.Open())
        {
            c.BeginFigure(new Point(pts[0].X, h), true, true);
            foreach (Point p in pts) c.LineTo(p, true, false);
            c.LineTo(new Point(pts[pts.Count - 1].X, h), true, false);
        }
        area.Freeze();
        var fill = new LinearGradientBrush(Color.FromArgb(90, acc.R, acc.G, acc.B), Color.FromArgb(0, acc.R, acc.G, acc.B), 90);
        dc.DrawGeometry(fill, null, area);

        var line = new StreamGeometry();
        using (StreamGeometryContext c = line.Open())
        {
            c.BeginFigure(pts[0], false, false);
            for (int i = 1; i < pts.Count; i++) c.LineTo(pts[i], true, true);
        }
        line.Freeze();
        dc.DrawGeometry(null, new Pen(new SolidColorBrush(acc), 1.8) { LineJoin = PenLineJoin.Round, StartLineCap = PenLineCap.Round, EndLineCap = PenLineCap.Round }, line);
    }
}

/// <summary>Live view of the kernel bridge: charts and the process table.</summary>
public sealed class SystemMonitorApp : AppBase
{
    private TextBlock cpuVal, memVal, upVal, procVal;
    private Spark cpuChart, memChart;
    private readonly StackPanel table = new StackPanel();
    private Action tick;

    public override FrameworkElement Build(string arg)
    {
        SetTitle("Monitor");
        var root = new Grid { Background = Brushes.Transparent };
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });

        var top = new StackPanel { Margin = new Thickness(18, 16, 18, 6) };
        var tiles = new Grid();
        for (int i = 0; i < 4; i++) tiles.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        cpuVal = Tile(tiles, 0, "CPU");
        memVal = Tile(tiles, 1, "MEMORY");
        upVal = Tile(tiles, 2, "UPTIME");
        procVal = Tile(tiles, 3, "PROCESSES");
        top.Children.Add(tiles);

        var charts = new Grid { Margin = new Thickness(0, 12, 0, 0) };
        charts.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        charts.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(14) });
        charts.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        cpuChart = new Spark(() => Sys.Kernel.CpuHistory, 100);
        memChart = new Spark(() => Sys.Kernel.MemHistory, KernelBridge.TotalMemMb);
        Grid.SetColumn(cpuChart, 0); Grid.SetColumn(memChart, 2);
        charts.Children.Add(cpuChart); charts.Children.Add(memChart);
        top.Children.Add(charts);
        var bridge = U.Text("Kernel bridge: " + KernelBridge.BridgeName, 11.5, "Fg3");
        bridge.Margin = new Thickness(0, 12, 0, 0);
        top.Children.Add(bridge);
        Grid.SetRow(top, 0);

        var tableWrap = new Grid { Margin = new Thickness(0, 6, 0, 0) };
        tableWrap.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        tableWrap.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        FrameworkElement header = Row("PID", "NAME", "STATE", "CPU", "MEM", null, true);
        var list = new ScrollArea(table);
        table.Margin = new Thickness(0, 0, 0, 8);
        Grid.SetRow(list, 1);
        tableWrap.Children.Add(header); tableWrap.Children.Add(list);
        Grid.SetRow(tableWrap, 1);

        root.Children.Add(top); root.Children.Add(tableWrap);

        tick = Refresh;
        Sys.Kernel.Tick += tick;
        Refresh();
        return root;
    }

    public override void Closed() { if (tick != null) Sys.Kernel.Tick -= tick; }

    private static TextBlock Tile(Grid host, int col, string label)
    {
        var box = new Border { CornerRadius = new CornerRadius(12), Padding = new Thickness(12, 9, 12, 9), Margin = new Thickness(col == 0 ? 0 : 5, 0, col == 3 ? 0 : 5, 0) };
        U.Bg(box, "Ctl");
        var s = new StackPanel();
        s.Children.Add(U.Text(label, 10.5, "Fg3", FontWeights.SemiBold));
        TextBlock v = U.Text("-", 20, "Fg", FontWeights.Medium);
        v.Margin = new Thickness(0, 2, 0, 0);
        s.Children.Add(v);
        box.Child = s;
        Grid.SetColumn(box, col);
        host.Children.Add(box);
        return v;
    }

    private FrameworkElement Row(string pid, string name, string state, string cpu, string mem, Proc killable, bool header = false)
    {
        var g = new Grid { Height = header ? 26 : 30, Margin = new Thickness(18, 0, 18, 0) };
        double[] widths = { 52, -1, 84, 64, 72, 62 };
        foreach (double w in widths) g.ColumnDefinitions.Add(new ColumnDefinition { Width = w < 0 ? new GridLength(1, GridUnitType.Star) : new GridLength(w) });
        string key = header ? "Fg3" : "Fg";
        string[] cells = { pid, name, state, cpu, mem };
        for (int i = 0; i < cells.Length; i++)
        {
            TextBlock t = U.Text(cells[i], header ? 10.5 : 12.5, i == 2 && !header ? "Fg2" : key, header ? FontWeights.SemiBold : FontWeights.Normal, !header && i != 1 && i != 2);
            if (i >= 3) { t.HorizontalAlignment = HorizontalAlignment.Right; t.TextAlignment = TextAlignment.Right; }
            Grid.SetColumn(t, i);
            g.Children.Add(t);
        }
        if (killable != null)
        {
            var end = new GlassButton("End", null, GlassButton.Kind.Ghost) { Height = 22, HorizontalAlignment = HorizontalAlignment.Right };
            int p = killable.Pid; string n = killable.Name;
            end.Click += () => Desktop.Confirm("End " + n + "?", "Process " + p + " will be terminated.", "End process", true, () =>
            {
                KillResult r = Sys.Kernel.Kill(p);
                if (!r.Ok) Sys.Toast(r.Error, true);
            });
            Grid.SetColumn(end, 5);
            g.Children.Add(end);
        }
        return g;
    }

    private void Refresh()
    {
        List<Proc> ps = Sys.Kernel.Ps();
        cpuVal.Text = Sys.Kernel.LatestCpu.ToString("0.0") + "%";
        memVal.Text = Sys.Kernel.LatestMem.ToString("0") + " / " + KernelBridge.TotalMemMb.ToString("0") + " MB";
        upVal.Text = Fmt.Uptime(Sys.Kernel.Uptime);
        procVal.Text = ps.Count.ToString();
        cpuChart.InvalidateVisual();
        memChart.InvalidateVisual();

        table.Children.Clear();
        foreach (Proc p in ps.OrderByDescending(x => x.Cpu))
        {
            table.Children.Add(Row(p.Pid.ToString(), p.Name, p.State, p.Cpu.ToString("0.0") + "%", p.MemMb.ToString("0.0") + " MB", p.Kind == ProcKind.App ? p : null));
        }
    }
}
