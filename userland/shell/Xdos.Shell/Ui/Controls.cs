namespace Xdos.Shell.Ui;

/// <summary>Small helpers to build UI in code. Brushes are named resources so themes apply live.</summary>
public static class U
{
    public static TextBlock Text(string text, double size = 13, string brush = "Fg", FontWeight? weight = null, bool mono = false)
    {
        var t = new TextBlock
        {
            Text = text,
            FontSize = size,
            FontFamily = mono ? Theme.Mono : Theme.Sans,
            FontWeight = weight ?? FontWeights.Normal,
            VerticalAlignment = VerticalAlignment.Center,
            TextTrimming = TextTrimming.CharacterEllipsis,
        };
        t.SetResourceReference(TextBlock.ForegroundProperty, brush);
        return t;
    }

    public static void Bg(Border b, string key) => b.SetResourceReference(Border.BackgroundProperty, key);
    public static void Bg(Panel p, string key) => p.SetResourceReference(Panel.BackgroundProperty, key);
    public static void Stroke(Border b, string key) => b.SetResourceReference(Border.BorderBrushProperty, key);

    public static Border Divider(bool vertical = false, string key = "Hair")
    {
        var b = new Border { Width = vertical ? 1 : double.NaN, Height = vertical ? double.NaN : 1, IsHitTestVisible = false };
        Bg(b, key);
        return b;
    }

    public static Rect Bounds(FrameworkElement el, FrameworkElement relativeTo)
    {
        try { return el.TransformToVisual(relativeTo).TransformBounds(new Rect(0, 0, el.ActualWidth, el.ActualHeight)); }
        catch (InvalidOperationException) { return Rect.Empty; }
    }

    public static void Fade(UIElement el, double to, double ms = 160)
    {
        if (Sys.Settings.D.ReduceMotion) { el.BeginAnimation(UIElement.OpacityProperty, null); el.Opacity = to; return; }
        el.BeginAnimation(UIElement.OpacityProperty, new DoubleAnimation(to, TimeSpan.FromMilliseconds(ms)) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } });
    }
}

/// <summary>Flat button that lives on glass: normal / primary / danger / ghost.</summary>
public sealed class GlassButton : Border
{
    public enum Kind { Normal, Primary, Danger, Ghost }

    public event Action Click;
    private readonly Kind kind;
    private bool hover, down;

    public GlassButton(string text, string icon = null, Kind kind = Kind.Normal, double iconSize = 15)
    {
        this.kind = kind;
        string fgKey = kind == Kind.Primary || kind == Kind.Danger ? "OnAccent" : "Fg";
        Height = 28;
        CornerRadius = new CornerRadius(9);
        Cursor = Cursors.Hand;
        Focusable = true;
        Padding = text == null ? new Thickness(0) : new Thickness(10, 0, 10, 0);
        if (text == null) Width = 28;
        var row = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        if (icon != null)
        {
            FrameworkElement ic = Icons.Make(icon, iconSize, fgKey);
            if (text != null) ic.Margin = new Thickness(0, 0, 6, 0);
            row.Children.Add(ic);
        }
        if (text != null) row.Children.Add(U.Text(text, 12.5, fgKey, FontWeights.Medium));
        Child = row;
        Refresh();

        MouseEnter += (s, e) => { hover = true; Refresh(); };
        MouseLeave += (s, e) => { hover = false; down = false; Refresh(); };
        MouseLeftButtonDown += (s, e) => { down = true; Focus(); CaptureMouse(); Refresh(); e.Handled = true; };
        MouseLeftButtonUp += (s, e) =>
        {
            bool fire = down && IsMouseOver;
            down = false; ReleaseMouseCapture(); Refresh();
            if (fire && IsEnabled) Click?.Invoke();
            e.Handled = true;
        };
        KeyDown += (s, e) => { if (e.Key == Key.Enter || e.Key == Key.Space) { Click?.Invoke(); e.Handled = true; } };
        IsEnabledChanged += (s, e) => Opacity = IsEnabled ? 1 : 0.42;
    }

