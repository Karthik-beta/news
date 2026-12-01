using System;
using System.Diagnostics;
using System.IO;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;

namespace BoardSpike;

public sealed partial class MainWindow : Window
{
    public MainWindow()
    {
        InitializeComponent();
        ContentFrame.Navigate(typeof(HomePage));

        // `--measure <file>`: write "<firstFrameMs> <activatedMs> <workingSet> <privateBytes>" and exit (CI only).
        var args = Environment.GetCommandLineArgs();
        var i = Array.IndexOf(args, "--measure");
        if (i < 0 || i + 1 >= args.Length) return;
        var outPath = args[i + 1];
        double activatedMs = -1;
        Activated += (_, _) => { if (activatedMs < 0) activatedMs = SinceStart(); };
        EventHandler<object>? onFrame = null;
        onFrame = (_, _) =>
        {
            CompositionTarget.Rendering -= onFrame;
            var firstFrameMs = SinceStart();
            _ = Task.Run(async () =>
            {
                await Task.Delay(5000); // idle, then sample memory
                var p = Process.GetCurrentProcess();
                File.WriteAllText(outPath, $"{firstFrameMs:F0} {activatedMs:F0} {p.WorkingSet64} {p.PrivateMemorySize64}");
                Environment.Exit(0);
            });
        };
        CompositionTarget.Rendering += onFrame;
    }

    // Process creation time (kernel) to now.
    static double SinceStart() => (DateTime.Now - Process.GetCurrentProcess().StartTime).TotalMilliseconds;
}
