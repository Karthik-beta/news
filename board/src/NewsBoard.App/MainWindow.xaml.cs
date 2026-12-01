using System.Diagnostics;
using System.Globalization;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Animation;
using NewsBoard.Core.Shell;
using NewsBoard.Platform;
using NewsBoard.Desktop.Views;
using Windows.System;

namespace NewsBoard.Desktop;

/// <summary>The shell: title bar, navigation pane, state banner and the sheet every screen sits on.</summary>
public sealed partial class MainWindow : Window
{
    private Screen? _current;

    /// <summary>Builds the window around <paramref name="shell"/>.</summary>
    public MainWindow(ShellViewModel shell, StartOptions options)
    {
        Shell = shell;
        InitializeComponent();

        // The saved theme applies from the first frame; the Settings page changes it afterwards.
        if (AppPackage.IsPackaged)
        {
            Shell.Settings.UseStore(new AppDataStore());
        }

        Root.RequestedTheme = Shell.Settings.Theme switch
        {
            "light" => ElementTheme.Light,
            "dark" => ElementTheme.Dark,
            _ => ElementTheme.Default,
        };

        ExtendsContentIntoTitleBar = true;
        SetTitleBar(AppTitleBar);
        AppWindow.TitleBar.PreferredHeightOption = TitleBarHeightOption.Tall;
        FixtureWords.Visibility = options.IsFixture ? Visibility.Visible : Visibility.Collapsed;

        foreach (var screen in Screens.All)
        {
            var item = new NavigationViewItem { Content = screen.Title, Tag = screen.Screen };
            (screen.Upkeep ? Nav.FooterMenuItems : Nav.MenuItems).Add(item);
        }

        AddShortcuts();
        ApplyMinimumSize();
        Shell.Desk.Navigate = Go;
        Activated += (_, e) =>
        {
            if (e.WindowActivationState != WindowActivationState.Deactivated)
            {
                Shell.Guard.Disarm();
            }
        };

#if FIXTURE
        var firstRefresh = Shell.RefreshAsync();
#else
        _ = Shell.RefreshAsync();
#endif
        Go(Screen.Desk);

        if (options.SelfTest)
        {
            ReportFirstFrame();
            return;
        }

#if FIXTURE
        if (options.Width > 0 && options.Height > 0)
        {
            AppWindow.Resize(new Windows.Graphics.SizeInt32(options.Width, options.Height));
        }

        if (options.ScreenshotPath is { } screenshot)
        {
            _ = CaptureAsync(firstRefresh, screenshot);
            return;
        }
#endif

        if (AppPackage.IsPackaged)
        {
            WindowPlacement.Restore(AppWindow);
            // Settings' "Forget saved window position" must survive this close: it saves nothing once asked.
            AppWindow.Closing += (_, _) =>
            {
                if (!Shell.Settings.IsWindowPlacementForgotten)
                {
                    WindowPlacement.Save(AppWindow);
                }
            };
        }

        // Status every 15 s until the event subscription replaces polling.
        var poll = DispatcherQueue.CreateTimer();
        poll.Interval = TimeSpan.FromSeconds(15);
        poll.Tick += (_, _) => _ = Shell.RefreshAsync();
        poll.Start();
        Closed += (_, _) =>
        {
            poll.Stop();
            Shell.Dispose();
        };
    }

    /// <summary>The shell's view model, bound by the title bar and the banner.</summary>
    public ShellViewModel Shell { get; }

    /// <summary>Shows <paramref name="screen"/>. Every activation, shortcut and link navigates through here.</summary>
    public void Go(Screen screen)
    {
        if (_current == screen)
        {
            return;
        }

        _current = screen;
        // No page transitions: they cost the 100 ms switch budget (design/board.md W8).
        if (screen == Screen.Desk)
        {
            ContentFrame.Navigate(typeof(DeskPage), Shell.Desk, new SuppressNavigationTransitionInfo());
        }
        else if (screen == Screen.StartRun)
        {
            ContentFrame.Navigate(typeof(StartRunPage), Shell.StartRun, new SuppressNavigationTransitionInfo());
        }
        else if (screen == Screen.Labelling)
        {
            ContentFrame.Navigate(typeof(LabellingPage), Shell.Labelling, new SuppressNavigationTransitionInfo());
        }
        else if (screen == Screen.Runs)
        {
            ContentFrame.Navigate(typeof(RunsPage), Shell, new SuppressNavigationTransitionInfo());
        }
        else if (screen == Screen.Credentials)
        {
            ContentFrame.Navigate(typeof(CredentialsPage), Shell.Credentials, new SuppressNavigationTransitionInfo());
        }
        else if (screen == Screen.Sources)
        {
            ContentFrame.Navigate(typeof(SourcesPage), Shell.Sources, new SuppressNavigationTransitionInfo());
        }
        else if (screen == Screen.Usage)
        {
            ContentFrame.Navigate(typeof(UsagePage), Shell.Usage, new SuppressNavigationTransitionInfo());
        }
        else if (screen == Screen.Settings)
        {
            ContentFrame.Navigate(typeof(SettingsPage), Shell.Settings, new SuppressNavigationTransitionInfo());
        }
        else if (screen == Screen.HomeVersions)
        {
            ContentFrame.Navigate(typeof(HomeVersionsPage), Shell.HomeVersions, new SuppressNavigationTransitionInfo());
        }
        else if (screen == Screen.Docker)
        {
            ContentFrame.Navigate(typeof(DockerPage), Shell.Docker, new SuppressNavigationTransitionInfo());
        }
        else
        {
            ContentFrame.Navigate(typeof(PlaceholderPage), Screens.Of(screen).Title, new SuppressNavigationTransitionInfo());
        }

        Nav.SelectedItem = Nav.MenuItems.Concat(Nav.FooterMenuItems)
            .OfType<NavigationViewItem>()
            .First(i => (Screen)i.Tag == screen);
        Shell.Guard.Disarm();
    }

