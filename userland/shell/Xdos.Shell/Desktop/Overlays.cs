using Xdos.Shell.Apps;
using Xdos.Shell.Glass;
using Xdos.Shell.Ui;

namespace Xdos.Shell.Desktop;

/// <summary>Everything that floats above the windows: menus, dialogs, spotlight, quick panel and toasts.</summary>
public sealed class Overlays : Grid
{
    public sealed class Layer
    {
        internal Grid Root;
        internal Action Closed;
        internal Overlays Owner;
        internal bool Done;
        public void Close() { Owner.Remove(this); }
    }

    private readonly List<Layer> stack = new List<Layer>();
    private readonly StackPanel toasts = new StackPanel { HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 56, 14, 0), IsHitTestVisible = false };

    public Overlays()
    {
        Panel.SetZIndex(toasts, 1000);
        Children.Add(toasts);
    }

    public bool Any => stack.Count > 0;

    public Layer Show(FrameworkElement content, bool dim, Action closed = null)
    {
        var layer = new Layer { Owner = this, Closed = closed, Root = new Grid() };
        var catcher = new Border { Background = Brushes.Transparent };
        if (dim) catcher.SetResourceReference(Border.BackgroundProperty, "Scrim");
        catcher.MouseLeftButtonDown += (s, e) => { layer.Close(); e.Handled = true; };
        layer.Root.Children.Add(catcher);
        layer.Root.Children.Add(content);
        stack.Add(layer);
        Children.Add(layer.Root);
        layer.Root.Opacity = 0;
        U.Fade(layer.Root, 1, 140);
        return layer;
    }

    private void Remove(Layer layer)
    {
        if (layer.Done) return;
        layer.Done = true;
        stack.Remove(layer);
        Children.Remove(layer.Root);
        layer.Closed?.Invoke();
    }

    public void CloseTop() { if (stack.Count > 0) stack[stack.Count - 1].Close(); }
    public void CloseAll() { foreach (Layer l in stack.ToList()) l.Close(); }

    /* ---- toasts ---------------------------------------------------------- */

    public void Toast(string text, bool error)
    {
        var g = new GlassPanel("TintPop", 13) { ShadowStrength = 0.6, MaxWidth = 380, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 0, 0, 8), Lens = true };
        var row = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(13, 9, 16, 9) };
        FrameworkElement icon = Icons.Make(error ? "x" : "check", 14, error ? "Danger" : "Ok");
        icon.Margin = new Thickness(0, 0, 9, 0);
        row.Children.Add(icon);
        row.Children.Add(U.Text(text, 12.5, "Fg"));
        g.Body.Children.Add(row);
        g.Opacity = 0;
        toasts.Children.Add(g);
        U.Fade(g, 1, 160);
        var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(error ? 4200 : 2600) };
        timer.Tick += (s, e) =>
        {
            timer.Stop();
            U.Fade(g, 0, 220);
            var rm = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(260) };
            rm.Tick += (s2, e2) => { rm.Stop(); toasts.Children.Remove(g); };
            rm.Start();
        };
        timer.Start();
    }

    /* ---- context menu ---------------------------------------------------- */

    public void ShowMenu(Point at, List<MenuEntry> entries)
    {
        var menu = new GlassPanel("TintPop", 13) { Lens = true, HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top, ShadowStrength = 0.9 };
        var col = new StackPanel { Margin = new Thickness(5), MinWidth = 184 };
        Layer layer = null;
        foreach (MenuEntry en in entries)
        {
            if (en.Separator)
            {
                Border sep = U.Divider();
                sep.Margin = new Thickness(6, 4, 6, 4);
                col.Children.Add(sep);
                continue;
            }
            MenuEntry entry = en;
            string fg = entry.Danger ? "Danger" : "Fg";
            var item = new Border { Height = 28, CornerRadius = new CornerRadius(8), Background = Brushes.Transparent, Cursor = Cursors.Hand };
            var line = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(9, 0, 14, 0), VerticalAlignment = VerticalAlignment.Center };
            var slot = new Grid { Width = 24 };
            if (entry.Icon != null) slot.Children.Add(Icons.Make(entry.Icon, 15, fg));
            line.Children.Add(slot);
            line.Children.Add(U.Text(entry.Text, 12.5, fg));
            item.Child = line;
            item.MouseEnter += (s, e) => U.Bg(item, "CtlHover");
            item.MouseLeave += (s, e) => item.Background = Brushes.Transparent;
            item.MouseLeftButtonUp += (s, e) => { layer.Close(); entry.Click?.Invoke(); e.Handled = true; };
            col.Children.Add(item);
        }
        menu.Body.Children.Add(col);
        menu.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        Size ds = menu.DesiredSize;
        double w = ActualWidth > 0 ? ActualWidth : 1280, h = ActualHeight > 0 ? ActualHeight : 800;
        double x = Math.Max(8, Math.Min(at.X, w - ds.Width - 8));
        double y = Math.Max(8, Math.Min(at.Y, h - ds.Height - 8));
        menu.Margin = new Thickness(x, y, 0, 0);
        layer = Show(menu, false);
    }

    /* ---- dialogs --------------------------------------------------------- */

    private GlassPanel DialogShell(out StackPanel col)
    {
        var dlg = new GlassPanel("TintPop", 20) { Lens = true, Width = 390, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, ShadowStrength = 1.2 };
        col = new StackPanel { Margin = new Thickness(22, 20, 22, 18) };
        dlg.Body.Children.Add(col);
        return dlg;
    }

    public void Confirm(string title, string message, string okText, bool danger, Action onOk)
    {
        GlassPanel dlg = DialogShell(out StackPanel col);
        col.Children.Add(U.Text(title, 15, "Fg", FontWeights.SemiBold));
        var msg = U.Text(message, 12.5, "Fg2");
        msg.TextWrapping = TextWrapping.Wrap;
        msg.TextTrimming = TextTrimming.None;
        msg.Margin = new Thickness(0, 8, 0, 18);
        col.Children.Add(msg);
        var buttons = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right };
        var cancel = new GlassButton("Cancel");
        var ok = new GlassButton(okText, null, danger ? GlassButton.Kind.Danger : GlassButton.Kind.Primary);
        ok.Margin = new Thickness(8, 0, 0, 0);
        buttons.Children.Add(cancel); buttons.Children.Add(ok);
        col.Children.Add(buttons);
        Layer layer = Show(dlg, true);
        cancel.Click += () => layer.Close();
        ok.Click += () => { layer.Close(); onOk?.Invoke(); };
    }

    public void Prompt(string title, string initial, string okText, Action<string> onOk)
    {
        GlassPanel dlg = DialogShell(out StackPanel col);
        col.Children.Add(U.Text(title, 15, "Fg", FontWeights.SemiBold));
        var input = new Input(null, true) { Height = 32, Margin = new Thickness(0, 14, 0, 18) };
        input.Text = initial ?? "";
        col.Children.Add(input);
        var buttons = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right };
        var cancel = new GlassButton("Cancel");
        var ok = new GlassButton(okText, null, GlassButton.Kind.Primary);
        ok.Margin = new Thickness(8, 0, 0, 0);
        buttons.Children.Add(cancel); buttons.Children.Add(ok);
        col.Children.Add(buttons);
        Layer layer = Show(dlg, true);
        Action submit = () => { string v = input.Text.Trim(); layer.Close(); if (v.Length > 0) onOk?.Invoke(v); };
        cancel.Click += () => layer.Close();
        ok.Click += submit;
        input.Submitted += submit;
        Dispatcher.BeginInvoke(new Action(() => { input.Box.Focus(); input.Box.SelectAll(); }), DispatcherPriority.Input);
    }
}
