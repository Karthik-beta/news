#if FIXTURE
using System.Globalization;
#endif
using NewsBoard.Core.Shell;

namespace NewsBoard.Desktop;

/// <summary>
/// The command line Board reads. Everything else on it is ignored: activations only navigate, and a second launch
/// passes nothing but a checked <c>newsboard://</c> link (ADR 0019 section 4).
/// </summary>
public sealed class StartOptions
{
#if FIXTURE
    private const string FixturePipePrefix = "news-hotline-test-";
#endif

    /// <summary>Render the first screen from built-in data, open no pipe, print the start-up time and exit.</summary>
    public bool SelfTest { get; private init; }

    /// <summary>The pipe to the Bureau. A constant in every configuration but Fixture.</summary>
    public string PipeName { get; private init; } = Platform.HotlinePipe.Name;

    /// <summary>Whether this run talks to a fake Bureau (Fixture configuration only).</summary>
    public bool IsFixture { get; private init; }

    /// <summary>Fixture only: <c>light</c> or <c>dark</c> instead of Windows' theme (the screenshot harness).</summary>
    public string? Theme { get; private init; }

    /// <summary>Fixture only: the window's width, or 0 to leave it to Windows.</summary>
    public int Width { get; private init; }

    /// <summary>Fixture only: the window's height.</summary>
    public int Height { get; private init; }

    /// <summary>Fixture only: write a PNG of the window here once the Desk has loaded, print the screen-switch time, exit.</summary>
    public string? ScreenshotPath { get; private init; }

    /// <summary>Fixture only: the screen to screenshot, named by its link slug (<c>--screen runs</c>); the Desk by default.</summary>
    public ScreenInfo ScreenshotScreen { get; private init; } = Screens.Of(Screen.Desk);

    /// <summary>Fixture only: open the chosen preset's form (Start a run, where narrow windows show the list first).</summary>
    public bool OpenForm { get; private init; }

    /// <summary>Fixture only: <c>light</c> or <c>dark</c>, chosen on the Settings page once it has loaded (the live switch); null for none.</summary>
    public string? SwitchTheme { get; private init; }

    /// <summary>Fixture only: the canned update state Settings, Updates shows (<c>current</c>, <c>available</c> or <c>failed</c>), opening that section; null for none.</summary>
    public string? Updates { get; private init; }

    /// <summary>Fixture only: after the PNG, show the window as the screen draws it (caption buttons and backdrop, which
    /// the PNG cannot hold), print its rectangle and wait for the harness to copy the screen.</summary>
    public bool WindowShot { get; private init; }

    /// <summary>A run driven by a script, not Karthik: no single-instance hand-off and no saved placement.</summary>
    public bool Automated => SelfTest || ScreenshotPath is not null;

    /// <summary>Reads the arguments.</summary>
    public static StartOptions Parse(string[] args)
    {
        var selfTest = args.Contains("--self-test", StringComparer.Ordinal);
#if FIXTURE
        // ADR 0019 section 6.5: only news-hotline-test-* pipes, which only the fake Bureau serves.
        var pipe = Value(args, "--pipe");
        if (pipe is not null && (!pipe.StartsWith(FixturePipePrefix, StringComparison.Ordinal) || pipe.Length == FixturePipePrefix.Length
            || !pipe.All(c => char.IsAsciiLetterOrDigit(c) || c == '-')))
        {
            throw new ArgumentException("--pipe takes a news-hotline-test-* name only.", nameof(args));
        }

        var theme = Value(args, "--theme");
        if (theme is not (null or "light" or "dark"))
        {
            throw new ArgumentException("--theme takes light or dark.", nameof(args));
        }

        int width = 0, height = 0;
        if (Value(args, "--size") is { } size)
        {
            var parts = size.Split('x');
            if (parts.Length != 2
                || !int.TryParse(parts[0], NumberStyles.None, CultureInfo.InvariantCulture, out width)
                || !int.TryParse(parts[1], NumberStyles.None, CultureInfo.InvariantCulture, out height))
            {
                throw new ArgumentException("--size takes <width>x<height>, such as 1280x800.", nameof(args));
            }
        }

        var switchTheme = Value(args, "--switch-theme");
        if (switchTheme is not (null or "light" or "dark"))
        {
            throw new ArgumentException("--switch-theme takes light or dark.", nameof(args));
        }

        var updates = Value(args, "--updates");
        if (updates is not (null or "current" or "available" or "failed"))
        {
            throw new ArgumentException("--updates takes current, available or failed.", nameof(args));
        }

        var screen = Screens.Of(Screen.Desk);
        if (Value(args, "--screen") is { } slug)
        {
            screen = Screens.All.FirstOrDefault(s => s.Slug == slug)
                ?? throw new ArgumentException("--screen takes a screen's slug: " + string.Join(", ", Screens.All.Select(s => s.Slug)) + ".", nameof(args));
        }

        return new StartOptions
        {
            SelfTest = selfTest,
            ScreenshotScreen = screen,
            PipeName = pipe ?? Platform.HotlinePipe.Name,
            IsFixture = pipe is not null,
            Theme = theme,
            Width = width,
            Height = height,
            ScreenshotPath = Value(args, "--screenshot"),
            OpenForm = args.Contains("--open-form", StringComparer.Ordinal),
            SwitchTheme = switchTheme,
            Updates = updates,
            WindowShot = args.Contains("--window-shot", StringComparer.Ordinal),
        };
#else
        return new StartOptions { SelfTest = selfTest };
#endif
    }

#if FIXTURE
    private static string? Value(string[] args, string name)
    {
        var at = Array.IndexOf(args, name);
        return at >= 0 && at + 1 < args.Length ? args[at + 1] : null;
    }
#endif
}
