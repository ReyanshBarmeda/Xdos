using Xdos.Shell.Apps;
using Xdos.Shell.Glass;
using Xdos.Shell.Ui;

namespace Xdos.Shell.Desktop;

/// <summary>
/// The desktop: wallpaper, windows, menubar, dock and overlays stacked in one scene.
/// Borderless and maximised by default; F11 toggles a normal window for debugging.
/// </summary>
public sealed class DesktopWindow : Window, IDesktop
{
    private readonly Grid scene = new Grid { ClipToBounds = true };
    private readonly WShapes.Rectangle wall = new WShapes.Rectangle();
    private readonly WindowManager wm;
    private readonly DockBar dock = new DockBar { HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Bottom, Margin = new Thickness(0, 0, 0, 12) };
    private readonly MenuBar menu = new MenuBar();
    private readonly Overlays overlays = new Overlays();
    private readonly DispatcherTimer timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
    private bool windowed;

    public DesktopWindow()
    {
        Title = "Xdos";
        WindowStyle = WindowStyle.None;
        WindowState = WindowState.Maximized;
        Background = Brushes.Black;
        FontFamily = Theme.Sans;
        UseLayoutRounding = true;
        MinWidth = 900; MinHeight = 600;
        Content = scene;

        Sys.ToastHandler = (text, error) => overlays.Toast(text, error);
        Backdrop.Scene = scene;
        wm = new WindowManager(this);
        wm.Work = WorkArea;
        wm.DockAnchor = dock.IconCenter;
        dock.IsRunning = wm.IsRunning;

        wall.MouseRightButtonUp += OnDesktopMenu;
        scene.Children.Add(wall);
        scene.Children.Add(wm.Layer);
        scene.Children.Add(menu);
        scene.Children.Add(dock);
        scene.Children.Add(overlays);

        wm.Changed += OnWindowsChanged;
        dock.Launch += def => LaunchOrFocus(def.Id);
        menu.LogoClicked += ShowXdosMenu;
        menu.SearchClicked += ToggleSpotlight;
        menu.QuickClicked += () => { if (overlays.Any) overlays.CloseAll(); else QuickPanel.Show(overlays); };

        scene.SizeChanged += (s, e) =>
        {
            Wallpaper.SceneSize = new Size(scene.ActualWidth, scene.ActualHeight);
            RefreshWall();
            wm.Relayout();
        };
        Sys.Settings.Changed += OnSettings;

        timer.Tick += (s, e) => OnTick();
        Loaded += (s, e) =>
        {
            Wallpaper.SceneSize = new Size(scene.ActualWidth, scene.ActualHeight);
            Wallpaper.Refresh();
            RefreshWall();
            dock.SetHidden(Sys.Settings.D.DockAutoHide);
            timer.Start();
            Sys.Toast("Welcome to Xdos. Press Ctrl+Space to search.");
        };
        Closing += (s, e) => { timer.Stop(); Sys.Fs.SaveIfDirty(); };
        PreviewKeyDown += OnKey;
        PreviewMouseMove += OnMouseMove;
    }

    /* ---- layout helpers -------------------------------------------------- */

    private Rect WorkArea()
    {
        double w = scene.ActualWidth > 0 ? scene.ActualWidth : 1280, h = scene.ActualHeight > 0 ? scene.ActualHeight : 800;
        double bottom = Sys.Settings.D.DockAutoHide ? 14 : Sys.Settings.D.DockSize + 38;
        return new Rect(8, 52, Math.Max(100, w - 16), Math.Max(100, h - 52 - bottom));
    }

    private void RefreshWall() { wall.Fill = Wallpaper.CreateBrush(new Point(0, 0)); }

    private void OnSettings(string key)
    {
        if (key == "*" || key == "Theme" || key == "WallpaperKind" || key == "WallpaperColor" || key == "WallpaperImage")
        {
            Wallpaper.Refresh();
            RefreshWall();
        }
        if (key == "*" || key == "DockAutoHide" || key == "DockSize")
        {
            dock.SetHidden(Sys.Settings.D.DockAutoHide && dock.IsHidden);
            if (!Sys.Settings.D.DockAutoHide) dock.SetHidden(false);
            wm.Relayout();
            dock.RefreshRunning();
        }
    }

    private void OnWindowsChanged()
    {
        dock.RefreshRunning();
        OsWindow a = wm.Active;
        menu.SetActive(a == null ? null : (string.IsNullOrEmpty(a.App.Title) ? a.Def.Name : a.App.Title));
    }

    private void OnTick()
    {
        menu.Tick();
        Sys.Fs.SaveIfDirty();
        double fbMb = scene.ActualWidth * scene.ActualHeight * 4 * 2 / 1048576.0;
        Sys.Kernel.Sample(fbMb, Sys.Fs.TotalBytes());
        OsWindow a = wm.Active;
        if (a != null) menu.SetActive(string.IsNullOrEmpty(a.App.Title) ? a.Def.Name : a.App.Title);
    }

    /* ---- input ----------------------------------------------------------- */

