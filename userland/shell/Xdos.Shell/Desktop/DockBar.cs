using Xdos.Shell.Apps;
using Xdos.Shell.Glass;
using Xdos.Shell.Ui;

namespace Xdos.Shell.Desktop;

/// <summary>
/// The dock. Layout never changes while you hover: magnification is a pure transform, so nothing reflows.
/// Launching bounces the icon; running apps get a dot.
/// </summary>
public sealed class DockBar : GlassPanel
{
    public event Action<AppDef> Launch;
    public Func<string, bool> IsRunning = id => false;

    private sealed class Item
    {
        public AppDef Def;
        public Grid Box;
        public Border Tile;
        public ScaleTransform Scale;
        public TranslateTransform Lift;
        public WShapes.Ellipse Dot;
    }

    private readonly StackPanel row = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center };
    private readonly Canvas labelLayer = new Canvas { Height = 0, VerticalAlignment = VerticalAlignment.Top, IsHitTestVisible = false };
    private readonly Border label;
    private readonly TextBlock labelText;
    private readonly List<Item> items = new List<Item>();
    private readonly TranslateTransform hideShift = new TranslateTransform();
    private bool hidden;

    public DockBar() : base("TintDock", 26)
    {
        Lens = true;
        SpecAlpha = 0.08;
        RenderTransform = hideShift;

        labelText = U.Text("", 12, "Fg", FontWeights.Medium);
        label = new Border { CornerRadius = new CornerRadius(9), Padding = new Thickness(10, 4, 10, 5), Opacity = 0, Child = labelText, IsHitTestVisible = false };
        U.Bg(label, "Solid");
        label.BorderThickness = new Thickness(1);
        U.Stroke(label, "Hair");
        labelLayer.Children.Add(label);

        Body.Background = Brushes.Transparent;
        Body.Children.Add(row);
        Body.Children.Add(labelLayer);
        Body.MouseMove += (s, e) => Magnify(e.GetPosition(row).X);
        Body.MouseLeave += (s, e) => Relax();

        Build();
        Sys.Settings.Changed += key => { if (key == "*" || key == "DockSize") Build(); };
    }

    private double Px => Sys.Settings.D.DockSize;

    public void Build()
    {
        double size = Px, gap = size * 0.23;
        row.Children.Clear();
        items.Clear();
        row.Margin = new Thickness(gap / 2 + 8, 9, gap / 2 + 8, 5);
        foreach (AppDef def in AppRegistry.All)
        {
            var it = new Item { Def = def };
            it.Box = new Grid { Width = size, Height = size + 11, Margin = new Thickness(gap / 2, 0, gap / 2, 0), Background = Brushes.Transparent, Cursor = Cursors.Hand };
            it.Scale = new ScaleTransform(1, 1);
            it.Lift = new TranslateTransform();
            var group = new TransformGroup();
            group.Children.Add(it.Scale);
            group.Children.Add(it.Lift);
            it.Tile = new Border
            {
                Width = size, Height = size, CornerRadius = new CornerRadius(size * 0.3), VerticalAlignment = VerticalAlignment.Top,
                RenderTransformOrigin = new Point(0.5, 1), RenderTransform = group, BorderThickness = new Thickness(1),
                Child = Icons.Make(def.Icon, size * 0.46, "Fg"),
            };
            ((FrameworkElement)it.Tile.Child).HorizontalAlignment = HorizontalAlignment.Center;
            ((FrameworkElement)it.Tile.Child).VerticalAlignment = VerticalAlignment.Center;
            U.Bg(it.Tile, "Ctl");
            U.Stroke(it.Tile, "Hair");

            it.Dot = new WShapes.Ellipse { Width = 4, Height = 4, VerticalAlignment = VerticalAlignment.Bottom, HorizontalAlignment = HorizontalAlignment.Center, Visibility = Visibility.Hidden, IsHitTestVisible = false };
            it.Dot.SetResourceReference(WShapes.Shape.FillProperty, "Fg2");

            it.Box.Children.Add(it.Tile);
            it.Box.Children.Add(it.Dot);
            Item captured = it;
            it.Box.MouseLeftButtonUp += (s, e) => { Bounce(captured); Launch?.Invoke(captured.Def); };
            row.Children.Add(it.Box);
            items.Add(it);
        }
    }

    /// <summary>Show a dot under every running app.</summary>
    public void RefreshRunning()
    {
        foreach (Item it in items) it.Dot.Visibility = IsRunning(it.Def.Id) ? Visibility.Visible : Visibility.Hidden;
    }

    /// <summary>Centre of a dock icon in scene coordinates (for open / minimise animations).</summary>
    public Point? IconCenter(string appId)
    {
        Item it = items.FirstOrDefault(i => i.Def.Id == appId);
        if (it == null || Backdrop.Scene == null) return null;
        Rect r = U.Bounds(it.Box, Backdrop.Scene);
        if (r.IsEmpty) return null;
        return new Point(r.X + r.Width / 2, r.Y + Px / 2);
    }

    /* ---- magnification --------------------------------------------------- */

    private void Magnify(double x)
    {
        double mag = Sys.Settings.D.DockMagnify / 100.0;
        double peak = 1 + 0.46 * mag;
        double reach = Px * 2.1;
        Item nearest = null; double best = double.MaxValue;
        foreach (Item it in items)
        {
            Rect b = U.Bounds(it.Box, row);
            if (b.IsEmpty) continue;
            double d = Math.Abs(x - (b.X + b.Width / 2));
            double f = d >= reach ? 0 : 0.5 * (1 + Math.Cos(Math.PI * d / reach));
            double s = 1 + (peak - 1) * f;
            it.Scale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
            it.Scale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
            it.Scale.ScaleX = s; it.Scale.ScaleY = s;
            if (d < best) { best = d; nearest = it; }
        }
        if (nearest != null) ShowLabel(nearest);
    }

    private void Relax()
    {
        foreach (Item it in items)
        {
            if (Sys.Settings.D.ReduceMotion) { it.Scale.ScaleX = 1; it.Scale.ScaleY = 1; continue; }
            var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
            it.Scale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(1, TimeSpan.FromMilliseconds(220)) { EasingFunction = ease });
            it.Scale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(1, TimeSpan.FromMilliseconds(220)) { EasingFunction = ease });
        }
        U.Fade(label, 0, 120);
    }

    private void ShowLabel(Item it)
    {
        labelText.Text = it.Def.Name;
        label.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        Rect b = U.Bounds(it.Box, Body);
        if (b.IsEmpty) return;
        Canvas.SetLeft(label, b.X + b.Width / 2 - label.DesiredSize.Width / 2);
        Canvas.SetTop(label, -(Px * 0.36) - label.DesiredSize.Height - 8);
        U.Fade(label, 1, 100);
    }

    /* ---- launch bounce --------------------------------------------------- */

    private void Bounce(Item it)
    {
        if (Sys.Settings.D.ReduceMotion) return;
        double h = Px;
        var a = new DoubleAnimationUsingKeyFrames { Duration = TimeSpan.FromMilliseconds(680) };
        a.KeyFrames.Add(new EasingDoubleKeyFrame(0, KeyTime.FromPercent(0)));
        a.KeyFrames.Add(new EasingDoubleKeyFrame(-h * 0.42, KeyTime.FromPercent(0.26), new CubicEase { EasingMode = EasingMode.EaseOut }));
        a.KeyFrames.Add(new EasingDoubleKeyFrame(0, KeyTime.FromPercent(0.52), new CubicEase { EasingMode = EasingMode.EaseIn }));
        a.KeyFrames.Add(new EasingDoubleKeyFrame(-h * 0.16, KeyTime.FromPercent(0.74), new CubicEase { EasingMode = EasingMode.EaseOut }));
        a.KeyFrames.Add(new EasingDoubleKeyFrame(0, KeyTime.FromPercent(1), new CubicEase { EasingMode = EasingMode.EaseIn }));
        it.Lift.BeginAnimation(TranslateTransform.YProperty, a);
    }

    /* ---- auto hide ------------------------------------------------------- */

    public void SetHidden(bool hide)
    {
        if (hidden == hide) return;
        hidden = hide;
        double to = hide ? Px + 40 : 0;
        if (Sys.Settings.D.ReduceMotion) { hideShift.BeginAnimation(TranslateTransform.YProperty, null); hideShift.Y = to; return; }
        hideShift.BeginAnimation(TranslateTransform.YProperty, new DoubleAnimation(to, TimeSpan.FromMilliseconds(260)) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } });
    }

    public bool IsHidden => hidden;
}
