using Xdos.Shell.Core;
using Xdos.Shell.Ui;

namespace Xdos.Shell.Apps;

/// <summary>Plain-text editor on the RamFS. Ctrl+S saves; closing with unsaved changes asks first.</summary>
public sealed class EditorApp : AppBase
{
    private string path;
    private bool dirty;
    private bool loading;
    private TextBox box;
    private TextBlock pathText, pos, count;
    private GlassButton wrapBtn;
    private bool wrap = true;

    public override FrameworkElement Build(string arg)
    {
        var root = new Grid { Background = Brushes.Transparent };
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(44) });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1) });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(28) });

        var bar = new DockPanel { Margin = new Thickness(10, 0, 10, 0), LastChildFill = true };
        var save = new GlassButton("Save", "save", GlassButton.Kind.Primary, 14);
        var saveAs = new GlassButton(null, "upload", GlassButton.Kind.Ghost, 15) { ToolTip = "Save as" };
        wrapBtn = new GlassButton(null, "motion", GlassButton.Kind.Ghost, 15) { ToolTip = "Toggle word wrap" };
        save.Click += () => Save();
        saveAs.Click += SaveAs;
        wrapBtn.Click += () => { wrap = !wrap; box.TextWrapping = wrap ? TextWrapping.Wrap : TextWrapping.NoWrap; box.HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden; };
        DockPanel.SetDock(save, Dock.Right); DockPanel.SetDock(saveAs, Dock.Right); DockPanel.SetDock(wrapBtn, Dock.Right);
        save.Margin = new Thickness(6, 0, 0, 0);
        bar.Children.Add(save); bar.Children.Add(saveAs); bar.Children.Add(wrapBtn);
        pathText = U.Text("", 12.5, "Fg2", FontWeights.Medium, true);
        pathText.Margin = new Thickness(6, 0, 10, 0);
        bar.Children.Add(pathText);
        Grid.SetRow(bar, 0);

        Border d = U.Divider();
        Grid.SetRow(d, 1);

        box = new TextBox
        {
            AcceptsReturn = true,
            AcceptsTab = true,
            TextWrapping = TextWrapping.Wrap,
            FontFamily = Theme.Mono,
            FontSize = 13,
            Background = Brushes.Transparent,
            BorderThickness = new Thickness(0),
            Padding = new Thickness(18, 14, 18, 14),
            VerticalScrollBarVisibility = ScrollBarVisibility.Hidden,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden,
            SpellCheck = { IsEnabled = false },
        };
        box.SetResourceReference(TextBox.ForegroundProperty, "Fg");
        box.SetResourceReference(TextBox.CaretBrushProperty, "Accent");
        box.SetResourceReference(TextBox.SelectionBrushProperty, "AccentSel");
        Grid.SetRow(box, 2);

        var status = new DockPanel { Margin = new Thickness(16, 0, 16, 0) };
        pos = U.Text("Ln 1, Col 1", 11.5, "Fg3");
        count = U.Text("0 chars", 11.5, "Fg3");
        DockPanel.SetDock(count, Dock.Right);
        status.Children.Add(count); status.Children.Add(pos);
        Grid.SetRow(status, 3);

        root.Children.Add(bar); root.Children.Add(d); root.Children.Add(box); root.Children.Add(status);

        box.TextChanged += (s, e) =>
        {
            if (!loading && !dirty) { dirty = true; RefreshTitle(); }
            count.Text = box.Text.Length + (box.Text.Length == 1 ? " char" : " chars");
        };
        box.SelectionChanged += (s, e) => UpdatePos();
        box.PreviewKeyDown += (s, e) =>
        {
            if (e.Key == Key.S && (Keyboard.Modifiers & ModifierKeys.Control) != 0) { Save(); e.Handled = true; }
        };

        OpenFile(arg);
        root.Loaded += (s, e) => box.Focus();
        return root;
    }

    public override void Focused() { box?.Focus(); }

    private void OpenFile(string arg)
    {
        path = null;
        string text = "";
        if (!string.IsNullOrEmpty(arg))
        {
            if (Sys.Fs.Exists(arg) && !Sys.Fs.IsDir(arg))
            {
                try { text = Sys.Fs.Read(arg); path = arg; }
                catch (FsException ex) { Sys.Toast(ex.Message, true); }
            }
            else if (!Sys.Fs.Exists(arg)) path = arg;   // new file at this location, created on first save
        }
        loading = true;
        box.Text = text;
        loading = false;
        dirty = false;
        count.Text = text.Length + (text.Length == 1 ? " char" : " chars");
        RefreshTitle();
        UpdatePos();
    }

    private void RefreshTitle()
    {
        string name = path == null ? "Untitled" : Vfs.Base(path);
        SetTitle(name + (dirty ? " *" : "") + " - Editor");
        pathText.Text = path ?? "not saved yet";
    }

    private void UpdatePos()
    {
        int idx = box.CaretIndex;
        int line = box.GetLineIndexFromCharacterIndex(idx);
        int col = idx - (line >= 0 ? box.GetCharacterIndexFromLineIndex(line) : 0);
        pos.Text = "Ln " + (Math.Max(0, line) + 1) + ", Col " + (col + 1);
    }

    private bool Save()
    {
        if (path == null) { SaveAs(); return false; }
        try
        {
            Sys.Fs.Write(path, box.Text);
            dirty = false;
            RefreshTitle();
            Sys.Toast("Saved " + Vfs.Base(path));
            return true;
        }
        catch (FsException ex) { Sys.Toast(ex.Message, true); return false; }
    }

    private void SaveAs()
    {
        string initial = path ?? Vfs.Join(Vfs.Home, "untitled.txt");
        Desktop.Prompt("Save as", initial, "Save", p =>
        {
            string full = Vfs.Normalize(p.Trim());
            if (full == "/" || Sys.Fs.IsDir(full)) { Sys.Toast("Choose a file path", true); return; }
            path = full;
            Save();
        });
    }

    public override void ConfirmClose(Action proceed)
    {
        if (!dirty) { proceed(); return; }
        Desktop.Confirm("Discard changes?", (path == null ? "Untitled" : Vfs.Base(path)) + " has unsaved changes.", "Discard", true, proceed);
    }
}
