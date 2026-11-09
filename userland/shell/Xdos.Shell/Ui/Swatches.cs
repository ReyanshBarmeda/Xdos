namespace Xdos.Shell.Ui;

/// <summary>Colour dots for accent and wallpaper pickers.</summary>
public static class Swatches
{
    private static FrameworkElement Build(string[] colors, string[] names, string current, Action<string> pick)
    {
        var wrap = new WrapPanel();
        var dots = new List<Border>();
        for (int i = 0; i < colors.Length; i++)
        {
            string hex = colors[i];
            var dot = new Border
            {
                Width = 24, Height = 24, CornerRadius = new CornerRadius(12),
                Margin = new Thickness(0, 0, 8, 6), Cursor = Cursors.Hand,
                Background = new SolidColorBrush(Theme.Hex(hex)),
                BorderThickness = new Thickness(2),
                BorderBrush = Brushes.Transparent,
                ToolTip = names[i],
                Tag = hex,
            };
            dot.MouseLeftButtonUp += (s, e) => { pick(hex); Mark(dots, hex); };
            dots.Add(dot);
            wrap.Children.Add(dot);
        }
        Mark(dots, current);
        return wrap;
    }

    private static void Mark(List<Border> dots, string hex)
    {
        foreach (Border d in dots)
        {
            bool on = string.Equals((string)d.Tag, hex, StringComparison.OrdinalIgnoreCase);
            if (on) d.SetResourceReference(Border.BorderBrushProperty, "Fg");
            else d.BorderBrush = Brushes.Transparent;
        }
    }

    public static FrameworkElement Accent(string current, Action<string> pick) =>
        Build(Theme.AccentColors, Theme.AccentNames, current, pick);

    public static FrameworkElement Wallpaper(string current, Action<string> pick) =>
        Build(Theme.WallpaperColors, Theme.WallpaperNames, current, pick);
}
