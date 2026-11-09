using Xdos.Shell.Ui;

namespace Xdos.Shell.Glass;

/// <summary>
/// Liquid-glass surface.
///   backdrop  -> blurred copy of what is behind the panel (see <see cref="Backdrop"/>)
///   lens      -> optional edge refraction: a magnified copy of the backdrop shown only along the rim
///   tint      -> translucent surface colour
///   fx        -> rim light, top sheen, pointer-following specular highlight
///   shadow    -> soft drop shadow, drawn outside the shape only
/// Put content in <see cref="Body"/>.
/// </summary>
public class GlassPanel : Grid
{
    public Grid Body { get; } = new Grid();

    /// <summary>Corner radius in DIPs.</summary>
    public double Radius
    {
        get => radius;
        set { radius = value; fx.Radius = value; UpdateGeometry(); InvalidateVisual(); }
    }

    /// <summary>Edge refraction ring. Used on small surfaces (dock, bars, popovers); windows skip it for speed.</summary>
    public bool Lens { get; set; }

    /// <summary>Peak strength of the pointer-following highlight (0..1).</summary>
    public double SpecAlpha { get => fx.SpecAlpha; set => fx.SpecAlpha = value; }

    /// <summary>Windows report their layout rectangle (the panel may be mid-animation).</summary>
    public Func<Rect> SceneRectOverride { get; set; }

    public double ShadowStrength { get; set; } = 1;

    private double radius = 20;
    private readonly string tintKey;
    private readonly Grid clipHost = new Grid { IsHitTestVisible = false };
    private readonly LayerSet blurSet = new LayerSet();
    private readonly BlurEffect blur = new BlurEffect { KernelType = KernelType.Gaussian, RenderingBias = RenderingBias.Performance, Radius = 16 };
    private readonly Grid lensHost = new Grid { IsHitTestVisible = false, Visibility = Visibility.Collapsed };
    private readonly LayerSet lensSet = new LayerSet();
    private readonly BlurEffect lensBlur = new BlurEffect { KernelType = KernelType.Gaussian, RenderingBias = RenderingBias.Performance, Radius = 4 };
    private readonly ScaleTransform lensScale = new ScaleTransform(1.1, 1.1);
    private readonly Border tint = new Border();
    private readonly GlassFx fx = new GlassFx();
    private bool solidApplied;

    public GlassPanel(string tintKey = "TintWin", double radius = 20)
    {
        this.tintKey = tintKey;
        this.radius = radius;
        fx.Radius = radius;
        SnapsToDevicePixels = true;

        blurSet.Surface.Effect = blur;
        clipHost.Children.Add(blurSet.Surface);

        lensSet.Surface.Effect = lensBlur;
        lensSet.Surface.RenderTransform = lensScale;
        lensHost.Children.Add(lensSet.Surface);
        clipHost.Children.Add(lensHost);

        Children.Add(clipHost);
        Children.Add(tint);
        Children.Add(fx);
        Children.Add(Body);

        ApplyTint(false);
        SizeChanged += (s, e) => { UpdateGeometry(); InvalidateVisual(); };
        Loaded += (s, e) => { Backdrop.Register(this); Theme.Changed += OnTheme; };
        Unloaded += (s, e) => { Backdrop.Unregister(this); Theme.Changed -= OnTheme; };

        PreviewMouseMove += (s, e) => fx.Pointer = e.GetPosition(fx);
        MouseEnter += (s, e) => { fx.Pointer = Mouse.GetPosition(fx); AnimateSpec(1); };
        MouseLeave += (s, e) => AnimateSpec(0);
    }

    private void AnimateSpec(double to)
    {
        if (Sys.Settings.D.ReduceMotion) { fx.BeginAnimation(GlassFx.SpecProperty, null); fx.Spec = to; return; }
        fx.BeginAnimation(GlassFx.SpecProperty, new DoubleAnimation(to, TimeSpan.FromMilliseconds(300)));
    }

    private void OnTheme() { InvalidateVisual(); fx.InvalidateVisual(); }