    private void Refresh()
    {
        string key;
        switch (kind)
        {
            case Kind.Primary: key = "Accent"; break;
            case Kind.Danger: key = "Danger"; break;
            case Kind.Ghost: key = down ? "CtlPress" : hover ? "CtlHover" : null; break;
            default: key = down ? "CtlPress" : hover ? "CtlHover" : "Ctl"; break;
        }
        if (key == null) Background = Brushes.Transparent; else this.SetResourceReference(BackgroundProperty, key);
        Opacity = !IsEnabled ? 0.42 : (kind == Kind.Primary || kind == Kind.Danger) && down ? 0.82 : 1;
    }
}

/// <summary>Pill switch with a spring-ish knob.</summary>
public sealed class GlassSwitch : FrameworkElement
{
    public static readonly DependencyProperty PosProperty = DependencyProperty.Register(
        nameof(Pos), typeof(double), typeof(GlassSwitch), new FrameworkPropertyMetadata(0.0, FrameworkPropertyMetadataOptions.AffectsRender));

    public double Pos { get => (double)GetValue(PosProperty); set => SetValue(PosProperty, value); }
    public bool IsOn { get; private set; }
    public event Action<bool> Toggled;

    public GlassSwitch(bool on)
    {
        Width = 42; Height = 24; Cursor = Cursors.Hand; Focusable = true;
        IsOn = on; Pos = on ? 1 : 0;
        MouseLeftButtonUp += (s, e) => Set(!IsOn, true);
        KeyDown += (s, e) => { if (e.Key == Key.Space || e.Key == Key.Enter) { Set(!IsOn, true); e.Handled = true; } };
    }

    public void Set(bool on, bool notify)
    {
        IsOn = on;
        double to = on ? 1 : 0;
        if (Sys.Settings.D.ReduceMotion) { BeginAnimation(PosProperty, null); Pos = to; }
        else BeginAnimation(PosProperty, new DoubleAnimation(to, TimeSpan.FromMilliseconds(220)) { EasingFunction = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.35 } });
        if (notify) Toggled?.Invoke(on);
    }

    protected override void OnRender(DrawingContext dc)
    {
        Brush off = (Brush)TryFindResource("CtlPress") ?? Brushes.Gray;
        Brush on = (Brush)TryFindResource("Accent") ?? Brushes.DeepSkyBlue;
        double p = Math.Max(0, Math.Min(1, Pos));
        dc.DrawRoundedRectangle(off, null, new Rect(0, 0, 42, 24), 12, 12);
        dc.PushOpacity(p);
        dc.DrawRoundedRectangle(on, null, new Rect(0, 0, 42, 24), 12, 12);
        dc.Pop();
        double x = 3 + p * 18;
        dc.DrawEllipse(new SolidColorBrush(Color.FromArgb(60, 0, 0, 0)), null, new Point(x + 9, 13), 9, 9);
        dc.DrawEllipse(Brushes.White, null, new Point(x + 9, 12), 9, 9);
    }
}

/// <summary>Horizontal slider with accent fill.</summary>
public sealed class GlassSlider : FrameworkElement
{
    public static readonly DependencyProperty ValueProperty = DependencyProperty.Register(
        nameof(Value), typeof(double), typeof(GlassSlider), new FrameworkPropertyMetadata(0.0, FrameworkPropertyMetadataOptions.AffectsRender));

    public double Value { get => (double)GetValue(ValueProperty); set => SetValue(ValueProperty, value); }
    public double Min { get; }
    public double Max { get; }
    public event Action<double> ValueChanged;

