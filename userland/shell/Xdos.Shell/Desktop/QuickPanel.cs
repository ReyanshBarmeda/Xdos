using Xdos.Shell.Ui;

namespace Xdos.Shell.Desktop;

/// <summary>Drop-down from the menubar: the handful of settings you reach for most.</summary>
public static class QuickPanel
{
    private static FrameworkElement Labeled(string label, FrameworkElement control)
    {
        var g = new StackPanel { Margin = new Thickness(0, 0, 0, 14) };
        var l = U.Text(label, 11.5, "Fg3", FontWeights.Medium);
        l.Margin = new Thickness(2, 0, 0, 7);
        g.Children.Add(l);
        g.Children.Add(control);
        return g;
    }

    public static void Show(Overlays overlays)
    {
        var d = Sys.Settings.D;
        var panel = new Glass.GlassPanel("TintPop", 20)
        {
            Lens = true, Width = 300, HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top,
            Margin = new Thickness(0, 54, 12, 0), ShadowStrength = 1.1,
        };
        var col = new StackPanel { Margin = new Thickness(18, 16, 18, 4) };

        string[] themes = { "dark", "light", "auto" };
        var theme = new Segmented(new[] { "Dark", "Light", "Auto" }, Math.Max(0, Array.IndexOf(themes, d.Theme)));
        theme.Changed += i => Sys.Settings.Set("Theme", s => s.Theme = themes[i]);
        col.Children.Add(Labeled("Appearance", theme));

        col.Children.Add(Labeled("Accent", Swatches.Accent(d.Accent, hex => Sys.Settings.Set("Accent", s => s.Accent = hex))));

        string[] glass = { "high", "balanced", "solid" };
        var quality = new Segmented(new[] { "High", "Balanced", "Solid" }, Math.Max(0, Array.IndexOf(glass, d.Glass)));
        quality.Changed += i => Sys.Settings.Set("Glass", s => s.Glass = glass[i]);
        col.Children.Add(Labeled("Glass", quality));

        var blur = new GlassSlider(0, 40, d.Blur);
        blur.ValueChanged += v => Sys.Settings.Set("Blur", s => s.Blur = (int)v);
        col.Children.Add(Labeled("Blur", blur));

        var motion = new Grid();
        motion.Children.Add(U.Text("Reduce motion", 12.5, "Fg"));
        var sw = new GlassSwitch(d.ReduceMotion) { HorizontalAlignment = HorizontalAlignment.Right };
        sw.Toggled += on => Sys.Settings.Set("ReduceMotion", s => s.ReduceMotion = on);
        motion.Children.Add(sw);
        col.Children.Add(motion);
        col.Children.Add(new Border { Height = 14 });

        panel.Body.Children.Add(col);
        overlays.Show(panel, false);
    }
}
