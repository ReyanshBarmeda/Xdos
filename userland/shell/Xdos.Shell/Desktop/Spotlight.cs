using Xdos.Shell.Apps;
using Xdos.Shell.Core;
using Xdos.Shell.Ui;

namespace Xdos.Shell.Desktop;

/// <summary>Ctrl+Space launcher: apps and files in one box.</summary>
public static class Spotlight
{
    private sealed class Result { public string Text; public string Sub; public string Icon; public Action Run; }

    public static void Show(Overlays overlays, IDesktop desktop)
    {
        var panel = new Glass.GlassPanel("TintPop", 22)
        {
            Lens = true, Width = 580, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Top,
            Margin = new Thickness(0, 110, 0, 0), ShadowStrength = 1.3,
        };
        var col = new StackPanel { Margin = new Thickness(12) };
        var input = new Input("Search apps and files", false) { Height = 40 };
        input.Box.FontSize = 15;
        var list = new StackPanel { Margin = new Thickness(0, 8, 0, 0) };
        col.Children.Add(input);
        col.Children.Add(list);
        panel.Body.Children.Add(col);

        Overlays.Layer layer = overlays.Show(panel, true);
        var results = new List<Result>();
        int sel = 0;

        void Render()
        {
            list.Children.Clear();
            for (int i = 0; i < results.Count; i++)
            {
                Result r = results[i];
                bool on = i == sel;
                var row = new Border { Height = 38, CornerRadius = new CornerRadius(11), Background = Brushes.Transparent, Cursor = Cursors.Hand };
                if (on) U.Bg(row, "AccentSoft");
                var line = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(11, 0, 11, 0) };
                FrameworkElement ic = Icons.Make(r.Icon, 17, on ? "Fg" : "Fg2");
                ic.Margin = new Thickness(0, 0, 11, 0);
                line.Children.Add(ic);
                line.Children.Add(U.Text(r.Text, 13.5, "Fg"));
                if (!string.IsNullOrEmpty(r.Sub))
                {
                    var sub = U.Text(r.Sub, 12, "Fg3");
                    sub.Margin = new Thickness(10, 0, 0, 0);
                    line.Children.Add(sub);
                }
                row.Child = line;
                int idx = i;
                row.MouseEnter += (s, e) => { if (sel != idx) { sel = idx; Render(); } };
                row.MouseLeftButtonUp += (s, e) => Run(idx);
                list.Children.Add(row);
            }
        }

        void Run(int idx)
        {
            if (idx < 0 || idx >= results.Count) return;
            Action act = results[idx].Run;
            layer.Close();
            act?.Invoke();
        }

        void Query()
        {
            string q = input.Text.Trim();
            results.Clear();
            foreach (AppDef def in AppRegistry.All.Where(a => q.Length == 0 || a.Name.IndexOf(q, StringComparison.OrdinalIgnoreCase) >= 0))
            {
                AppDef d = def;
                results.Add(new Result { Text = d.Name, Sub = "App", Icon = d.Icon, Run = () => desktop.OpenApp(d.Id) });
            }
            if (q.Length > 0)
            {
                foreach (FsEntry en in Sys.Fs.Search(q, 7))
                {
                    FsEntry f = en;
                    results.Add(new Result { Text = f.Name, Sub = Vfs.Parent(f.Path), Icon = f.IsDir ? "folder" : "file", Run = () => desktop.OpenPath(f.Path) });
                }
            }
            if (results.Count > 8) results.RemoveRange(8, results.Count - 8);
            sel = 0;
            Render();
        }

        input.Box.TextChanged += (s, e) => Query();
        input.Box.PreviewKeyDown += (s, e) =>
        {
            if (e.Key == Key.Down) { if (results.Count > 0) { sel = (sel + 1) % results.Count; Render(); } e.Handled = true; }
            else if (e.Key == Key.Up) { if (results.Count > 0) { sel = (sel - 1 + results.Count) % results.Count; Render(); } e.Handled = true; }
            else if (e.Key == Key.Enter) { Run(sel); e.Handled = true; }
        };
        Query();
        overlays.Dispatcher.BeginInvoke(new Action(() => input.Box.Focus()), DispatcherPriority.Input);
    }
}
