using Xdos.Shell.Core;
using Xdos.Shell.Ui;

namespace Xdos.Shell.Apps;

/// <summary>Settings: appearance, wallpaper, glass, dock, motion. Changes apply live and persist.</summary>
public sealed class PrefsApp : AppBase
{
    public override FrameworkElement Build(string arg)
    {
        SetTitle("Settings");
        SettingsData d = Sys.Settings.D;
        var page = new StackPanel { Margin = new Thickness(24, 14, 24, 24) };

        // Appearance
        page.Children.Add(Head("APPEARANCE"));
        var theme = new Segmented(new[] { "Dark", "Light", "Auto" }, IndexOf(new[] { "dark", "light", "auto" }, d.Theme));
        theme.Changed += i => Sys.Settings.Set("Theme", s => s.Theme = new[] { "dark", "light", "auto" }[i]);
        page.Children.Add(Row("Theme", null, theme));
        page.Children.Add(Row("Accent colour", null, Swatches.Accent(d.Accent, hex => Sys.Settings.Set("Accent", s => s.Accent = hex))));

        // Wallpaper
        page.Children.Add(Head("WALLPAPER"));
        var wallHost = new StackPanel();
        var kind = new Segmented(new[] { "Default", "Colour", "Image" }, IndexOf(new[] { "default", "solid", "image" }, d.WallpaperKind));
        FrameworkElement colours = Swatches.Wallpaper(d.WallpaperColor, hex => Sys.Settings.Set("WallpaperColor", s => { s.WallpaperColor = hex; s.WallpaperKind = "solid"; }));
        var imageRow = new StackPanel { Orientation = Orientation.Horizontal };
        TextBlock imageName = U.Text(NameOf(d.WallpaperImage), 12, "Fg3");
        imageName.Margin = new Thickness(0, 0, 10, 0);
        imageName.MaxWidth = 200;
        var choose = new GlassButton("Choose image", "image");
        choose.Click += () =>
        {
            var dlg = new Microsoft.Win32.OpenFileDialog { Filter = "Images|*.png;*.jpg;*.jpeg;*.bmp", Title = "Choose wallpaper" };
            if (dlg.ShowDialog(Application.Current.MainWindow) == true)
            {
                string f = dlg.FileName;
                Sys.Settings.Set("WallpaperImage", s => { s.WallpaperImage = f; s.WallpaperKind = "image"; });
                imageName.Text = NameOf(f);
                kind.Select(2);
            }
        };
        imageRow.Children.Add(imageName); imageRow.Children.Add(choose);

        void ShowKind(int i)
        {
            wallHost.Children.Clear();
            if (i == 1) wallHost.Children.Add(colours);
            else if (i == 2) wallHost.Children.Add(imageRow);
        }
        kind.Changed += i =>
        {
            string k = new[] { "default", "solid", "image" }[i];
            Sys.Settings.Set("WallpaperKind", s => s.WallpaperKind = k);
            ShowKind(i);
        };
        page.Children.Add(Row("Wallpaper", "Flat colour or your own image. Nothing generated.", kind));
        ShowKind(kind.Selected);
        wallHost.Margin = new Thickness(0, 0, 0, 6);
        page.Children.Add(wallHost);

        // Glass
        page.Children.Add(Head("GLASS"));
        var quality = new Segmented(new[] { "High", "Balanced", "Solid" }, IndexOf(new[] { "high", "balanced", "solid" }, d.Glass));
        quality.Changed += i => Sys.Settings.Set("Glass", s => s.Glass = new[] { "high", "balanced", "solid" }[i]);
        page.Children.Add(Row("Quality", "Solid is the fastest on older GPUs.", quality));
        page.Children.Add(Row("Blur", null, Slider(0, 40, d.Blur, v => Sys.Settings.Set("Blur", s => s.Blur = (int)v))));

        // Dock
        page.Children.Add(Head("DOCK"));
        page.Children.Add(Row("Icon size", null, Slider(40, 72, d.DockSize, v => Sys.Settings.Set("DockSize", s => s.DockSize = (int)v))));
        page.Children.Add(Row("Magnification", null, Slider(0, 100, d.DockMagnify, v => Sys.Settings.Set("DockMagnify", s => s.DockMagnify = (int)v))));
        page.Children.Add(Row("Auto-hide", null, Switch(d.DockAutoHide, on => Sys.Settings.Set("DockAutoHide", s => s.DockAutoHide = on))));

        // Motion
        page.Children.Add(Head("MOTION"));
        page.Children.Add(Row("Reduce motion", "Turns off bounces, zooms and fades.", Switch(d.ReduceMotion, on => Sys.Settings.Set("ReduceMotion", s => s.ReduceMotion = on))));

        // About
        page.Children.Add(Head("ABOUT"));
        page.Children.Add(Row("Xdos Shell", "Userland desktop for the Xdos kernel.", U.Text("0.1", 12.5, "Fg2")));
        page.Children.Add(Row("Kernel bridge", null, U.Text(KernelBridge.BridgeName, 12.5, "Fg2")));
        page.Children.Add(Row("Storage", null, U.Text(Sys.DataDir, 11.5, "Fg3", null, true)));
        var reset = new GlassButton("Reset settings", null, GlassButton.Kind.Danger);
        reset.Click += () => Desktop.Confirm("Reset settings?", "Theme, wallpaper, glass and dock return to defaults. Files are kept.", "Reset", true, () =>
        {
            Sys.Settings.Reset();
            Sys.Toast("Settings reset. Reopen this window to see them.");
        });
        var wipe = new GlassButton("Reset files", null, GlassButton.Kind.Ghost);
        wipe.Click += () => Desktop.Confirm("Reset files?", "Every file and folder is replaced by the starter set.", "Reset files", true, () =>
        {
            Sys.Fs.Reset();
            Sys.Toast("Files reset");
        });
        var buttons = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 14, 0, 0) };
        buttons.Children.Add(reset);
        wipe.Margin = new Thickness(8, 0, 0, 0);
        buttons.Children.Add(wipe);
        page.Children.Add(buttons);

        return new ScrollArea(page);
    }

    private static int IndexOf(string[] a, string v) { int i = Array.IndexOf(a, v); return i < 0 ? 0 : i; }

    private static string NameOf(string file) => string.IsNullOrEmpty(file) ? "No image chosen" : Path.GetFileName(file);

    private static FrameworkElement Head(string text)
    {
        TextBlock t = U.Text(text, 10.5, "Fg3", FontWeights.SemiBold);
        t.Margin = new Thickness(0, 22, 0, 6);
        return t;
    }

    private static FrameworkElement Row(string label, string hint, FrameworkElement control)
    {
        var g = new Grid { MinHeight = 44 };
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var left = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 6, 12, 6) };
        left.Children.Add(U.Text(label, 13, "Fg"));
        if (hint != null) { TextBlock h = U.Text(hint, 11.5, "Fg3"); h.TextWrapping = TextWrapping.Wrap; h.Margin = new Thickness(0, 2, 0, 0); left.Children.Add(h); }
        control.VerticalAlignment = VerticalAlignment.Center;
        control.HorizontalAlignment = HorizontalAlignment.Right;
        Grid.SetColumn(control, 1);
        g.Children.Add(left); g.Children.Add(control);
        var wrap = new StackPanel();
        wrap.Children.Add(g);
        wrap.Children.Add(U.Divider(false, "Hair2"));
        return wrap;
    }

    private static FrameworkElement Slider(double min, double max, double value, Action<double> changed)
    {
        var host = new StackPanel { Orientation = Orientation.Horizontal };
        var slider = new GlassSlider(min, max, value) { Width = 170 };
        TextBlock val = U.Text(((int)value).ToString(), 12, "Fg2", null, true);
        val.Width = 34; val.TextAlignment = TextAlignment.Right;
        slider.ValueChanged += v => { val.Text = ((int)v).ToString(); changed(v); };
        host.Children.Add(slider); host.Children.Add(val);
        return host;
    }

    private static FrameworkElement Switch(bool on, Action<bool> changed)
    {
        var sw = new GlassSwitch(on);
        sw.Toggled += changed;
        return sw;
    }
}
