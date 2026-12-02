using System.Diagnostics;
using System.Globalization;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using NewsBoard.Core;
using NewsBoard.Core.Hotline;
using NewsBoard.Core.Shell;
using NewsBoard.Desktop.Views;

namespace NewsBoard.Desktop;

/// <summary>
/// <c>--self-test</c> (ADR 0019 section 11.2): every screen rendered from <see cref="BuiltInFixture"/>, which under
/// Native AOT is where a missing vtable or a bad cast shows, then a timed warm switch to each. Opens no pipe (section
/// 6.5). The screenshot harness shares the switch timer and the empty-screen check.
/// </summary>
public sealed partial class MainWindow
{
    // design/board.md W8: a warm screen switch takes under 100 ms; the self-test fails at twice that.
    private const double SwitchBudgetMs = 100;

    // Long enough for a screen's built-in reads to land and its lists to draw.
    private const int SettleFrames = 20;

    // Screens whose data fills a list: each must draw at least one row.
    private static readonly Screen[] ListScreens =
        [Screen.Desk, Screen.Runs, Screen.StartRun, Screen.Sources, Screen.Usage, Screen.HomeVersions, Screen.Credentials, Screen.Docker];

    private List<string>? _selfTestFailures;
    private string _selfTestAt = "start-up";

    /// <summary>During <c>--self-test</c>, records an exception against the screen being shown and returns true, so the test goes on to the next screen.</summary>
    internal bool CatchSelfTestFailure(Exception exception)
    {
        if (_selfTestFailures is null)
        {
            return false;
        }

        _selfTestFailures.Add(_selfTestAt + " threw " + Redact.Text(exception.ToString()) + " Crash report: " + CrashLog.Write(exception));
        return true;
    }

    // What would make a screen look broken: no page, no size, almost no words, a list with items that drew none, no
    // list rows on a screen whose data has some, or Desk strip labels that overlap or are cut. Null when it looks whole.
    private string? EmptyReason(Screen screen)
    {
        if (ContentFrame.Content is not Page page || page is PlaceholderPage)
        {
            return "shows no page";
        }

        if (page.ActualWidth < 1 || page.ActualHeight < 1)
        {
            return "has no size";
        }

        // Karthik, 2 Dec 2026: a page's own accelerators popped "Esc" as a tooltip wherever the pointer rested.
        if (page.KeyboardAccelerators.Count > 0 && page.KeyboardAcceleratorPlacementMode != KeyboardAcceleratorPlacementMode.Hidden)
        {
            return "would show its shortcuts as a tooltip on hover (set KeyboardAcceleratorPlacementMode=\"Hidden\")";
        }

        var words = 0;
        var rows = 0;
        string? undrawn = null;
        Walk(page);
        if (undrawn is not null)
        {
            return undrawn;
        }

        if (words < 2)
        {
            return string.Create(CultureInfo.InvariantCulture, $"shows {words} lines of text");
        }

        if (page is DeskPage desk && desk.StripProblem() is { } strip)
        {
            return strip;
        }

        return ListScreens.Contains(screen) && rows == 0 ? "draws no list rows" : null;

        void Walk(DependencyObject node)
        {
            if (node is UIElement { Visibility: Visibility.Collapsed })
            {
                return;
            }

            if (node is TextBlock { Text.Length: > 0 })
            {
                words++;
            }

            // A ComboBox and the like realise their items only when opened: lists and plain ItemsControls only.
            if (node is ItemsControl list && (list is ListViewBase || list.GetType() == typeof(ItemsControl)) && list.Items.Count > 0)
            {
                if (list.ContainerFromIndex(0) is null)
                {
                    undrawn ??= string.Create(CultureInfo.InvariantCulture, $"list {list.Name} has {list.Items.Count} items but drew none");
                }
                else
                {
                    rows++;
                }
            }

            var children = VisualTreeHelper.GetChildrenCount(node);
            for (var i = 0; i < children; i++)
            {
                Walk(VisualTreeHelper.GetChild(node, i));
            }
        }
    }

    // Start a run draws its form templates (ArgField, and FormQuestion for a preset waiting at a form) only for the
    // chosen preset: choose each in turn, so Native AOT draws every template the screen has, then the first again.
    private async Task ChooseEveryPresetAsync(List<string> failures)
    {
        var startRun = Shell.StartRun;
        var rows = startRun.Rows.ToList();
        var questions = false;
        foreach (var row in rows)
        {
            startRun.Select(row);
            await FramesAsync(6);
            questions |= startRun.FormQuestions.Count > 0;
            if (EmptyReason(Screen.StartRun) is { } reason)
            {
                failures.Add("start (" + row.Name + ") " + reason);
            }
        }

        if (!rows.Exists(r => r.Fields.Count > 0))
        {
            failures.Add("start has no built-in preset with a form field, so the field template was never drawn");
        }

        if (!questions)
        {
            failures.Add("start has no built-in preset waiting at a form, so the question template was never drawn");
        }

        startRun.Select(rows.FirstOrDefault());
    }

    // A screen switch, timed from the call to the second frame after it: the first frame lays the page out, the second
    // starts once that one is drawn.
    private async Task<double> TimeSwitchAsync(Screen screen)
    {
        var watch = Stopwatch.StartNew();
        Go(screen);
        await NextFrameAsync();
        await NextFrameAsync();
        return watch.Elapsed.TotalMilliseconds;
    }