    public GlassSlider(double min, double max, double value)
    {
        Min = min; Max = max; Value = value;
        Height = 24; MinWidth = 120; Cursor = Cursors.Hand; Focusable = true;
        MouseLeftButtonDown += (s, e) => { CaptureMouse(); Update(e); e.Handled = true; };
        MouseMove += (s, e) => { if (IsMouseCaptured) Update(e); };
        MouseLeftButtonUp += (s, e) => { ReleaseMouseCapture(); e.Handled = true; };
        KeyDown += (s, e) =>
        {
            double step = (Max - Min) / 20;
            if (e.Key == Key.Left) { Commit(Value - step); e.Handled = true; }
            else if (e.Key == Key.Right) { Commit(Value + step); e.Handled = true; }
        };
    }

    private void Update(MouseEventArgs e)
    {
        double w = Math.Max(1, ActualWidth - 16);
        double t = Math.Max(0, Math.Min(1, (e.GetPosition(this).X - 8) / w));
        Commit(Min + t * (Max - Min));
    }

    private void Commit(double v)
    {
        v = Math.Round(Math.Max(Min, Math.Min(Max, v)));
        if (Math.Abs(v - Value) < 0.5) return;
        Value = v;
        ValueChanged?.Invoke(v);
    }

    protected override void OnRender(DrawingContext dc)
    {
        Brush track = (Brush)TryFindResource("CtlPress") ?? Brushes.Gray;
        Brush fill = (Brush)TryFindResource("Accent") ?? Brushes.DeepSkyBlue;
        double w = ActualWidth, cy = ActualHeight / 2;
        double t = Max > Min ? (Value - Min) / (Max - Min) : 0;
        double x = 8 + t * Math.Max(0, w - 16);
        dc.DrawRoundedRectangle(track, null, new Rect(8, cy - 2, Math.Max(0, w - 16), 4), 2, 2);
        dc.DrawRoundedRectangle(fill, null, new Rect(8, cy - 2, Math.Max(0, x - 8), 4), 2, 2);
        dc.DrawEllipse(new SolidColorBrush(Color.FromArgb(70, 0, 0, 0)), null, new Point(x, cy + 1), 8.5, 8.5);
        dc.DrawEllipse(Brushes.White, null, new Point(x, cy), 8.5, 8.5);
    }
}

/// <summary>Segmented control: one selected item.</summary>
public sealed class Segmented : Border
{
    private readonly List<Border> cells = new List<Border>();
    private readonly List<TextBlock> labels = new List<TextBlock>();
    public int Selected { get; private set; }
    public event Action<int> Changed;

    public Segmented(string[] items, int selected)
    {
        CornerRadius = new CornerRadius(10);
        Padding = new Thickness(2);
        U.Bg(this, "Ctl");
        HorizontalAlignment = HorizontalAlignment.Left;
        var row = new StackPanel { Orientation = Orientation.Horizontal };
        for (int i = 0; i < items.Length; i++)
        {
            int idx = i;
            var label = U.Text(items[i], 12.5, "Fg", FontWeights.Medium);
            label.Margin = new Thickness(14, 0, 14, 0);
            var cell = new Border { CornerRadius = new CornerRadius(8), Height = 26, Child = label, Cursor = Cursors.Hand };
            cell.MouseLeftButtonUp += (s, e) => { if (Selected != idx) { Select(idx); Changed?.Invoke(idx); } };
            cells.Add(cell); labels.Add(label); row.Children.Add(cell);
        }
        Child = row;
        Select(selected);
    }

    public void Select(int i)
    {
        Selected = i;
        for (int k = 0; k < cells.Count; k++)
        {
            if (k == i) cells[k].SetResourceReference(Border.BackgroundProperty, "CtlPress");
            else cells[k].Background = Brushes.Transparent;
        }
    }
}

/// <summary>Single-line text input with a rounded field and accent focus ring.</summary>
public sealed class Input : Border
{
    public TextBox Box { get; }
    public event Action Submitted;

    public string Text { get => Box.Text; set => Box.Text = value; }