    private void ApplyTint(bool solid)
    {
        tint.SetResourceReference(Border.BackgroundProperty, solid ? "Solid" : tintKey);
        tint.CornerRadius = new CornerRadius(radius);
        solidApplied = solid;
    }

    private void UpdateGeometry()
    {
        tint.CornerRadius = new CornerRadius(radius);
        double w = ActualWidth, h = ActualHeight;
        if (w < 1 || h < 1) return;
        clipHost.Clip = new RectangleGeometry(new Rect(0, 0, w, h), radius, radius);
        double band = Math.Min(16, Math.Min(w, h) / 2.2);
        var outer = new RectangleGeometry(new Rect(0, 0, w, h), radius, radius);
        var inner = new RectangleGeometry(new Rect(band, band, Math.Max(1, w - 2 * band), Math.Max(1, h - 2 * band)), Math.Max(2, radius - band), Math.Max(2, radius - band));
        lensHost.Clip = new CombinedGeometry(GeometryCombineMode.Exclude, outer, inner);
    }

    /// <summary>Called every frame by <see cref="Backdrop"/>.</summary>
    internal void SyncBackdrop()
    {
        string quality = Sys.Settings.D.Glass;
        bool solid = quality == "solid";
        if (solid != solidApplied) ApplyTint(solid);
        clipHost.Visibility = solid ? Visibility.Collapsed : Visibility.Visible;
        if (solid || !IsVisible || ActualWidth < 4 || ActualHeight < 4 || Backdrop.Scene == null) return;

        Rect r = SceneRectOverride != null ? SceneRectOverride() : U.Bounds(this, Backdrop.Scene);
        if (r.IsEmpty || double.IsNaN(r.X)) return;

        double blurRadius = Sys.Settings.D.Blur;
        if (blur.Radius != blurRadius) blur.Radius = blurRadius;
        double pad = Math.Max(6, blurRadius * 1.6);
        var area = new Rect(r.X - pad, r.Y - pad, r.Width + 2 * pad, r.Height + 2 * pad);
        var layers = Backdrop.LayersBelow(this).Where(l => l.Visual != this && l.Visible).ToList();

        blurSet.Surface.Margin = new Thickness(-pad);
        blurSet.Sync(area, layers);

        bool lens = Lens && quality == "high";
        lensHost.Visibility = lens ? Visibility.Visible : Visibility.Collapsed;
        if (lens)
        {
            lensSet.Surface.Margin = new Thickness(-pad);
            lensSet.Sync(area, layers);
            lensScale.CenterX = pad + r.Width / 2;
            lensScale.CenterY = pad + r.Height / 2;
            double z = 1 + Math.Min(0.16, 40.0 / Math.Max(r.Width, r.Height));     // small panels bend more
            lensScale.ScaleX = z; lensScale.ScaleY = z;
        }
    }

    protected override void OnRender(DrawingContext dc)
    {
        base.OnRender(dc);
        double w = ActualWidth, h = ActualHeight;
        if (w < 2 || h < 2) return;

        // Drop shadow: stacked soft rings, clipped so nothing is drawn under the glass itself.
        if (ShadowStrength > 0)
        {
            var hole = new CombinedGeometry(GeometryCombineMode.Exclude,
                new RectangleGeometry(new Rect(-200, -200, w + 400, h + 400)),
                new RectangleGeometry(new Rect(0, 0, w, h), radius, radius));
            dc.PushClip(hole);
            double peak = (Theme.Dark ? 0.55 : 0.24) * ShadowStrength;
            for (int i = 1; i <= 14; i++)
            {
                double t = i / 14.0;
                byte a = (byte)Math.Max(0, Math.Min(255, 255 * peak * 0.30 * Math.Pow(1 - t, 2.4)));
                double grow = i * 2.4;
                var pen = new Pen(new SolidColorBrush(Color.FromArgb(a, 0, 0, 0)), 2.6);
                dc.DrawRoundedRectangle(null, pen, new Rect(-grow, -grow + 12, w + 2 * grow, h + 2 * grow), radius + grow, radius + grow);
            }
            dc.Pop();
        }
        // Hairline outline for contrast on bright wallpapers.
        var line = new Pen(new SolidColorBrush(Color.FromArgb(Theme.Dark ? (byte)110 : (byte)46, 0, 0, 0)), 0.7);
        dc.DrawRoundedRectangle(null, line, new Rect(-0.35, -0.35, w + 0.7, h + 0.7), radius + 0.35, radius + 0.35);
    }
}

