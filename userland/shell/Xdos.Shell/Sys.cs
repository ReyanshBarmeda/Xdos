using Xdos.Shell.Core;
using Xdos.Shell.Ui;

namespace Xdos.Shell;

/// <summary>Process-wide services. One instance each; created in <see cref="Boot"/>.</summary>
public static class Sys
{
    public static Vfs Fs { get; private set; }
    public static KernelBridge Kernel { get; private set; }
    public static ShellSettings Settings { get; private set; }
    public static string DataDir { get; private set; }

    /// <summary>Set by the desktop window: toast presenter.</summary>
    public static Action<string, bool> ToastHandler;

    public static void Boot()
    {
        DataDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "Xdos");
        Fs = new Vfs(Path.Combine(DataDir, "vfs.json"));
        Settings = new ShellSettings(Path.Combine(DataDir, "settings.json"));
        Kernel = new KernelBridge();
        Theme.Apply();
        Settings.Changed += key => { if (key == "*" || key == "Theme" || key == "Accent") Theme.Apply(); };
    }

    public static void Toast(string text, bool error = false) { ToastHandler?.Invoke(text, error); }
}