    public Input(string placeholder = null, bool mono = false)
    {
        CornerRadius = new CornerRadius(9);
        Height = 28;
        BorderThickness = new Thickness(1);
        U.Bg(this, "Ctl");
        U.Stroke(this, "Hair2");
        Box = new TextBox
        {
            Background = Brushes.Transparent,
            BorderThickness = new Thickness(0),
            Padding = new Thickness(9, 0, 9, 0),
            VerticalContentAlignment = VerticalAlignment.Center,
            FontSize = 12.5,
            FontFamily = mono ? Theme.Mono : Theme.Sans,
            VerticalScrollBarVisibility = ScrollBarVisibility.Hidden,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden,
            Tag = placeholder,
        };
        Box.SetResourceReference(TextBox.ForegroundProperty, "Fg");
        Box.SetResourceReference(TextBox.CaretBrushProperty, "Fg");
        Box.SetResourceReference(TextBox.SelectionBrushProperty, "AccentSel");
        var hint = U.Text(placeholder ?? "", 12.5, "Fg3");
        hint.Margin = new Thickness(10, 0, 0, 0);
        hint.IsHitTestVisible = false;
        var grid = new Grid();
        grid.Children.Add(hint);
        grid.Children.Add(Box);
        Child = grid;
        Box.TextChanged += (s, e) => hint.Visibility = Box.Text.Length == 0 && placeholder != null ? Visibility.Visible : Visibility.Collapsed;
        hint.Visibility = placeholder != null ? Visibility.Visible : Visibility.Collapsed;
        Box.GotKeyboardFocus += (s, e) => U.Stroke(this, "Accent");
        Box.LostKeyboardFocus += (s, e) => U.Stroke(this, "Hair2");
        Box.KeyDown += (s, e) => { if (e.Key == Key.Enter) Submitted?.Invoke(); };
    }
}

/// <summary>ScrollViewer without the chunky system scrollbar: a slim indicator fades in while scrolling.</summary>
public sealed class ScrollArea : Grid
{
    public ScrollViewer Viewer { get; }
    private readonly Border thumb;

    public ScrollArea(UIElement content, bool horizontal = false)
    {
        Viewer = new ScrollViewer
        {
            VerticalScrollBarVisibility = ScrollBarVisibility.Hidden,
            HorizontalScrollBarVisibility = horizontal ? ScrollBarVisibility.Hidden : ScrollBarVisibility.Disabled,
            Content = content,
            Focusable = false,
        };
        thumb = new Border { Width = 3, CornerRadius = new CornerRadius(1.5), HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 0, 2, 0), Opacity = 0, IsHitTestVisible = false };
        U.Bg(thumb, "Fg3");
        Children.Add(Viewer);
        Children.Add(thumb);
        Viewer.ScrollChanged += (s, e) => UpdateThumb();
        SizeChanged += (s, e) => UpdateThumb();
    }

    private void UpdateThumb()
    {
        double vp = Viewer.ViewportHeight, ext = Viewer.ExtentHeight;
        if (ext <= vp + 0.5 || vp <= 0) { thumb.Opacity = 0; return; }
        double h = Math.Max(28, vp / ext * vp);
        double top = ext - vp > 0 ? Viewer.VerticalOffset / (ext - vp) * (vp - h) : 0;
        thumb.Height = h;
        thumb.Margin = new Thickness(0, top, 2, 0);
        thumb.BeginAnimation(OpacityProperty, new DoubleAnimationUsingKeyFrames
        {
            KeyFrames =
            {
                new LinearDoubleKeyFrame(0.9, KeyTime.FromTimeSpan(TimeSpan.Zero)),
                new LinearDoubleKeyFrame(0.9, KeyTime.FromTimeSpan(TimeSpan.FromMilliseconds(700))),
                new LinearDoubleKeyFrame(0, KeyTime.FromTimeSpan(TimeSpan.FromMilliseconds(1100))),
            },
        });
    }

    public void ScrollToEnd() => Viewer.ScrollToEnd();
}