    private void OnMouseMove(object sender, MouseEventArgs e)
    {
        if (!Sys.Settings.D.DockAutoHide) return;
        double y = e.GetPosition(scene).Y, h = scene.ActualHeight;
        if (y >= h - 6) dock.SetHidden(false);
        else if (!dock.IsMouseOver && y < h - Sys.Settings.D.DockSize - 40) dock.SetHidden(true);
    }

    private void OnKey(object sender, KeyEventArgs e)
    {
        Key k = e.Key == Key.System ? e.SystemKey : e.Key;
        ModifierKeys mods = Keyboard.Modifiers;

        if (k == Key.Escape && overlays.Any) { overlays.CloseTop(); e.Handled = true; return; }
        if (k == Key.Space && (mods & ModifierKeys.Control) != 0) { ToggleSpotlight(); e.Handled = true; return; }
        if (k == Key.F11) { ToggleFullscreen(); e.Handled = true; return; }
        if ((mods & ModifierKeys.Alt) == 0 || overlays.Any) return;

        if (k >= Key.D1 && k <= Key.D5)
        {
            int i = k - Key.D1;
            if (i < AppRegistry.All.Count) LaunchOrFocus(AppRegistry.All[i].Id);
            e.Handled = true;
        }
        else if (k == Key.W) { wm.Close(wm.Active); e.Handled = true; }
        else if (k == Key.M) { wm.Minimize(wm.Active); e.Handled = true; }
        else if (k == Key.F) { wm.ToggleMaximize(wm.Active); e.Handled = true; }
    }

    private void ToggleSpotlight()
    {
        if (overlays.Any) overlays.CloseAll(); else Spotlight.Show(overlays, this);
    }

    private void ToggleFullscreen()
    {
        if (!windowed)
        {
            WindowState = WindowState.Normal;
            WindowStyle = WindowStyle.SingleBorderWindow;
            ResizeMode = ResizeMode.CanResize;
            Width = 1280; Height = 800;
            windowed = true;
        }
        else
        {
            WindowStyle = WindowStyle.None;
            WindowState = WindowState.Maximized;
            windowed = false;
        }
    }

    private void LaunchOrFocus(string id)
    {
        OsWindow w = wm.Windows.LastOrDefault(x => x.Def.Id == id);
        if (w == null) wm.Open(id);
        else if (w.Minimized) wm.Restore(w);
        else wm.Focus(w);
    }

    /* ---- menus ----------------------------------------------------------- */

    private void ShowXdosMenu()
    {
        if (overlays.Any) { overlays.CloseAll(); return; }
        var items = new List<MenuEntry>();
        foreach (AppDef def in AppRegistry.All)
        {
            string id = def.Id;
            items.Add(new MenuEntry(def.Name, def.Icon, () => OpenApp(id)));
        }
        items.Add(MenuEntry.Sep());
        items.Add(new MenuEntry("Toggle full screen", "maximize", ToggleFullscreen));
        items.Add(new MenuEntry("Quit Xdos Shell", "power", () => Close(), true));
        overlays.ShowMenu(new Point(10, 46), items);
    }

    private void OnDesktopMenu(object sender, MouseButtonEventArgs e)
    {
        var items = new List<MenuEntry>
        {
            new MenuEntry("New window: Files", "folder", () => OpenApp("files")),
            new MenuEntry("New window: Console", "terminal", () => OpenApp("console")),
            MenuEntry.Sep(),
            new MenuEntry(Theme.Dark ? "Switch to light" : "Switch to dark", Theme.Dark ? "sun" : "moon", () => Sys.Settings.Set("Theme", d => d.Theme = Theme.Dark ? "light" : "dark")),
            new MenuEntry("Settings", "settings", () => OpenApp("settings")),
        };
        overlays.ShowMenu(e.GetPosition(overlays), items);
        e.Handled = true;
    }

    /* ---- IDesktop / IShellHost ------------------------------------------- */

    public IReadOnlyList<string> AppIds => AppRegistry.All.Select(a => a.Id).ToList();

    public void OpenApp(string appId) => OpenApp(appId, null);

    public void OpenApp(string appId, string arg)
    {
        if (AppRegistry.Get(appId) == null) { Sys.Toast("No app named " + appId, true); return; }
        wm.Open(appId, arg);
    }

    public void OpenPath(string path)
    {
        if (Sys.Fs.IsDir(path)) wm.Open("files", path); else wm.Open("editor", path);
    }

    public void OpenEditor(string path) { wm.Open("editor", path); }

    public void SetTheme(string theme)
    {
        if (theme != "dark" && theme != "light" && theme != "auto") { Sys.Toast("Unknown theme: " + theme, true); return; }
        Sys.Settings.Set("Theme", d => d.Theme = theme);
    }

    public void Confirm(string title, string message, string okText, bool danger, Action onOk) => overlays.Confirm(title, message, okText, danger, onOk);

    public void Prompt(string title, string initial, string okText, Action<string> onOk) => overlays.Prompt(title, initial, okText, onOk);

    public void ShowMenu(MouseEventArgs at, List<MenuEntry> items) => overlays.ShowMenu(at.GetPosition(overlays), items);
}
