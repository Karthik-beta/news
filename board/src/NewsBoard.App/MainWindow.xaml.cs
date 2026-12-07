using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Animation;
using Microsoft.UI.Xaml.Shapes;
using NewsBoard.Core.Shell;
using NewsBoard.Platform;
using NewsBoard.Desktop.Views;
using Windows.System;
using Windows.UI;
using Windows.UI.ViewManagement;
using WinRT;

namespace NewsBoard.Desktop;

/// <summary>The shell: title bar, navigation pane, state banner and the sheet every screen sits on.</summary>
public sealed partial class MainWindow : Window
{
    // Every screen's navigation item, wherever the pane mode has put it.
    private readonly Dictionary<Screen, NavigationViewItem> _items = [];

    // Top mode's "More": the upkeep group, so the daily screens stay in view and, while an upkeep screen is open, the
    // current-screen indicator sits on "More" (design/board.md V4). It opens a menu; it is never a screen. It stays
    // selectable, so the indicator can sit on it (a parent that cannot be selected makes WinUI put the old item back).
    private readonly NavigationViewItem _more = new() { Content = "More" };

    // True while code moves the selection, so OnNavSelectionChanged neither navigates nor re-enters Go.
    private bool _settingSelection;

    // Below 960 epx (Top navigation), where the title bar's words shorten (FitTitleWords).
    private bool _narrow;

    private Screen? _current;

    // Kept for its ColorValuesChanged event (Windows' theme or contrast changed), which stops with the object.
    private readonly UISettings _windowsColours = new();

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
        PaintCaptionButtons();
        // After the theme's resources have reached the swatches, so the buttons take the new theme's colours.
        Root.ActualThemeChanged += (_, _) => DispatcherQueue.TryEnqueue(PaintCaptionButtons);
        _windowsColours.ColorValuesChanged += (_, _) => DispatcherQueue.TryEnqueue(PaintCaptionButtons);
        FixtureWords.Visibility = options.IsFixture ? Visibility.Visible : Visibility.Collapsed;

        foreach (var screen in Screens.All)
        {
            var item = new NavigationViewItem { Content = screen.Title, Tag = screen.Screen };
            _items[screen.Screen] = item;
            (screen.Upkeep ? Nav.FooterMenuItems : Nav.MenuItems).Add(item);
        }

        AddShortcuts();
        ApplyMinimumSize();
        Shell.PropertyChanged += (_, e) =>
        {
            if (e.PropertyName == nameof(ShellViewModel.IsBannerOpen))
            {
                FitTitleWords();
            }
        };
        Shell.Desk.Navigate = Go;
        Activated += (_, e) =>
        {
            if (e.WindowActivationState != WindowActivationState.Deactivated)
            {
                Shell.Guard.Disarm();
            }
        };

        var firstRefresh = Shell.RefreshAsync();
        var updatesChecked = CheckForUpdatesAsync(firstRefresh);
        Go(Screen.Desk);

        if (options.SelfTest)
        {
            _ = SelfTestAsync(firstRefresh);
            return;
        }

#if FIXTURE
        if (options.Width > 0 && options.Height > 0)
        {
            AppWindow.Resize(new Windows.Graphics.SizeInt32(options.Width, options.Height));
        }

        if (options.ScreenshotPath is { } screenshot)
        {
            _ = CaptureAsync(Task.WhenAll(firstRefresh, updatesChecked), screenshot, options);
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
            Shell.Desk.StopPreview();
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
            // Choosing the open upkeep screen from "More" again: keep the indicator on "More".
            Select(NavItem(screen));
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
            ContentFrame.Navigate(typeof(SettingsPage), Shell, new SuppressNavigationTransitionInfo());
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

        Select(NavItem(screen));
        Shell.Guard.Disarm();
    }

    // Once at start, quietly, after the first status read: Settings, Updates and the Desk's line say what is newer.
    private async Task CheckForUpdatesAsync(Task firstRefresh)
    {
        await firstRefresh;
        await Shell.Updates.CheckAsync();
    }

    private void OnNavSelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (_settingSelection)
        {
            return;
        }

