using Xdos.Shell.Apps;
using Xdos.Shell.Glass;
using Xdos.Shell.Ui;

namespace Xdos.Shell.Desktop;

/// <summary>A glass window hosting one app. Lives on the window manager's canvas.</summary>
public sealed class OsWindow : GlassPanel, IBackdropSource
{
    public const double MinW = 380, MinH = 260;

    public AppDef Def { get; }
    public AppBase App { get; }
    public int Pid { get; }
    public bool Minimized { get; set; }
    public bool Maximized { get; set; }
    public Rect Frame { get; private set; }
    public Rect RestoreFrame { get; set; }

    public event Action<OsWindow> FocusRequested;
    public event Action<OsWindow> CloseRequested;
    public event Action<OsWindow> MinimizeRequested;
    public event Action<OsWindow> MaximizeRequested;
    public event Action<OsWindow, string> SnapRequested;

    // IBackdropSource
    public FrameworkElement Visual => this;
    public Rect SceneRect => Frame;
    public bool Visible => !Minimized && Visibility == Visibility.Visible;

    private readonly ScaleTransform scale = new ScaleTransform(1, 1);
    private readonly TextBlock titleText;
    private readonly GlassButton maxButton;
    private readonly Grid maxSlot = new Grid { Width = 28, Height = 28 };
    private bool focused;
    private bool dragging;
    private Point dragStart;
    private Rect dragFrame;

