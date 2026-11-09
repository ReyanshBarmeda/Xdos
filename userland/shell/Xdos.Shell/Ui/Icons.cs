using System.Globalization;

namespace Xdos.Shell.Ui;

/// <summary>
/// Monoline icon set on a 24px grid (1.7 stroke). One weight, no gradients, no colour:
/// glyphs inherit the text brush so they follow theme and state.
/// </summary>
public static class Icons
{
    private static string F(double v) => v.ToString("0.###", CultureInfo.InvariantCulture);

    private static string RectP(double x, double y, double w, double h, double r) =>
        $"M{F(x + r)},{F(y)} H{F(x + w - r)} A{F(r)},{F(r)} 0 0 1 {F(x + w)},{F(y + r)} V{F(y + h - r)} A{F(r)},{F(r)} 0 0 1 {F(x + w - r)},{F(y + h)} " +
        $"H{F(x + r)} A{F(r)},{F(r)} 0 0 1 {F(x)},{F(y + h - r)} V{F(y + r)} A{F(r)},{F(r)} 0 0 1 {F(x + r)},{F(y)} Z ";

    private static string CircleP(double cx, double cy, double r) =>
        $"M{F(cx - r)},{F(cy)} A{F(r)},{F(r)} 0 1 0 {F(cx + r)},{F(cy)} A{F(r)},{F(r)} 0 1 0 {F(cx - r)},{F(cy)} Z ";

    private const string FolderBody = "M3.5,7.5 A1.5,1.5 0 0 1 5,6 H9.2 L11.2,8.3 H19 A1.5,1.5 0 0 1 20.5,10 V18 A1.5,1.5 0 0 1 19,19.5 H5 A1.5,1.5 0 0 1 3.5,18 Z";
    private const string FileBody = "M7,3.5 H13.5 L18,8 V19 A1.5,1.5 0 0 1 16.5,20.5 H7.5 A1.5,1.5 0 0 1 5.5,19 V5 A1.5,1.5 0 0 1 7,3.5 Z M13.5,3.5 V8 H18";

