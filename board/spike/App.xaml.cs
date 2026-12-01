using System;
using System.IO;
using Microsoft.UI.Xaml;

namespace BoardSpike;

public partial class App : Application
{
    // CI reads this when a variant (Native AOT) dies with a stowed exception.
    static readonly string CrashLog = Path.Combine(Path.GetTempPath(), "boardspike-crash.txt");

    public App()
    {
        UnhandledException += (_, e) => File.AppendAllText(CrashLog, $"XAML: {e.Message}\n{e.Exception}\n");
        AppDomain.CurrentDomain.UnhandledException += (_, e) => File.AppendAllText(CrashLog, $"AppDomain: {e.ExceptionObject}\n");
        InitializeComponent();
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args) => new MainWindow().Activate();
}
