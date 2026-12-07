using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.Windows.AppLifecycle;
using NewsBoard.Core;
using NewsBoard.Core.Hotline;
using NewsBoard.Core.Shell;
using NewsBoard.Core.Updates;
using NewsBoard.Platform;
using Windows.ApplicationModel.Activation;

namespace NewsBoard.Desktop;

/// <summary>The composition root: builds the Hotline, the shell view model and the window. No DI container.</summary>
public partial class App : Application
{
    private readonly StartOptions _options;
    private MainWindow? _window;

    /// <summary>Starts Board with the parsed command line.</summary>
    public App(StartOptions options)
    {
        _options = options;
        UnhandledException += (_, e) =>
        {
            e.Handled = true;
            if (_window?.CatchSelfTestFailure(e.Exception) != true)
            {
                Fail(e.Exception);
            }
        };
        // Fixture only (the screenshot harness): the theme is fixed before any window exists.
        if (options.Theme is { } theme)
        {
            RequestedTheme = theme == "dark" ? ApplicationTheme.Dark : ApplicationTheme.Light;
        }

        InitializeComponent();
    }

    /// <inheritdoc/>
    protected override void OnLaunched(Microsoft.UI.Xaml.LaunchActivatedEventArgs args)
    {
#pragma warning disable CA1031 // Any start-up failure must be reported, whatever its type.
#pragma warning disable CA2000 // The Hotline client and the shell live as long as the process.
        try
        {
#if FIXTURE
            Func<CancellationToken, Task<Stream>> connect = _options.IsFixture
                ? ct => HotlinePipe.ConnectUncheckedAsync(_options.PipeName, ct)
                : ct => HotlinePipe.ConnectAsync(_options.PipeName, ct);
#else
            Func<CancellationToken, Task<Stream>> connect = ct => HotlinePipe.ConnectAsync(_options.PipeName, ct);
#endif
            IHotline hotline = _options.SelfTest ? new BuiltInFixture() : new HotlineClient(connect);
            // The self-test and the fake Bureau never reach GitHub: canned channel files, every action refused.
            IUpdateHost updates = _options.SelfTest || _options.IsFixture ? new CannedUpdateHost(_options.Updates ?? "current") : new WindowsUpdateHost();
            _window = new MainWindow(new ShellViewModel(hotline, TimeProvider.System, updates, new EdgePreviewShooter()), _options);
            _window.Activate();
            if (!_options.Automated && !_options.IsFixture && AppPackage.IsPackaged)
            {
                _ = StartAtSignIn.AskOnceAsync();
            }

            if (!_options.Automated)
            {
                var current = AppInstance.GetCurrent();
                Open(current.GetActivatedEventArgs());
                current.Activated += (_, redirected) => _window.DispatcherQueue.TryEnqueue(() =>
                {
                    _window.Activate();
                    Open(redirected);
                });
            }
        }
        catch (Exception e)
        {
            Fail(e);
        }
#pragma warning restore CA2000
#pragma warning restore CA1031
    }

    /// <summary>Navigates to a <c>newsboard://</c> link if the activation carries one that passes the grammar.</summary>
    private void Open(AppActivationArguments activation)
    {
        if (activation.Kind == ExtendedActivationKind.Protocol
            && activation.Data is IProtocolActivatedEventArgs protocol
            && DeepLink.TryParse(protocol.Uri?.AbsoluteUri, out var link))
        {
            _window?.Go(link.Screen);
        }
    }

    private void Fail(Exception exception)
    {
        var report = CrashLog.Write(exception);
        if (_options.SelfTest)
        {
            Console.Error.WriteLine("Self-test failed: " + Redact.Text(exception.Message) + " Crash report: " + report);
            Environment.Exit(1);
        }

        var text = new TextBlock
        {
            Text = "News Board could not start.\n\n" + Redact.Text(exception.Message) + "\n\nCrash report: " + report,
            TextWrapping = TextWrapping.Wrap,
            IsTextSelectionEnabled = true,
            Margin = new Thickness(24),
        };
        var error = new Window { Title = "News Board: something went wrong", Content = new ScrollViewer { Content = text } };
        error.Activate();
    }
}
