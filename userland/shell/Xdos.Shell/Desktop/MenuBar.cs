using Xdos.Shell.Glass;
using Xdos.Shell.Ui;

namespace Xdos.Shell.Desktop;

/// <summary>Two floating pills at the top: the Xdos menu and active app on the left, tools and clock on the right.</summary>
public sealed class MenuBar : Grid
{
    public event Action LogoClicked;
    public event Action SearchClicked;
    public event Action QuickClicked;

    private readonly TextBlock appTitle = U.Text("Desktop", 12.5, "Fg", FontWeights.Medium);
    private readonly TextBlock clock = U.Text("", 12.5, "Fg2", FontWeights.Medium);
    private readonly Grid themeSlot = new Grid { Width = 28, Height = 28 };

    public MenuBar()
    {
        VerticalAlignment = VerticalAlignment.Top;
        Margin = new Thickness(10, 8, 10, 0);
        Height = 36;

        var left = new GlassPanel("TintBar", 15) { Lens = true, HorizontalAlignment = HorizontalAlignment.Left, ShadowStrength = 0.5, SpecAlpha = 0.07 };
        var leftRow = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(4, 3, 14, 3) };
        var logo = new GlassButton(null, "xdos", GlassButton.Kind.Ghost, 17);
        logo.Click += () => LogoClicked?.Invoke();
        appTitle.Margin = new Thickness(6, 0, 0, 0);
        leftRow.Children.Add(logo);
        leftRow.Children.Add(appTitle);
        left.Body.Children.Add(leftRow);

        var right = new GlassPanel("TintBar", 15) { Lens = true, HorizontalAlignment = HorizontalAlignment.Right, ShadowStrength = 0.5, SpecAlpha = 0.07 };
        var rightRow = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(4, 3, 4, 3) };
        var search = new GlassButton(null, "search", GlassButton.Kind.Ghost, 16);
        search.Click += () => SearchClicked?.Invoke();
        var quick = new GlassButton(null, "glass", GlassButton.Kind.Ghost, 16);
        quick.Click += () => QuickClicked?.Invoke();
        clock.Margin = new Thickness(8, 0, 10, 0);
        rightRow.Children.Add(search);
        rightRow.Children.Add(themeSlot);
        rightRow.Children.Add(quick);
        rightRow.Children.Add(clock);
        right.Body.Children.Add(rightRow);

        Children.Add(left);
        Children.Add(right);

        BuildThemeButton();
        Theme.Changed += BuildThemeButton;
        Tick();
    }

    private void BuildThemeButton()
    {
        themeSlot.Children.Clear();
        var b = new GlassButton(null, Theme.Dark ? "sun" : "moon", GlassButton.Kind.Ghost, 16);
        b.Click += () => Sys.Settings.Set("Theme", d => d.Theme = Theme.Dark ? "light" : "dark");
        themeSlot.Children.Add(b);
    }

    public void SetActive(string title) { appTitle.Text = string.IsNullOrEmpty(title) ? "Desktop" : title; }

    public void Tick() { clock.Text = DateTime.Now.ToString("ddd d MMM   HH:mm"); }
}
