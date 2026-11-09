using Xdos.Shell.Core;
using Xdos.Shell.Ui;

namespace Xdos.Shell.Apps;

/// <summary>File browser over the Xdos RamFS: sidebar, back/forward, create, rename, duplicate, delete.</summary>
public sealed class FilesApp : AppBase
{
    private string path = Vfs.Home;
    private readonly List<string> back = new List<string>();
    private readonly List<string> fwd = new List<string>();
    private string selected;
    private readonly StackPanel rows = new StackPanel();
    private readonly StackPanel places = new StackPanel();
    private readonly Dictionary<string, Border> rowViews = new Dictionary<string, Border>();
    private TextBlock crumb;
    private TextBlock status;
    private GlassButton backBtn, fwdBtn, upBtn;
    private Grid root;
    private Action changed;

    public override FrameworkElement Build(string arg)
    {
        if (!string.IsNullOrEmpty(arg) && Sys.Fs.IsDir(arg)) path = arg;

        root = new Grid { Focusable = true, Background = Brushes.Transparent };
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(44) });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1) });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(28) });

        // toolbar
        var bar = new DockPanel { Margin = new Thickness(10, 0, 10, 0), LastChildFill = true };
        backBtn = new GlassButton(null, "chevronLeft", GlassButton.Kind.Ghost, 15);
        fwdBtn = new GlassButton(null, "chevronRight", GlassButton.Kind.Ghost, 15);
        upBtn = new GlassButton(null, "chevronUp", GlassButton.Kind.Ghost, 15);
        backBtn.Click += GoBack; fwdBtn.Click += GoForward; upBtn.Click += GoUp;
        var newFile = new GlassButton(null, "filePlus", GlassButton.Kind.Ghost, 16) { ToolTip = "New file" };
        var newDir = new GlassButton(null, "folderPlus", GlassButton.Kind.Ghost, 16) { ToolTip = "New folder" };
        newFile.Click += NewFile; newDir.Click += NewFolder;
        foreach (UIElement b in new UIElement[] { backBtn, fwdBtn, upBtn }) { DockPanel.SetDock(b, Dock.Left); ((FrameworkElement)b).Margin = new Thickness(0, 0, 2, 0); bar.Children.Add(b); }
        foreach (UIElement b in new UIElement[] { newDir, newFile }) { DockPanel.SetDock(b, Dock.Right); ((FrameworkElement)b).Margin = new Thickness(2, 0, 0, 0); bar.Children.Add(b); }
        crumb = U.Text("", 12.5, "Fg2", FontWeights.Medium, true);
        crumb.Margin = new Thickness(10, 0, 10, 0);
        bar.Children.Add(crumb);
        Grid.SetRow(bar, 0);

        // body: sidebar + list
        var body = new Grid();
        body.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(160) });
        body.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1) });
        body.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        places.Margin = new Thickness(8, 10, 8, 10);
        var side = new ScrollArea(places);
        Grid.SetColumn(side, 0);
        Border div = U.Divider(true);
        Grid.SetColumn(div, 1);
        var list = new ScrollArea(rows) { Background = Brushes.Transparent };
        rows.Margin = new Thickness(8, 6, 8, 8);
        Grid.SetColumn(list, 2);
        list.MouseRightButtonUp += (s, e) => { if (!e.Handled) { Select(null); ShowMenu(e, null); e.Handled = true; } };
        list.MouseLeftButtonDown += (s, e) => { if (!e.Handled) { Select(null); root.Focus(); } };
        body.Children.Add(side); body.Children.Add(div); body.Children.Add(list);
        Grid.SetRow(body, 2);

        Border d1 = U.Divider();
        Grid.SetRow(d1, 1);

        status = U.Text("", 11.5, "Fg3");
        status.Margin = new Thickness(14, 0, 14, 0);
        Grid.SetRow(status, 3);

        root.Children.Add(bar); root.Children.Add(d1); root.Children.Add(body); root.Children.Add(status);
        root.KeyDown += OnKey;

        changed = OnFsChanged;
        Sys.Fs.Changed += changed;
        Reload();
        return root;
    }

    public override void Closed() { if (changed != null) Sys.Fs.Changed -= changed; }

    /* ---- navigation ------------------------------------------------------ */

    private void Navigate(string p, bool record = true)
    {
        if (!Sys.Fs.IsDir(p)) { Sys.Toast("Not a folder: " + p, true); return; }
        if (record && p != path) { back.Add(path); fwd.Clear(); }
        path = p;
        selected = null;
        Reload();
    }

    private void GoBack() { if (back.Count == 0) return; fwd.Add(path); string p = back[back.Count - 1]; back.RemoveAt(back.Count - 1); Navigate(p, false); }
    private void GoForward() { if (fwd.Count == 0) return; back.Add(path); string p = fwd[fwd.Count - 1]; fwd.RemoveAt(fwd.Count - 1); Navigate(p, false); }
    private void GoUp() { if (path != "/") Navigate(Vfs.Parent(path)); }

    private void OnFsChanged()
    {
        while (path != "/" && !Sys.Fs.IsDir(path)) path = Vfs.Parent(path);
        if (selected != null && !Sys.Fs.Exists(selected)) selected = null;
        Reload();
    }

    /* ---- rendering ------------------------------------------------------- */

    private void Reload()
    {
        crumb.Text = path;
        backBtn.IsEnabled = back.Count > 0;
        fwdBtn.IsEnabled = fwd.Count > 0;
        upBtn.IsEnabled = path != "/";
        SetTitle(path == "/" ? "Files" : Vfs.Base(path) + " - Files");

        // sidebar
        places.Children.Clear();
        places.Children.Add(Place("Home", "home", Vfs.Home));
        places.Children.Add(Place("Root", "drive", "/"));
        List<FsEntry> homeKids = Sys.Fs.IsDir(Vfs.Home) ? Sys.Fs.List(Vfs.Home).Where(e => e.IsDir).ToList() : new List<FsEntry>();
        if (homeKids.Count > 0)
        {
            var head = U.Text("FOLDERS", 10.5, "Fg3", FontWeights.SemiBold);
            head.Margin = new Thickness(10, 14, 0, 4);
            places.Children.Add(head);
            foreach (FsEntry e in homeKids) places.Children.Add(Place(e.Name, "folder", e.Path));
        }

        // list
        rows.Children.Clear();
        rowViews.Clear();
        List<FsEntry> items = Sys.Fs.List(path)
            .OrderByDescending(e => e.IsDir)
            .ThenBy(e => e.Name, StringComparer.OrdinalIgnoreCase).ToList();
        if (items.Count == 0)
        {
            var empty = U.Text("This folder is empty", 12.5, "Fg3");
            empty.HorizontalAlignment = HorizontalAlignment.Center;
            empty.Margin = new Thickness(0, 60, 0, 0);
            rows.Children.Add(empty);
        }
        foreach (FsEntry e in items) { Border row = Row(e); rowViews[e.Path] = row; rows.Children.Add(row); }
        int dirs = items.Count(e => e.IsDir);
        status.Text = items.Count + (items.Count == 1 ? " item" : " items") + (dirs > 0 ? ", " + dirs + (dirs == 1 ? " folder" : " folders") : "");
        Paint();
    }

    private Border Place(string name, string icon, string target)
    {
        bool on = target == path;
        var row = new Border { Height = 30, CornerRadius = new CornerRadius(8), Cursor = Cursors.Hand, Margin = new Thickness(0, 1, 0, 1), Background = Brushes.Transparent };
        if (on) U.Bg(row, "Ctl");
        var h = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(9, 0, 6, 0) };
        FrameworkElement ic = Icons.Make(icon, 15, on ? "Accent" : "Fg2");
        ic.Margin = new Thickness(0, 0, 9, 0);
        h.Children.Add(ic);
        h.Children.Add(U.Text(name, 12.5, on ? "Fg" : "Fg2", on ? FontWeights.Medium : FontWeights.Normal));
        row.Child = h;
        row.MouseEnter += (s, e) => { if (!on) U.Bg(row, "CtlHover"); };
        row.MouseLeave += (s, e) => { if (!on) row.Background = Brushes.Transparent; };
        row.MouseLeftButtonUp += (s, e) => Navigate(target);
        return row;
    }

    private Border Row(FsEntry e)
    {
        var g = new Grid { Margin = new Thickness(10, 0, 10, 0) };
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(30) });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(78) });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(96) });
        FrameworkElement ic = Icons.Make(e.IsDir ? "folder" : "file", 17, e.IsDir ? "Accent" : "Fg2");
        ic.HorizontalAlignment = HorizontalAlignment.Left;
        TextBlock name = U.Text(e.Name, 13, "Fg");
        TextBlock size = U.Text(e.IsDir ? "" : Fmt.Size(e.Size), 11.5, "Fg3");
        size.TextAlignment = TextAlignment.Right; size.HorizontalAlignment = HorizontalAlignment.Right;
        TextBlock mod = U.Text(Fmt.Ago(e.Modified), 11.5, "Fg3");
        mod.TextAlignment = TextAlignment.Right; mod.HorizontalAlignment = HorizontalAlignment.Right;
        Grid.SetColumn(name, 1); Grid.SetColumn(size, 2); Grid.SetColumn(mod, 3);
        g.Children.Add(ic); g.Children.Add(name); g.Children.Add(size); g.Children.Add(mod);

        var row = new Border { Height = 34, CornerRadius = new CornerRadius(9), Child = g, Background = Brushes.Transparent, Tag = e.Path };
        string p = e.Path;
        row.MouseEnter += (s, ev) => { if (selected != p) U.Bg(row, "Ctl"); };
        row.MouseLeave += (s, ev) => { if (selected != p) row.Background = Brushes.Transparent; };
        row.MouseLeftButtonDown += (s, ev) =>
        {
            Select(p);
            root.Focus();
            if (ev.ClickCount == 2) OpenEntry(p);
            ev.Handled = true;
        };
        row.MouseRightButtonUp += (s, ev) => { Select(p); ShowMenu(ev, p); ev.Handled = true; };
        return row;
    }

    private void Select(string p)
    {
        selected = p;
        Paint();
    }

    private void Paint()
    {
        foreach (KeyValuePair<string, Border> kv in rowViews)
        {
            if (kv.Key == selected) kv.Value.SetResourceReference(Border.BackgroundProperty, "AccentSoft");
            else kv.Value.Background = Brushes.Transparent;
        }
    }

    /* ---- actions --------------------------------------------------------- */

    private void OpenEntry(string p)
    {
        if (Sys.Fs.IsDir(p)) Navigate(p); else Desktop.OpenEditor(p);
    }

    private void ShowMenu(MouseEventArgs e, string target)
    {
        var items = new List<MenuEntry>();
        if (target != null)
        {
            bool dir = Sys.Fs.IsDir(target);
            items.Add(new MenuEntry(dir ? "Open" : "Open in Editor", dir ? "folder" : "editor", () => OpenEntry(target)));
            items.Add(new MenuEntry("Rename", "pencil", () => RenameSel(target)));
            items.Add(new MenuEntry("Duplicate", "file", () => Duplicate(target)));
            items.Add(MenuEntry.Sep());
            items.Add(new MenuEntry("Delete", "trash", () => Delete(target), true));
            items.Add(MenuEntry.Sep());
        }
        items.Add(new MenuEntry("New file", "filePlus", NewFile));
        items.Add(new MenuEntry("New folder", "folderPlus", NewFolder));
        Desktop.ShowMenu(e, items);
    }

    private static bool Guard(Action a)
    {
        try { a(); return true; }
        catch (FsException ex) { Sys.Toast(ex.Message, true); return false; }
    }

    private static bool ValidName(string n)
    {
        if (string.IsNullOrWhiteSpace(n) || n.Contains("/") || n == "." || n == "..") { Sys.Toast("Invalid name", true); return false; }
        return true;
    }

    private void NewFile()
    {
        Desktop.Prompt("New file", Sys.Fs.UniqueName(path, "untitled.txt"), "Create", n =>
        {
            n = n.Trim();
            if (!ValidName(n)) return;
            string target = Vfs.Join(path, n);
            if (Guard(() => Sys.Fs.Write(target, ""))) { selected = target; Reload(); }
        });
    }

    private void NewFolder()
    {
        Desktop.Prompt("New folder", Sys.Fs.UniqueName(path, "New folder"), "Create", n =>
        {
            n = n.Trim();
            if (!ValidName(n)) return;
            string target = Vfs.Join(path, n);
            if (Guard(() => Sys.Fs.Mkdir(target))) { selected = target; Reload(); }
        });
    }

    private void RenameSel(string p)
    {
        Desktop.Prompt("Rename", Vfs.Base(p), "Rename", n =>
        {
            n = n.Trim();
            if (!ValidName(n)) return;
            string dest = Vfs.Join(Vfs.Parent(p), n);
            if (dest == p) return;
            if (Guard(() => Sys.Fs.Rename(p, dest))) { selected = dest; Reload(); }
        });
    }

    private void Duplicate(string p)
    {
        string dest = Vfs.Join(Vfs.Parent(p), Sys.Fs.UniqueName(Vfs.Parent(p), Vfs.Base(p)));
        if (Guard(() => Sys.Fs.Copy(p, dest, true))) { selected = dest; Reload(); }
    }

    private void Delete(string p)
    {
        bool dir = Sys.Fs.IsDir(p);
        Desktop.Confirm("Delete " + Vfs.Base(p) + "?", dir ? "The folder and everything in it will be removed." : "This file will be removed.", "Delete", true, () =>
        {
            Guard(() => Sys.Fs.Remove(p, true));
        });
    }

    private void OnKey(object sender, KeyEventArgs e)
    {
        Key k = e.Key == Key.System ? e.SystemKey : e.Key;
        if (Keyboard.Modifiers == ModifierKeys.Alt && k == Key.Left) { GoBack(); e.Handled = true; }
        else if (Keyboard.Modifiers == ModifierKeys.Alt && k == Key.Right) { GoForward(); e.Handled = true; }
        else if (Keyboard.Modifiers == ModifierKeys.Alt && k == Key.Up) { GoUp(); e.Handled = true; }
        else if (k == Key.Back) { GoUp(); e.Handled = true; }
        else if (k == Key.Enter && selected != null) { OpenEntry(selected); e.Handled = true; }
        else if (k == Key.F2 && selected != null) { RenameSel(selected); e.Handled = true; }
        else if (k == Key.Delete && selected != null) { Delete(selected); e.Handled = true; }
        else if (k == Key.Down || k == Key.Up)
        {
            List<string> order = rows.Children.OfType<Border>().Where(b => b.Tag is string).Select(b => (string)b.Tag).ToList();
            if (order.Count == 0) return;
            int i = selected == null ? -1 : order.IndexOf(selected);
            i = k == Key.Down ? Math.Min(order.Count - 1, i + 1) : Math.Max(0, i - 1);
            Select(order[i]);
            e.Handled = true;
        }
    }
}