    // Karthik, 2 Dec 2026: the caption buttons kept Windows' colours when Board's theme was the other one. After a switch
    // each way, their glyphs must be the ink the window's own words resolve to (FixtureWords: NewsInkBrush by
    // ThemeResource), and the two inks must differ. Puts the theme back after.
    private async Task CheckCaptionButtonsAsync(List<string> failures)
    {
        var was = Root.RequestedTheme;
        var inks = new HashSet<Windows.UI.Color>();
        foreach (var theme in (ElementTheme[])[ElementTheme.Dark, ElementTheme.Light])
        {
            Root.RequestedTheme = theme;
            await FramesAsync(6);
            var ink = (FixtureWords.Foreground as SolidColorBrush)?.Color;
            var glyphs = AppWindow.TitleBar.ButtonForegroundColor;
            if (ink is null || !Nullable.Equals(glyphs, ink))
            {
                failures.Add($"after a switch to {theme} the caption buttons' foreground is {Hex(glyphs)}, not the ink {Hex(ink)}");
            }
            else
            {
                inks.Add(ink.Value);
            }
        }

        if (inks.Count == 1)
        {
            failures.Add("the caption buttons' ink is " + Hex(inks.First()) + " in both themes");
        }

        Root.RequestedTheme = was;
        await FramesAsync(2);
    }

    // A colour as "#AARRGGBB", or "none".
    private static string Hex(Windows.UI.Color? c) =>
        c is { } v ? string.Create(CultureInfo.InvariantCulture, $"#{v.A:X2}{v.R:X2}{v.G:X2}{v.B:X2}") : "none";

    private static Task NextFrameAsync()
    {
        var done = new TaskCompletionSource();
        EventHandler<object>? onFrame = null;
        onFrame = (_, _) =>
        {
            CompositionTarget.Rendering -= onFrame;
            done.TrySetResult();
        };
        CompositionTarget.Rendering += onFrame;
        return done.Task;
    }

    private static async Task FramesAsync(int count)
    {
        for (var i = 0; i < count; i++)
        {
            await NextFrameAsync();
        }
    }

    // Prints "self-test first-frame-ms <n> screens ok", one "self-test switch-ms <slug> <ms>" per screen, and each
    // failure on stderr; exits 0, or 2 when a screen threw, looked empty or switched over twice the budget.
    private async Task SelfTestAsync(Task firstRefresh)
    {
#pragma warning disable CA1031 // Whatever a screen throws is recorded, and the test must exit with a code.
        var failures = _selfTestFailures = [];
        try
        {
            await NextFrameAsync();
            double firstFrameMs;
            using (var process = Process.GetCurrentProcess())
            {
                firstFrameMs = (DateTime.Now - process.StartTime).TotalMilliseconds;
            }

            await firstRefresh;
            if (Shell.StatusWords != "Service up")
            {
                failures.Add("the title bar says " + Shell.StatusWords);
            }

            // Cold: each screen once, checked once its reads have landed.
            foreach (var screen in Screens.All)
            {
                _selfTestAt = screen.Slug;
                try
                {
                    Go(screen.Screen);
                    await FramesAsync(SettleFrames);
                    if (EmptyReason(screen.Screen) is { } reason)
                    {
                        failures.Add(screen.Slug + " " + reason);
                    }

                    if (screen.Screen == Screen.StartRun)
                    {
                        await ChooseEveryPresetAsync(failures);
                    }
                }
                catch (Exception e) when (CatchSelfTestFailure(e))
                {
                    // Recorded; on to the next screen.
                }
            }

            // Warm: from the Desk to each screen (from Runs to the Desk), every page visited once already.
            foreach (var screen in Screens.All)
            {
                _selfTestAt = screen.Slug + " (warm switch)";
                try
                {
                    Go(screen.Screen == Screen.Desk ? Screen.Runs : Screen.Desk);
                    await FramesAsync(SettleFrames);
                    var ms = await TimeSwitchAsync(screen.Screen);
                    await Console.Out.WriteLineAsync(string.Create(CultureInfo.InvariantCulture, $"self-test switch-ms {screen.Slug} {ms:F1}"));
                    if (ms > 2 * SwitchBudgetMs)
                    {
                        failures.Add(string.Create(CultureInfo.InvariantCulture, $"{screen.Slug} warm switch took {ms:F1} ms, over twice the {SwitchBudgetMs} ms budget"));
                    }
                }
                catch (Exception e) when (CatchSelfTestFailure(e))
                {
                    // Recorded; on to the next screen.
                }
            }

            _selfTestAt = "caption buttons";
            await CheckCaptionButtonsAsync(failures);

            if (Shell.Hotline is BuiltInFixture { Refused.Count: > 0 } fixture)
            {
                failures.Add("no built-in answer for " + string.Join(", ", fixture.Refused.Distinct()));
            }

            foreach (var failure in failures)
            {
                await Console.Error.WriteLineAsync("self-test failed: " + failure);
            }

            await Console.Out.WriteLineAsync(string.Create(CultureInfo.InvariantCulture, $"self-test first-frame-ms {firstFrameMs:F0} screens {(failures.Count == 0 ? "ok" : "failed")}"));
            await Console.Out.FlushAsync();
            await Console.Error.FlushAsync();
            Environment.Exit(failures.Count == 0 ? 0 : 2);
        }
        catch (Exception e)
        {
            await Console.Error.WriteLineAsync("self-test failed at " + _selfTestAt + ": " + Redact.Text(e.ToString()));
            await Console.Error.FlushAsync();
            Environment.Exit(1);
        }
#pragma warning restore CA1031
    }
}
