using System.Text.Json;

namespace Xdos.Shell.Core;

public sealed class SettingsData
{
    public string Theme { get; set; } = "dark";               // dark | light | auto
    public string Accent { get; set; } = "#5AC8FF";
    public string WallpaperKind { get; set; } = "default";    // default | solid | image
    public string WallpaperColor { get; set; } = "#15171C";
    public string WallpaperImage { get; set; } = "";          // absolute file path
    public string Glass { get; set; } = "high";               // high | balanced | solid
    public int Blur { get; set; } = 18;                       // 0..40 px
    public int DockSize { get; set; } = 52;                   // 40..72
    public int DockMagnify { get; set; } = 70;                // 0..100
    public bool DockAutoHide { get; set; }
    public bool ReduceMotion { get; set; }
}

/// <summary>Persisted settings. Change through <see cref="Set"/> so listeners are told which key moved.</summary>
public sealed class ShellSettings
{
    private readonly string path;
    public SettingsData D { get; private set; } = new SettingsData();

    /// <summary>Raised with the name of the setting that changed ("*" for a full reset).</summary>
    public event Action<string> Changed;

    public ShellSettings(string path)
    {
        this.path = path;
        try
        {
            if (path != null && File.Exists(path))
            {
                var d = JsonSerializer.Deserialize<SettingsData>(File.ReadAllText(path));
                if (d != null) D = d;
            }
        }
        catch (Exception) { D = new SettingsData(); }
    }

    public void Set(string key, Action<SettingsData> mutate)
    {
        mutate(D);
        Save();
        Changed?.Invoke(key);
    }

    public void Reset()
    {
        D = new SettingsData();
        Save();
        Changed?.Invoke("*");
    }

    private void Save()
    {
        if (path == null) return;
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            File.WriteAllText(path, JsonSerializer.Serialize(D, new JsonSerializerOptions { WriteIndented = true }));
        }
        catch (Exception) { /* keep running with in-memory settings */ }
    }
}
