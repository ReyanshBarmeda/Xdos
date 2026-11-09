using Xdos.Shell.Core;

namespace Xdos.Shell.Apps;

public sealed class MenuEntry
{
    public string Text;
    public string Icon;
    public Action Click;
    public bool Danger;
    public bool Separator;

    public MenuEntry() { }
    public MenuEntry(string text, string icon, Action click, bool danger = false) { Text = text; Icon = icon; Click = click; Danger = danger; }
    public static MenuEntry Sep() => new MenuEntry { Separator = true };
}

/// <summary>What an app may ask of the desktop. Implemented by the desktop window.</summary>
public interface IDesktop : IShellHost
{
    void OpenApp(string appId, string arg);
    void Confirm(string title, string message, string okText, bool danger, Action onOk);
    void Prompt(string title, string initial, string okText, Action<string> onOk);
    void ShowMenu(MouseEventArgs at, List<MenuEntry> items);
}

public abstract class AppBase
{
    public IDesktop Desktop { get; internal set; }
    public int Pid { get; internal set; }
    public string Title { get; private set; } = "";
    public event Action TitleChanged;

    protected void SetTitle(string title) { Title = title; TitleChanged?.Invoke(); }

    /// <summary>Build the window content. <paramref name="arg"/> is an optional path or hint.</summary>
    public abstract FrameworkElement Build(string arg);

    public virtual void Focused() { }
    public virtual void Closed() { }

    /// <summary>Call proceed() to let the window close; an app with unsaved work may ask first.</summary>
    public virtual void ConfirmClose(Action proceed) { proceed(); }
}

public sealed class AppDef
{
    public string Id;
    public string Name;
    public string Icon;
    public double W;
    public double H;
    public bool Single;
    public Func<AppBase> Create;
}

public static class AppRegistry
{
    public static readonly List<AppDef> All = new List<AppDef>
    {
        new AppDef { Id = "files",    Name = "Files",    Icon = "folder",   W = 820, H = 520, Create = () => new FilesApp() },
        new AppDef { Id = "console",  Name = "Console",  Icon = "terminal", W = 720, H = 460, Create = () => new TerminalApp() },
        new AppDef { Id = "editor",   Name = "Editor",   Icon = "editor",   W = 720, H = 500, Create = () => new EditorApp() },
        new AppDef { Id = "monitor",  Name = "Monitor",  Icon = "monitor",  W = 760, H = 540, Single = true, Create = () => new SystemMonitorApp() },
        new AppDef { Id = "settings", Name = "Settings", Icon = "settings", W = 640, H = 560, Single = true, Create = () => new PrefsApp() },
    };

    public static AppDef Get(string id) => All.FirstOrDefault(a => a.Id == id);
}