    private static readonly Dictionary<string, string> Paths = new Dictionary<string, string>
    {
        ["xdos"] = "M7,7 L17,17 M17,7 L7,17",
        ["grid"] = RectP(4, 4, 6.5, 6.5, 1.8) + RectP(13.5, 4, 6.5, 6.5, 1.8) + RectP(4, 13.5, 6.5, 6.5, 1.8) + RectP(13.5, 13.5, 6.5, 6.5, 1.8),
        ["folder"] = FolderBody,
        ["folderPlus"] = FolderBody + " M12,11.5 V16.5 M9.5,14 H14.5",
        ["file"] = FileBody,
        ["filePlus"] = FileBody + " M12,11.5 V16.5 M9.5,14 H14.5",
        ["editor"] = FileBody + " M8.5,12.5 H15.5 M8.5,16 H13",
        ["terminal"] = RectP(3.5, 4.5, 17, 15, 3.2) + "M7.8,10 L10.7,12.5 L7.8,15 M13,15.2 H16.4",
        ["monitor"] = "M3.5,12 H7.5 L9.9,5.8 L14.1,18.2 L16.5,12 H20.5",
        ["settings"] = "M4,7.5 H12.5 M17,7.5 H20 M4,16.5 H7 M11.5,16.5 H20 " + CircleP(14.7, 7.5, 2.2) + CircleP(9.3, 16.5, 2.2),
        ["search"] = CircleP(10.8, 10.8, 5.6) + "M15,15 L19.5,19.5",
        ["chevronLeft"] = "M14.5,6 L8.5,12 L14.5,18",
        ["chevronRight"] = "M9.5,6 L15.5,12 L9.5,18",
        ["chevronUp"] = "M6,14.5 L12,8.5 L18,14.5",
        ["chevronDown"] = "M6,9.5 L12,15.5 L18,9.5",
        ["plus"] = "M12,5 V19 M5,12 H19",
        ["x"] = "M6.5,6.5 L17.5,17.5 M17.5,6.5 L6.5,17.5",
        ["minus"] = "M6,12 H18",
        ["check"] = "M5.5,12.5 L9.7,16.7 L18.5,7.5",
        ["trash"] = "M5,7 H19 M10,7 V5 H14 V7 M7,7 L7.8,19 H16.2 L17,7 M10.5,10.5 V16 M13.5,10.5 V16",
        ["pencil"] = "M5,19 L5.9,15 L16.4,4.5 A1.8,1.8 0 0 1 19,4.5 L19.5,5 A1.8,1.8 0 0 1 19.5,7.6 L9,18.1 Z",
        ["save"] = "M5,5.5 A1.5,1.5 0 0 1 6.5,4 H16 L19,7 V18.5 A1.5,1.5 0 0 1 17.5,20 H6.5 A1.5,1.5 0 0 1 5,18.5 Z M8.5,4 V8.5 H14.5 V4 M8.5,20 V14.5 H15.5 V20",
        ["upload"] = "M12,15 V4.5 M8,8.5 L12,4.5 L16,8.5 M5,15 V18.5 A1.5,1.5 0 0 0 6.5,20 H17.5 A1.5,1.5 0 0 0 19,18.5 V15",
        ["moon"] = "M19.5,14.2 A7.8,7.8 0 0 1 9.8,4.5 A7.8,7.8 0 1 0 19.5,14.2 Z",
        ["sun"] = CircleP(12, 12, 4) + "M12,3 V5 M12,19 V21 M3,12 H5 M19,12 H21 M5.6,5.6 L7,7 M17,17 L18.4,18.4 M5.6,18.4 L7,17 M17,7 L18.4,5.6",
        ["glass"] = "M12,3.5 C15.2,7.5 18,10.3 18,13.7 A6,6 0 0 1 6,13.7 C6,10.3 8.8,7.5 12,3.5 Z M9.2,14.2 A3,3 0 0 0 11.6,16.8",
        ["dock"] = RectP(3.5, 5, 17, 14, 3.2) + RectP(7, 14.3, 10, 2.7, 1.35),
        ["motion"] = "M4,12 H7.5 M9.5,12 H13 M15,12 H20 M6,7.5 H11 M13,7.5 H17 M6,16.5 H10 M12,16.5 H18",
        ["cpu"] = RectP(6.5, 6.5, 11, 11, 2.4) + "M9.5,3.5 V6.5 M14.5,3.5 V6.5 M9.5,17.5 V20.5 M14.5,17.5 V20.5 M3.5,9.5 H6.5 M3.5,14.5 H6.5 M17.5,9.5 H20.5 M17.5,14.5 H20.5",
        ["drive"] = RectP(3.5, 6, 17, 12, 3) + "M7,14.5 H7.01 M10.5,14.5 H17",
        ["home"] = "M4.5,11 L12,4.5 L19.5,11 V19 A1,1 0 0 1 18.5,20 H15 V15 H9 V20 H5.5 A1,1 0 0 1 4.5,19 Z",
        ["image"] = RectP(4, 5, 16, 14, 2.6) + CircleP(9, 10, 1.5) + "M5,17 L9.5,13 L12.5,15.5 L16,12 L19,15",
        ["power"] = "M12,4 V12 M7.2,7 A7,7 0 1 0 16.8,7",
        ["maximize"] = RectP(5.5, 5.5, 13, 13, 2.5),
        ["restore"] = RectP(4.5, 8.5, 11, 11, 2.2) + "M8.5,8.5 V6.7 A2.2,2.2 0 0 1 10.7,4.5 H17.3 A2.2,2.2 0 0 1 19.5,6.7 V13.3 A2.2,2.2 0 0 1 17.3,15.5 H15.5",
        ["info"] = CircleP(12, 12, 8) + "M12,11 V16 M12,8 H12.01",
    };

    private static readonly Dictionary<string, Geometry> Cache = new Dictionary<string, Geometry>();

    private static Geometry Geo(string name)
    {
        if (!Cache.TryGetValue(name, out Geometry g))
        {
            string data = Paths.TryGetValue(name, out string d) ? d : Paths["file"];
            g = Geometry.Parse(data);
            g.Freeze();
            Cache[name] = g;
        }
        return g;
    }

    /// <summary>A stroked glyph that follows the named brush resource ("Fg", "Fg2", "OnAccent", ...).</summary>
    public static FrameworkElement Make(string name, double size = 18, string brushKey = "Fg")
    {
        var path = new WShapes.Path
        {
            Data = Geo(name),
            StrokeThickness = 1.7,
            StrokeStartLineCap = PenLineCap.Round,
            StrokeEndLineCap = PenLineCap.Round,
            StrokeLineJoin = PenLineJoin.Round,
            Fill = null,
        };
        path.SetResourceReference(WShapes.Shape.StrokeProperty, brushKey);
        var canvas = new Canvas { Width = 24, Height = 24, IsHitTestVisible = false };
        canvas.Children.Add(path);
        return new Viewbox { Width = size, Height = size, Child = canvas, Stretch = Stretch.Uniform, IsHitTestVisible = false };
    }
}