        if (args.SelectedItem is NavigationViewItem { Tag: Screen screen })
        {
            Go(screen);
        }
        else if (_current is { } current)
        {
            // "More" itself was chosen (it opens its menu): the indicator stays on the screen that is open.
            Select(NavItem(current));
        }
    }

    private void Select(NavigationViewItem item)
    {
        _settingSelection = true;
        try
        {
            Nav.SelectedItem = item;
        }
        finally
        {
            _settingSelection = false;
        }
    }

    // The banner's one button: the state and its reason, as text to paste into a note or an issue.
    private void OnCopyBanner(object sender, RoutedEventArgs e)
    {
        var package = new Windows.ApplicationModel.DataTransfer.DataPackage();
        package.SetText(Shell.BannerTitle + ". " + Shell.BannerMessage);
        Windows.ApplicationModel.DataTransfer.Clipboard.SetContent(package);
    }

    // design/board.md: the palette field fills the title bar's content cell (the space between wordmark and status),
    // less 16 epx, up to board.palette-max-width. Fluent's TitleBar would size it to its placeholder instead, and once it
    // judges the content too wide it left-aligns it for good; an explicit width below the cell's avoids both.
    private void FitPalette(object sender, RoutedEventArgs e)
    {
        Palette.Loaded -= FitPalette;
        if (VisualTreeHelper.GetParent(VisualTreeHelper.GetParent(Palette)) is FrameworkElement cell)
        {
            cell.SizeChanged += (_, args) => Fit(args.NewSize.Width);
            Fit(cell.ActualWidth);
        }

        void Fit(double cellWidth) => Palette.Width = Math.Clamp(cellWidth - 16, 0, Palette.MaxWidth);
    }

    // design/board.md D9: below 960 epx the title bar's words shorten so the palette field keeps a usable width. The
    // Fixture notice drops "not the Bureau", and while the banner (directly below) says the state in full, the status
    // words step aside.
    private void FitTitleWords()
    {
        var quiet = _narrow && Shell.IsBannerOpen;
        StatusText.Visibility = quiet ? Visibility.Collapsed : Visibility.Visible;
        FixtureWords.Text = !_narrow ? "Fixture data, not the Bureau:" : quiet ? "Fixture data" : "Fixture data:";
    }

    private void OnRootSizeChanged(object sender, SizeChangedEventArgs e)
    {
        var top = e.NewSize.Width < (double)Application.Current.Resources["NewsBoardStackBelow"];
        var mode = top ? NavigationViewPaneDisplayMode.Top : NavigationViewPaneDisplayMode.Left;

        _narrow = top;
        FitTitleWords();
        Palette.PlaceholderText = top ? "Search" : "Search runs, pages and commands"; // the long one clips below 960

        if (Nav.PaneDisplayMode == mode)
        {
            return;
        }

        // Left: the upkeep group at the pane's foot. Top: under "More", after the daily screens, so Top's own overflow
        // never hides a daily screen. The selection is put back once the items have moved.
        _settingSelection = true;
        try
        {
            Nav.PaneDisplayMode = mode;
            Nav.FooterMenuItems.Clear();
            _more.MenuItems.Clear();
            Nav.MenuItems.Remove(_more);
            foreach (var screen in Screens.All.Where(s => s.Upkeep))
            {
                (top ? _more.MenuItems : Nav.FooterMenuItems).Add(_items[screen.Screen]);
            }

            if (top)
            {
                Nav.MenuItems.Add(_more);
            }
        }
        finally
        {
            _settingSelection = false;
        }

        if (_current is { } current)
        {
            Select(NavItem(current));
        }
    }

    // The item that shows the current-screen indicator: in Top mode an upkeep screen's is "More" (WinUI does not mark a
    // collapsed parent in Top mode).
    private NavigationViewItem NavItem(Screen screen) =>
        Nav.PaneDisplayMode == NavigationViewPaneDisplayMode.Top && Screens.Of(screen).Upkeep ? _more : _items[screen];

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

    // design/board.md, title bar: Windows' caption buttons in Board's theme. With content in the title bar Windows draws
    // them in its own theme's colours, so a light Board under dark Windows had white glyphs on paper (Karthik, 2 Dec
    // 2026); WinUI's TitleBar control and ExtendsContentIntoTitleBar leave these colours alone. Painted at start, on
    // every theme change of Root (Settings' switch, and Windows' own under Follow Windows) and when Windows' colours or
    // contrast change. In a contrast theme Windows' own colours (null) stand.
    private void PaintCaptionButtons()
    {
        var contrast = new AccessibilitySettings().HighContrast;
        Color? Of(Shape swatch) => contrast ? null : ColourOf(swatch.Fill);

        var bar = AppWindow.TitleBar;
        bar.ButtonBackgroundColor = default(Color); // transparent: the title bar's backdrop shows through
        bar.ButtonInactiveBackgroundColor = default(Color);
        bar.ButtonForegroundColor = Of(CaptionInkSwatch);
        bar.ButtonHoverForegroundColor = Of(CaptionInkSwatch);
        bar.ButtonHoverBackgroundColor = Of(CaptionWashSwatch);
        bar.ButtonPressedForegroundColor = Of(CaptionInkSwatch);
        bar.ButtonPressedBackgroundColor = Of(CaptionRuleSwatch);
        bar.ButtonInactiveForegroundColor = Of(CaptionInk2Swatch);
    }

    // A solid brush's colour, or null. Under Native AOT a brush read from a property comes back as a plain Brush, so
    // `is SolidColorBrush` is false there (the AOT self-test caught it); As<T> asks the object itself, as x:Name does.
    internal static Color? ColourOf(Brush? brush)
    {
        try
        {
            return brush?.As<SolidColorBrush>().Color;
        }
        catch (InvalidCastException)
        {
            return null;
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
}