/// <summary>Rim light, sheen and pointer specular. Pure drawing; never takes input.</summary>
internal sealed class GlassFx : FrameworkElement
{
    public static readonly DependencyProperty SpecProperty = DependencyProperty.Register(
        nameof(Spec), typeof(double), typeof(GlassFx), new FrameworkPropertyMetadata(0.0, FrameworkPropertyMetadataOptions.AffectsRender));
    public static readonly DependencyProperty PointerProperty = DependencyProperty.Register(
        nameof(Pointer), typeof(Point), typeof(GlassFx), new FrameworkPropertyMetadata(new Point(0, 0), FrameworkPropertyMetadataOptions.AffectsRender));

    public double Spec { get => (double)GetValue(SpecProperty); set => SetValue(SpecProperty, value); }
    public Point Pointer { get => (Point)GetValue(PointerProperty); set => SetValue(PointerProperty, value); }
    public double Radius { get; set; } = 20;
    public double SpecAlpha { get; set; } = 0.10;

    public GlassFx() { IsHitTestVisible = false; }

    protected override void OnRender(DrawingContext dc)
    {
        double w = ActualWidth, h = ActualHeight;
        if (w < 4 || h < 4) return;
        double r = Radius;
        bool dark = Theme.Dark;
        var full = new Rect(0, 0, w, h);

        // top sheen: light pooling at the upper edge
        var sheen = new LinearGradientBrush(Color.FromArgb(dark ? (byte)30 : (byte)120, 255, 255, 255), Color.FromArgb(0, 255, 255, 255), 90);
        dc.DrawRoundedRectangle(sheen, null, full, r, r);

        // pointer-following specular
        if (Spec > 0.01)
        {
            byte a = (byte)Math.Max(0, Math.Min(255, 255 * SpecAlpha * Spec));
            var spot = new RadialGradientBrush
            {
                MappingMode = BrushMappingMode.Absolute,
                Center = Pointer, GradientOrigin = Pointer, RadiusX = 200, RadiusY = 200,
            };
            spot.GradientStops.Add(new GradientStop(Color.FromArgb(a, 255, 255, 255), 0));
            spot.GradientStops.Add(new GradientStop(Color.FromArgb(0, 255, 255, 255), 1));
            dc.DrawRoundedRectangle(spot, null, full, r, r);
        }

        // inner edge glow gives the pane thickness
        var glow = new Pen(new SolidColorBrush(Color.FromArgb(dark ? (byte)16 : (byte)90, 255, 255, 255)), 5);
        dc.PushClip(new RectangleGeometry(full, r, r));
        dc.DrawRoundedRectangle(null, glow, new Rect(0, 0, w, h), r, r);
        dc.Pop();

        // directional rim: bright top-left and bottom-right, like a lit bevel
        var rim = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(1, 1) };
        rim.GradientStops.Add(new GradientStop(Color.FromArgb(dark ? (byte)215 : (byte)255, 255, 255, 255), 0.0));
        rim.GradientStops.Add(new GradientStop(Color.FromArgb(24, 255, 255, 255), 0.30));
        rim.GradientStops.Add(new GradientStop(Color.FromArgb(18, 255, 255, 255), 0.62));
        rim.GradientStops.Add(new GradientStop(Color.FromArgb(dark ? (byte)120 : (byte)230, 255, 255, 255), 1.0));
        dc.DrawRoundedRectangle(null, new Pen(rim, 1.3), new Rect(0.65, 0.65, w - 1.3, h - 1.3), Math.Max(0, r - 0.65), Math.Max(0, r - 0.65));
    }
}