    public OsWindow(AppDef def, AppBase app, string arg) : base("TintWin", 18)
    {
        Def = def; App = app; Pid = app.Pid;
        SceneRectOverride = () => Frame;
        RenderTransform = scale;

        Body.RowDefinitions.Add(new RowDefinition { Height = new GridLength(40) });
        Body.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });

        // title bar
        var bar = new Grid { Background = Brushes.Transparent, Height = 40 };
        bar.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        bar.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        bar.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        FrameworkElement icon = Icons.Make(def.Icon, 15, "Fg2");
        icon.Margin = new Thickness(15, 0, 9, 0);
        Grid.SetColumn(icon, 0);
        titleText = U.Text(def.Name, 12.5, "Fg", FontWeights.Medium);
        Grid.SetColumn(titleText, 1);

        var buttons = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 0, 8, 0), VerticalAlignment = VerticalAlignment.Center };
        var min = new GlassButton(null, "minus", GlassButton.Kind.Ghost, 14);
        maxButton = new GlassButton(null, "maximize", GlassButton.Kind.Ghost, 14);
        var close = new GlassButton(null, "x", GlassButton.Kind.Ghost, 14);
        min.Click += () => MinimizeRequested?.Invoke(this);
        maxButton.Click += () => MaximizeRequested?.Invoke(this);
        close.Click += () => CloseRequested?.Invoke(this);
        maxSlot.Children.Add(maxButton);
        buttons.Children.Add(min); buttons.Children.Add(maxSlot); buttons.Children.Add(close);
        Grid.SetColumn(buttons, 2);
        bar.Children.Add(icon); bar.Children.Add(titleText); bar.Children.Add(buttons);
        Grid.SetRow(bar, 0);

        // content
        var content = new Grid { ClipToBounds = true };
        FrameworkElement view = app.Build(arg);
        content.Children.Add(view);
        Grid.SetRow(content, 1);
        Body.Children.Add(content);
        Body.Children.Add(bar);

        app.TitleChanged += () => titleText.Text = string.IsNullOrEmpty(app.Title) ? def.Name : app.Title;
        if (!string.IsNullOrEmpty(app.Title)) titleText.Text = app.Title;

        bar.MouseLeftButtonDown += OnBarDown;
        bar.MouseMove += OnBarMove;
        bar.MouseLeftButtonUp += OnBarUp;
        PreviewMouseLeftButtonDown += (s, e) => FocusRequested?.Invoke(this);

        AddGrip("W", HorizontalAlignment.Left, VerticalAlignment.Stretch, 5, double.NaN, Cursors.SizeWE);
        AddGrip("E", HorizontalAlignment.Right, VerticalAlignment.Stretch, 5, double.NaN, Cursors.SizeWE);
        AddGrip("N", HorizontalAlignment.Stretch, VerticalAlignment.Top, double.NaN, 5, Cursors.SizeNS);
        AddGrip("S", HorizontalAlignment.Stretch, VerticalAlignment.Bottom, double.NaN, 5, Cursors.SizeNS);
        AddGrip("NW", HorizontalAlignment.Left, VerticalAlignment.Top, 14, 14, Cursors.SizeNWSE);
        AddGrip("SE", HorizontalAlignment.Right, VerticalAlignment.Bottom, 14, 14, Cursors.SizeNWSE);
        AddGrip("NE", HorizontalAlignment.Right, VerticalAlignment.Top, 14, 14, Cursors.SizeNESW);
        AddGrip("SW", HorizontalAlignment.Left, VerticalAlignment.Bottom, 14, 14, Cursors.SizeNESW);
    }

    /* ---- frame ----------------------------------------------------------- */

    public void SetFrame(Rect r)
    {
        Frame = r;
        Canvas.SetLeft(this, r.X);
        Canvas.SetTop(this, r.Y);
        Width = r.Width;
        Height = r.Height;
    }

    public void RefreshMaxIcon()
    {
        maxSlot.Children.Clear();
        var b = new GlassButton(null, Maximized ? "restore" : "maximize", GlassButton.Kind.Ghost, 14);
        b.Click += () => MaximizeRequested?.Invoke(this);
        maxSlot.Children.Add(b);
    }

    public void SetFocused(bool on)
    {
        focused = on;
        titleText.SetResourceReference(TextBlock.ForegroundProperty, on ? "Fg" : "Fg2");
        ShadowStrength = on ? 1 : 0.55;
        InvalidateVisual();
    }

    public bool IsFocusedWindow => focused;

    /* ---- drag & resize --------------------------------------------------- */

    private Point MouseInParent() => Mouse.GetPosition((IInputElement)Parent);

    private void OnBarDown(object sender, MouseButtonEventArgs e)
    {
        FocusRequested?.Invoke(this);
        if (e.ClickCount == 2) { MaximizeRequested?.Invoke(this); e.Handled = true; return; }
        if (Maximized) return;
        dragging = true;
        dragStart = MouseInParent();
        dragFrame = Frame;
        ((UIElement)sender).CaptureMouse();
        e.Handled = true;
    }

    private void OnBarMove(object sender, MouseEventArgs e)
    {
        if (!dragging || !((UIElement)sender).IsMouseCaptured) return;
        Point p = MouseInParent();
        double x = dragFrame.X + (p.X - dragStart.X);
        double y = Math.Max(44, dragFrame.Y + (p.Y - dragStart.Y));
        SetFrame(new Rect(x, y, dragFrame.Width, dragFrame.Height));
    }

    private void OnBarUp(object sender, MouseButtonEventArgs e)
    {
        if (!dragging) return;
        dragging = false;
        ((UIElement)sender).ReleaseMouseCapture();
        Point p = MouseInParent();
        double w = ((FrameworkElement)Parent).ActualWidth;
        if (p.Y <= 3) SnapRequested?.Invoke(this, "top");
        else if (p.X <= 3) SnapRequested?.Invoke(this, "left");
        else if (p.X >= w - 3) SnapRequested?.Invoke(this, "right");
    }

    private void AddGrip(string dir, HorizontalAlignment ha, VerticalAlignment va, double w, double h, Cursor cursor)
    {
        var grip = new Border { Background = Brushes.Transparent, HorizontalAlignment = ha, VerticalAlignment = va, Cursor = cursor };
        if (!double.IsNaN(w)) grip.Width = w;
        if (!double.IsNaN(h)) grip.Height = h;
        Grid.SetRowSpan(grip, 2);
        Point start = new Point();
        Rect startFrame = Rect.Empty;
        grip.MouseLeftButtonDown += (s, e) =>
        {
            if (Maximized) return;
            FocusRequested?.Invoke(this);
            start = MouseInParent(); startFrame = Frame;
            grip.CaptureMouse(); e.Handled = true;
        };
        grip.MouseMove += (s, e) =>
        {
            if (!grip.IsMouseCaptured) return;
            Point p = MouseInParent();
            double dx = p.X - start.X, dy = p.Y - start.Y;
            double x = startFrame.X, y = startFrame.Y, fw = startFrame.Width, fh = startFrame.Height;
            if (dir.Contains('W')) { double nw = Math.Max(MinW, fw - dx); x += fw - nw; fw = nw; }
            if (dir.Contains('E')) fw = Math.Max(MinW, fw + dx);
            if (dir.Contains('N')) { double nh = Math.Max(MinH, fh - dy); y += fh - nh; fh = nh; }
            if (dir.Contains('S')) fh = Math.Max(MinH, fh + dy);
            SetFrame(new Rect(x, Math.Max(44, y), fw, fh));
        };
        grip.MouseLeftButtonUp += (s, e) => { grip.ReleaseMouseCapture(); };
        Body.Children.Add(grip);
    }

    /* ---- open / minimise / close animations ------------------------------ */

    private void Origin(Point? scenePoint)
    {
        if (scenePoint.HasValue) { scale.CenterX = scenePoint.Value.X - Frame.X; scale.CenterY = scenePoint.Value.Y - Frame.Y; }
        else { scale.CenterX = Frame.Width / 2; scale.CenterY = Frame.Height / 2; }
    }

    private void Reset()
    {
        scale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
        scale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
        BeginAnimation(OpacityProperty, null);
        scale.ScaleX = 1; scale.ScaleY = 1; Opacity = 1;
    }

    private void Run(double fromScale, double toScale, double fromOpacity, double toOpacity, int ms, IEasingFunction ease, Action done)
    {
        var sx = new DoubleAnimation(fromScale, toScale, TimeSpan.FromMilliseconds(ms)) { EasingFunction = ease };
        var sy = new DoubleAnimation(fromScale, toScale, TimeSpan.FromMilliseconds(ms)) { EasingFunction = ease };
        var op = new DoubleAnimation(fromOpacity, toOpacity, TimeSpan.FromMilliseconds(Math.Max(80, ms - 60)));
        if (done != null) sx.Completed += (s, e) => done();
        scale.BeginAnimation(ScaleTransform.ScaleXProperty, sx);
        scale.BeginAnimation(ScaleTransform.ScaleYProperty, sy);
        BeginAnimation(OpacityProperty, op);
    }

    public void AnimateOpen(Point? from)
    {
        Minimized = false;
        Visibility = Visibility.Visible;
        if (Sys.Settings.D.ReduceMotion) { Reset(); return; }
        Origin(from);
        Run(from.HasValue ? 0.12 : 0.94, 1, 0, 1, 280, new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.22 }, () => Reset());
    }

    public void AnimateMinimize(Point? to, Action done)
    {
        Minimized = true;
        if (Sys.Settings.D.ReduceMotion) { Visibility = Visibility.Collapsed; done?.Invoke(); return; }
        Origin(to);
        Run(1, 0.12, 1, 0, 220, new CubicEase { EasingMode = EasingMode.EaseIn }, () => { Visibility = Visibility.Collapsed; done?.Invoke(); });
    }

    public void AnimateClose(Action done)
    {
        if (Sys.Settings.D.ReduceMotion) { done?.Invoke(); return; }
        Origin(null);
        IsHitTestVisible = false;
        Run(1, 0.94, 1, 0, 150, new CubicEase { EasingMode = EasingMode.EaseIn }, () => done?.Invoke());
    }
}
