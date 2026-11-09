using System.Windows.Documents;
using Xdos.Shell.Core;
using Xdos.Shell.Ui;

namespace Xdos.Shell.Apps;

/// <summary>Console window: renders a <see cref="ShellSession"/>.</summary>
public sealed class TerminalApp : AppBase
{
    private ShellSession session;
    private readonly StackPanel output = new StackPanel();
    private ScrollArea scroll;
    private TextBlock prompt;
    private TextBox box;
    private int histIndex;
    private string draft = "";
    private const int MaxLines = 600;

    public override FrameworkElement Build(string arg)
    {
        session = new ShellSession(Sys.Fs, Sys.Kernel, Desktop, arg);
        SetTitle("Console");

        var root = new Grid { Background = Brushes.Transparent };
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

        output.Margin = new Thickness(16, 12, 16, 4);
        scroll = new ScrollArea(output);
        Grid.SetRow(scroll, 0);

        var inputRow = new DockPanel { Margin = new Thickness(16, 0, 16, 12), LastChildFill = true };
        prompt = U.Text("", 13, "Accent", FontWeights.Medium, true);
        prompt.Margin = new Thickness(0, 0, 8, 0);
        prompt.TextTrimming = TextTrimming.None;
        DockPanel.SetDock(prompt, Dock.Left);
        box = new TextBox
        {
            Background = Brushes.Transparent,
            BorderThickness = new Thickness(0),
            FontFamily = Theme.Mono,
            FontSize = 13,
            Padding = new Thickness(0, 3, 0, 3),
            VerticalContentAlignment = VerticalAlignment.Center,
            AcceptsTab = false,
        };
        box.SetResourceReference(TextBox.ForegroundProperty, "Fg");
        box.SetResourceReference(TextBox.CaretBrushProperty, "Accent");
        box.SetResourceReference(TextBox.SelectionBrushProperty, "AccentSel");
        box.PreviewKeyDown += OnKey;
        inputRow.Children.Add(prompt);
        inputRow.Children.Add(box);
        Grid.SetRow(inputRow, 1);

        root.Children.Add(scroll);
        root.Children.Add(inputRow);
        root.MouseLeftButtonUp += (s, e) => box.Focus();

        Add(new OutLine("Xdos console. Type help for commands, Tab completes.", LineKind.Info));
        UpdatePrompt();
        root.Loaded += (s, e) => box.Focus();
        return root;
    }

    public override void Focused() { box?.Focus(); }

    private void UpdatePrompt()
    {
        prompt.Text = session.PromptPath + " $";
        SetTitle("Console - " + session.PromptPath);
    }

    private static string KeyFor(LineKind k)
    {
        switch (k)
        {
            case LineKind.Err: return "Danger";
            case LineKind.Info: return "Fg2";
            case LineKind.Dir: return "Accent";
            case LineKind.Cmd: return "Fg2";
            default: return "Fg";
        }
    }

    private void Add(OutLine line)
    {
        var tb = new TextBlock
        {
            FontFamily = Theme.Mono,
            FontSize = 12.5,
            TextWrapping = TextWrapping.Wrap,
            LineHeight = 19,
            Margin = new Thickness(0, 0, 0, 0),
        };
        foreach (Seg s in line.Segs)
        {
            var run = new Run(s.Text);
            run.SetResourceReference(TextElement.ForegroundProperty, KeyFor(s.Kind));
            tb.Inlines.Add(run);
        }
        if (line.Segs.Count == 0) tb.Inlines.Add(new Run(" "));
        output.Children.Add(tb);
        while (output.Children.Count > MaxLines) output.Children.RemoveAt(0);
    }

    private void Submit()
    {
        string line = box.Text;
        box.Text = "";
        histIndex = session.History.Count + 1;
        draft = "";

        var echo = new OutLine();
        echo.Segs.Add(new Seg(prompt.Text + " ", LineKind.Info));
        echo.Segs.Add(new Seg(line, LineKind.Out));
        Add(echo);

        if (line.Trim().Length > 0)
        {
            Sys.Kernel.Activity(Pid, 4);
            List<OutLine> res = session.Run(line);
            if (session.ClearRequested) output.Children.Clear();
            foreach (OutLine o in res) Add(o);
            histIndex = session.History.Count;
        }
        UpdatePrompt();
        scroll.Viewer.UpdateLayout();
        scroll.ScrollToEnd();
    }

    private void OnKey(object sender, KeyEventArgs e)
    {
        switch (e.Key)
        {
            case Key.Enter:
                Submit(); e.Handled = true; break;
            case Key.Up:
                if (session.History.Count == 0) break;
                if (histIndex >= session.History.Count) draft = box.Text;
                histIndex = Math.Max(0, Math.Min(histIndex, session.History.Count) - 1);
                box.Text = session.History[histIndex];
                box.CaretIndex = box.Text.Length;
                e.Handled = true; break;
            case Key.Down:
                if (histIndex >= session.History.Count) break;
                histIndex++;
                box.Text = histIndex >= session.History.Count ? draft : session.History[histIndex];
                box.CaretIndex = box.Text.Length;
                e.Handled = true; break;
            case Key.Tab:
                {
                    var (line, options) = session.Complete(box.Text);
                    box.Text = line;
                    box.CaretIndex = line.Length;
                    if (options.Count > 1) Add(new OutLine(string.Join("   ", options), LineKind.Info));
                    e.Handled = true;
                    break;
                }
            case Key.L:
                if ((Keyboard.Modifiers & ModifierKeys.Control) != 0) { output.Children.Clear(); e.Handled = true; }
                break;
        }
    }
}
