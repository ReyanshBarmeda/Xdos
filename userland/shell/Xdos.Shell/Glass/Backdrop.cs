using Xdos.Shell.Ui;

namespace Xdos.Shell.Glass;

/// <summary>Something that can appear behind a glass panel (a window below it in z-order).</summary>
public interface IBackdropSource
{
    FrameworkElement Visual { get; }
    Rect SceneRect { get; }
    bool Visible { get; }
}

/// <summary>
/// Backdrop hub. WPF has no "blur what is behind me" primitive, so each glass panel keeps its own
/// small copy of the scene behind it (wallpaper + the windows below it, as VisualBrushes), positioned
/// to line up with the real thing, then blurs that copy. This class owns the frame loop that keeps
/// every panel's copy aligned while windows move.
/// </summary>
public static class Backdrop
{
    /// <summary>Root element that defines scene coordinates (the desktop surface).</summary>
    public static FrameworkElement Scene { get; set; }

    /// <summary>Which windows are below a given panel, bottom to top. Set by the window manager.</summary>
    public static Func<GlassPanel, IEnumerable<IBackdropSource>> LayersBelow { get; set; } = p => Enumerable.Empty<IBackdropSource>();

    private static readonly List<GlassPanel> Panels = new List<GlassPanel>();
    private static bool hooked;

    public static void Register(GlassPanel p)
    {
        if (!Panels.Contains(p)) Panels.Add(p);
        if (!hooked) { CompositionTarget.Rendering += OnFrame; hooked = true; }
    }

    public static void Unregister(GlassPanel p) { Panels.Remove(p); }

    private static void OnFrame(object sender, EventArgs e)
    {
        if (Scene == null) return;
        foreach (GlassPanel p in Panels.ToArray())
        {
            try { p.SyncBackdrop(); }
            catch (InvalidOperationException) { /* panel not in the scene tree right now */ }
        }
    }
}

/// <summary>A canvas that reproduces "wallpaper + windows below" for a given scene area.</summary>
internal sealed class LayerSet
{
    public readonly Canvas Surface = new Canvas { IsHitTestVisible = false, HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top };

    private readonly WShapes.Rectangle wall = new WShapes.Rectangle { IsHitTestVisible = false };
    private readonly Dictionary<FrameworkElement, WShapes.Rectangle> rects = new Dictionary<FrameworkElement, WShapes.Rectangle>();
    private List<FrameworkElement> order = new List<FrameworkElement>();
    private int wallVersion = -1;
    private Point wallOrigin = new Point(double.NaN, double.NaN);
    private Size wallScene;

    public LayerSet() { Surface.Children.Add(wall); }

    public void Sync(Rect area, List<IBackdropSource> layers)
    {
        Surface.Width = area.Width; Surface.Height = area.Height;
        wall.Width = area.Width; wall.Height = area.Height;

        bool imageWall = Wallpaper.IsImage;
        bool originMoved = imageWall && (wallOrigin.X != area.X || wallOrigin.Y != area.Y || wallScene != Wallpaper.SceneSize);
        if (wallVersion != Wallpaper.Version || originMoved)
        {
            wall.Fill = Wallpaper.CreateBrush(new Point(area.X, area.Y));
            wallVersion = Wallpaper.Version; wallOrigin = new Point(area.X, area.Y); wallScene = Wallpaper.SceneSize;
        }

        var want = layers.Select(l => l.Visual).ToList();
        if (!want.SequenceEqual(order))
        {
            foreach (var kv in rects.Where(kv => !want.Contains(kv.Key)).ToList()) rects.Remove(kv.Key);
            Surface.Children.Clear();
            Surface.Children.Add(wall);
            foreach (IBackdropSource l in layers)
            {
                if (!rects.TryGetValue(l.Visual, out WShapes.Rectangle rect))
                {
                    rect = new WShapes.Rectangle { IsHitTestVisible = false, Fill = new VisualBrush(l.Visual) { Stretch = Stretch.Fill, ViewboxUnits = BrushMappingMode.Absolute } };
                    rects[l.Visual] = rect;
                }
                Surface.Children.Add(rect);
            }
            order = want;
        }

        foreach (IBackdropSource l in layers)
        {
            WShapes.Rectangle rect = rects[l.Visual];
            Rect sr = l.SceneRect;
            Canvas.SetLeft(rect, sr.X - area.X);
            Canvas.SetTop(rect, sr.Y - area.Y);
            rect.Width = Math.Max(1, sr.Width);
            rect.Height = Math.Max(1, sr.Height);
            rect.Visibility = area.IntersectsWith(sr) ? Visibility.Visible : Visibility.Collapsed;
            // Pin the brush to the layout box so shadows drawn outside it do not rescale the copy.
            if (rect.Fill is VisualBrush vb)
            {
                var box = new Rect(0, 0, Math.Max(1, l.Visual.ActualWidth), Math.Max(1, l.Visual.ActualHeight));
                if (vb.Viewbox != box) vb.Viewbox = box;
            }
        }
    }
}
