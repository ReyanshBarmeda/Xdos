namespace Xdos.Shell.Apps;

/// <summary>Number and time formatting shared by the apps.</summary>
public static class Fmt
{
    public static string Size(long bytes)
    {
        if (bytes < 1024) return bytes + " B";
        if (bytes < 1024 * 1024) return (bytes / 1024.0).ToString("0.#") + " KB";
        return (bytes / 1048576.0).ToString("0.#") + " MB";
    }

    public static string Ago(DateTime t)
    {
        TimeSpan d = DateTime.Now - t;
        if (d.TotalSeconds < 45) return "just now";
        if (d.TotalMinutes < 60) return (int)Math.Max(1, d.TotalMinutes) + " min ago";
        if (d.TotalHours < 24) return (int)d.TotalHours + " h ago";
        if (d.TotalDays < 7) return (int)d.TotalDays + " d ago";
        return t.ToString("d MMM yyyy");
    }

    public static string Uptime(TimeSpan t)
    {
        if (t.TotalHours >= 1) return (int)t.TotalHours + "h " + t.Minutes + "m";
        if (t.TotalMinutes >= 1) return t.Minutes + "m " + t.Seconds + "s";
        return t.Seconds + "s";
    }
}