    private void OnNavSelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (args.SelectedItem is NavigationViewItem { Tag: Screen screen })
        {
            Go(screen);
        }
    }

    // The banner's one button: the state and its reason, as text to paste into a note or an issue.
    private void OnCopyBanner(object sender, RoutedEventArgs e)
    {
        var package = new Windows.ApplicationModel.DataTransfer.DataPackage();
        package.SetText(Shell.BannerTitle + ". " + Shell.BannerMessage);
        Windows.ApplicationModel.DataTransfer.Clipboard.SetContent(package);
    }

    private void OnRootSizeChanged(object sender, SizeChangedEventArgs e)
    {
        var stackBelow = (double)Application.Current.Resources["NewsBoardStackBelow"];
        Nav.PaneDisplayMode = e.NewSize.Width < stackBelow ? NavigationViewPaneDisplayMode.Top : NavigationViewPaneDisplayMode.Left;
    }

    // design/board.md keyboard map: Ctrl+1 to Ctrl+6 for the daily screens, Ctrl+, for Settings, Ctrl+K the palette.
    private void AddShortcuts()
    {
        VirtualKey[] digits = [VirtualKey.Number1, VirtualKey.Number2, VirtualKey.Number3, VirtualKey.Number4, VirtualKey.Number5, VirtualKey.Number6];
        var daily = Screens.All.Where(s => !s.Upkeep).ToList();
        for (var i = 0; i < digits.Length && i < daily.Count; i++)
        {
            var screen = daily[i].Screen;
            Add(digits[i], () => Go(screen));
        }

        Add((VirtualKey)188, () => Go(Screen.Settings)); // VK_OEM_COMMA
        Add(VirtualKey.K, () => Palette.Focus(FocusState.Keyboard));

        void Add(VirtualKey key, Action action)
        {
            var accelerator = new KeyboardAccelerator { Key = key, Modifiers = VirtualKeyModifiers.Control };
            accelerator.Invoked += (_, e) =>
            {
                e.Handled = true;
                action();
            };
            Root.KeyboardAccelerators.Add(accelerator);
        }
    }

    // design/board.md W9: the smallest window is 720 x 480 epx (board.window-min-width, -height).
    private void ApplyMinimumSize()
    {
        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            var resources = Application.Current.Resources;
            var scale = Content?.XamlRoot?.RasterizationScale ?? 1;
            presenter.PreferredMinimumWidth = (int)Math.Ceiling((double)resources["NewsBoardWindowMinWidth"] * scale);
            presenter.PreferredMinimumHeight = (int)Math.Ceiling((double)resources["NewsBoardWindowMinHeight"] * scale);
        }
    }

    // --self-test: check the Desk rendered from the built-in data with its inbox rows (under Native AOT, binding the
    // rows is what needs their WinRT vtables), print the time from process start to the first frame, and exit. Opens
    // no pipe (ADR 0019 section 6.5).
    private void ReportFirstFrame()
    {
        const int FramesBeforeCheck = 5;
        var frames = 0;
        double ms = 0;
        EventHandler<object>? onFrame = null;
        onFrame = (_, _) =>
        {
            if (++frames == 1)
            {
                using var process = Process.GetCurrentProcess();
                ms = (DateTime.Now - process.StartTime).TotalMilliseconds;
            }

            if (frames < FramesBeforeCheck)
            {
                return;
            }

            CompositionTarget.Rendering -= onFrame;
            var ok = ContentFrame.Content is DeskPage && Shell.StatusWords == "Service up" && Shell.Desk.Rows.Count > 0;
            Console.Out.WriteLine(string.Create(CultureInfo.InvariantCulture, $"self-test first-frame-ms {ms:F0} desk {(ok ? "ok" : "missing")}"));
            Console.Out.Flush();
            Environment.Exit(ok ? 0 : 2);
        };
        CompositionTarget.Rendering += onFrame;
    }
}
