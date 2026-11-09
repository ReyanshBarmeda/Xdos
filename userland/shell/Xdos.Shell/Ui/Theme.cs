using Microsoft.Win32;

namespace Xdos.Shell.Ui;

/// <summary>
/// Colour tokens. Everything is published as DynamicResource brushes on Application.Resources,
/// so a theme or accent change restyles the whole shell live without rebuilding any UI.
/// </summary>
public static class Theme
{
    public static bool Dark { get; private set; } = true;
    public static Color Accent { get; private set; } = Color.FromRgb(0x5A, 0xC8, 0xFF);
    public static event Action Changed;

    public static readonly FontFamily Sans = new FontFamily("Segoe UI Variable Text, Segoe UI, Arial");
    public static readonly FontFamily Mono = new FontFamily("Cascadia Mono, Consolas, Courier New");

    public static readonly string[] WallpaperNames = { "Graphite", "Midnight", "Ocean", "Plum", "Forest", "Rust", "Slate", "Mist", "Sand", "Sky" };
    public static readonly string[] WallpaperColors = { "#15171C", "#111A30", "#0F2B3A", "#271A37", "#12271E", "#2F1B16", "#2B303B", "#DFE5EE", "#ECE5D8", "#CFE0F5" };
    public static readonly string[] AccentNames = { "Cyan", "Blue", "Violet", "Pink", "Amber", "Green" };
    public static readonly string[] AccentColors = { "#5AC8FF", "#7AA2FF", "#B392F7", "#FF86BD", "#FFC45C", "#62E39A" };

    public static Color Hex(string hex)
    {
        try { return (Color)ColorConverter.ConvertFromString(hex); }
        catch (Exception) { return Color.FromRgb(0x5A, 0xC8, 0xFF); }
    }

    private static Color A(byte a, byte r, byte g, byte b) => Color.FromArgb(a, r, g, b);

    private static bool SystemIsLight()
    {
        try
        {
            object v = Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme", 1);
            return v is int i && i != 0;
        }
        catch (Exception) { return false; }
    }

    private static void Put(string key, Color c)
    {
        var b = new SolidColorBrush(c);
        b.Freeze();
        Application.Current.Resources[key] = b;
    }

    /// <summary>Wallpaper colour used when the wallpaper is "default".</summary>
    public static Color DefaultWallpaper => Dark ? Color.FromRgb(0x15, 0x1A, 0x26) : Color.FromRgb(0xDF, 0xE5, 0xEE);

    public static void Apply()
    {
        var s = Sys.Settings.D;
        Dark = s.Theme == "dark" || (s.Theme == "auto" && !SystemIsLight());
        Accent = Hex(s.Accent);
        Color acc = Accent;

        if (Dark)
        {
            Put("Fg", A(240, 255, 255, 255)); Put("Fg2", A(168, 255, 255, 255)); Put("Fg3", A(107, 255, 255, 255));
            Put("Hair", A(28, 255, 255, 255)); Put("Hair2", A(15, 255, 255, 255));
            Put("Ctl", A(23, 255, 255, 255)); Put("CtlHover", A(38, 255, 255, 255)); Put("CtlPress", A(56, 255, 255, 255));
            Put("Pane", A(12, 255, 255, 255));
            Put("Ok", Hex("#62E39A")); Put("Warn", Hex("#FFD073")); Put("Danger", Hex("#FF7A7A"));
            Put("TintBar", A(102, 30, 34, 46)); Put("TintDock", A(92, 36, 40, 54));
            Put("TintWin", A(143, 24, 28, 40)); Put("TintPop", A(173, 28, 32, 46));
            Put("Solid", Hex("#1B202C")); Put("Scrim", A(72, 0, 0, 0));
        }
        else
        {
            Put("Fg", A(230, 12, 16, 28)); Put("Fg2", A(158, 12, 16, 28)); Put("Fg3", A(102, 12, 16, 28));
            Put("Hair", A(26, 12, 16, 28)); Put("Hair2", A(13, 12, 16, 28));
            Put("Ctl", A(14, 12, 16, 28)); Put("CtlHover", A(26, 12, 16, 28)); Put("CtlPress", A(38, 12, 16, 28));
            Put("Pane", A(107, 255, 255, 255));
            Put("Ok", Hex("#14A455")); Put("Warn", Hex("#B97A00")); Put("Danger", Hex("#D9363E"));
            Put("TintBar", A(117, 255, 255, 255)); Put("TintDock", A(107, 255, 255, 255));
            Put("TintWin", A(143, 255, 255, 255)); Put("TintPop", A(184, 255, 255, 255));
            Put("Solid", Hex("#F2F4F8")); Put("Scrim", A(56, 20, 30, 50));
        }
        Put("Accent", acc);
        Put("AccentSel", A(86, acc.R, acc.G, acc.B));
        Put("AccentSoft", A(46, acc.R, acc.G, acc.B));
        Put("OnAccent", Hex("#04141F"));
        Put("White", Colors.White);
        Changed?.Invoke();
    }
}
