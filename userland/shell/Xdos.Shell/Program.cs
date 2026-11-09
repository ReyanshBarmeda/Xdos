using Xdos.Shell.Desktop;

namespace Xdos.Shell;

public static class Program
{
    [STAThread]
    public static void Main()
    {
        var app = new Application { ShutdownMode = ShutdownMode.OnMainWindowClose };
        app.DispatcherUnhandledException += (s, e) =>
        {
            // Never let a UI bug take the whole desktop down silently.
            Sys.Toast("Error: " + e.Exception.Message, true);
            e.Handled = true;
        };
        Sys.Boot();
        app.Run(new DesktopWindow());
    }
}
