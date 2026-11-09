using System.Windows.Media.Imaging;
using Xdos.Shell.Ui;

namespace Xdos.Shell.Glass;

/// <summary>
/// The desktop wallpaper: a flat colour (default) or an image the user picks.
/// Nothing is generated or bundled. Glass panels paint the same wallpaper behind themselves
/// through <see cref="CreateBrush"/> so blur and refraction see exactly what is on screen.
/// </summary>
public static class Wallpaper
{
    /// <summary>Bumped whenever the look changes so panels know to rebuild their backdrop brush.</summary>
    public static int Version { get; private set; }

    /// <summary>Size of the desktop surface in DIPs (set by the desktop window on resize).</summary>
    public static Size SceneSize { get; set; } = new Size(1280, 800);

    private static BitmapImage image;
    private static string loadedPath = "";

    public static bool IsImage => image != null && Sys.Settings.D.WallpaperKind == "image";

    public static void Refresh()
    {
        var d = Sys.Settings.D;
        if (d.WallpaperKind == "image" && !string.IsNullOrEmpty(d.WallpaperImage))
        {
            if (d.WallpaperImage != loadedPath || image == null)
            {
                image = Load(d.WallpaperImage);
                loadedPath = d.WallpaperImage;
            }
        }
        else
        {
            image = null; loadedPath = "";
        }
        Version++;
    }

    private static BitmapImage Load(string path)
    {
        try
        {
            if (!File.Exists(path)) return null;
            var bmp = new BitmapImage();
            bmp.BeginInit();
            bmp.UriSource = new Uri(path, UriKind.Absolute);
            bmp.CacheOption = BitmapCacheOption.OnLoad;       // do not keep the file locked
            bmp.DecodePixelWidth = 2560;                      // plenty for a desktop, keeps memory sane
            bmp.EndInit();
            bmp.Freeze();
            return bmp;
        }
        catch (Exception) { return null; }
    }

    public static Color SolidColor
    {
        get
        {
            var d = Sys.Settings.D;
            return d.WallpaperKind == "solid" ? Theme.Hex(d.WallpaperColor) : Theme.DefaultWallpaper;
        }
    }

    /// <summary>
    /// A brush that paints the desktop. <paramref name="origin"/> is the scene point that
    /// should land on the local (0,0) of the element the brush fills.
    /// </summary>
    public static Brush CreateBrush(Point origin)
    {
        if (IsImage)
        {
            return new ImageBrush(image)
            {
                Stretch = Stretch.UniformToFill,
                AlignmentX = AlignmentX.Center,
                AlignmentY = AlignmentY.Center,
                ViewportUnits = BrushMappingMode.Absolute,
                Viewport = new Rect(0, 0, Math.Max(1, SceneSize.Width), Math.Max(1, SceneSize.Height)),
                TileMode = TileMode.None,
                Transform = new TranslateTransform(-origin.X, -origin.Y),
            };
        }
        return new SolidColorBrush(SolidColor);
    }
}
