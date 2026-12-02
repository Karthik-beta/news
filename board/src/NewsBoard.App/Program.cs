using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;
using NewsBoard.Core;

namespace NewsBoard.Desktop;

/// <summary>
/// Start-up. Nothing may fail silently here (the #137 lesson): a failure before the main window exists shows a plain
/// error window and writes a crash report; under <c>--self-test</c> it prints the reason and exits 1.
/// </summary>
public static class Program
{
    /// <summary>The process exit code, set by <c>--self-test</c>.</summary>
    internal static int ExitCode { get; set; }

    [STAThread]
    private static int Main(string[] args)
    {
#pragma warning disable CA1031 // Any start-up failure must be reported, whatever its type.
        try
        {
            var options = StartOptions.Parse(args);
            WinRT.ComWrappersSupport.InitializeComWrappers();
            if (!options.Automated && RedirectedToFirstInstance())
            {
                return 0;
            }

            Application.Start(startup =>
            {
                SynchronizationContext.SetSynchronizationContext(new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread()));
                _ = new App(options);
            });
            return ExitCode;
        }
        catch (Exception e)
        {
            // WinUI itself could not start, so no window can say it.
            Console.Error.WriteLine("News Board could not start: " + Redact.Text(e.Message) + " Crash report: " + CrashLog.Write(e));
            return 1;
        }
#pragma warning restore CA1031
    }

    /// <summary>
    /// Single instance (ADR 0019 section 4). A second launch hands its activation to the first and exits; the first
    /// instance acts only on a <c>newsboard://</c> link that passes the grammar and otherwise just comes forward.
    /// </summary>
    private static bool RedirectedToFirstInstance()
    {
#pragma warning disable CA1031 // Instancing is a convenience; Board must open even when it fails.
        try
        {
            return Redirect();
        }
        catch (Exception e)
        {
            // Seen right after an update while an older Board was still running: AppInstance throws access denied.
            // Opening a second window beats not opening at all; the crash report keeps the reason.
            _ = CrashLog.Write(e);
            return false;
        }
#pragma warning restore CA1031
    }

    private static bool Redirect()
    {
        var first = AppInstance.FindOrRegisterForKey("board");
        if (first.IsCurrent)
        {
            return false;
        }

        var activation = AppInstance.GetCurrent().GetActivatedEventArgs();
        // Redirect off the STA thread, as the Windows App SDK instancing sample does; give up after 5 s.
        Task.Run(() => first.RedirectActivationToAsync(activation).AsTask()).Wait(TimeSpan.FromSeconds(5));
        return true;
    }
}
