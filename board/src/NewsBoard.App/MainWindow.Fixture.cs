#if FIXTURE
using System.Globalization;
using System.Runtime.InteropServices.WindowsRuntime;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using NewsBoard.Core.Shell;
using NewsBoard.Desktop.Views;
using Windows.Foundation;
using Windows.Graphics.Imaging;
using Windows.Storage.Streams;

namespace NewsBoard.Desktop;

/// <summary>
/// The screenshot harness's side of the window (Fixture configuration only, never published): times a warm switch
/// to the screen, waits for the high-tier hold to end, checks the screen is not empty, writes a PNG of the window and
/// exits.
/// </summary>
public sealed partial class MainWindow
{
    private async Task CaptureAsync(Task firstRefresh, string path, StartOptions options)
    {
        var screen = options.ScreenshotScreen;
#pragma warning disable CA1031 // The harness must exit with a code whatever went wrong.
        try
        {
            await firstRefresh;

            // A Frontpage gate's screenshots are taken by a browser, which would load the CPU while the switch is timed: wait
            // for it (60 s at most), so the shot shows how the gate ends up and the timing is the app's own.
            for (var i = 0; i < 600 && !Shell.Desk.PreviewSettled; i++)
            {
                await Task.Delay(100);
            }

            await FramesAsync(6);

            // Screen switch, warm (the budget is 100 ms; CI fails at twice that): to the screen and away once, then timed.
            var away = screen.Screen == Screen.Desk ? Screen.Runs : Screen.Desk;
            Go(screen.Screen);
            await NextFrameAsync();
            Go(away);
            await NextFrameAsync();
            var ms = await TimeSwitchAsync(screen.Screen);
            await Console.Out.WriteLineAsync(string.Create(CultureInfo.InvariantCulture, $"switch-ms {screen.Slug} {ms:F1}"));

            // Start a run: choose the preset whose run waits at a form, so the shots draw its questions.
            if (screen.Screen == Screen.StartRun)
            {
                for (var i = 0; i < 60 && Shell.StartRun.Rows.Count == 0; i++)
                {
                    await NextFrameAsync();
                }

                if (Shell.StartRun.Rows.FirstOrDefault(r => r.FormRun is not null) is { } waiting)
                {
                    Shell.StartRun.Select(waiting);
                }
            }

            // The live theme switch, by the Settings page's own Theme bar: the paper colour the window resolves before and after.
            if (options.SwitchTheme is { } theme)
            {
                var settings = ContentFrame.Content as SettingsPage ?? throw new InvalidOperationException("--switch-theme needs --screen settings.");
                var before = PaperColour();
                settings.SelectTheme(theme);
                await FramesAsync(6);
                await Console.Out.WriteLineAsync($"theme-switch {theme} paper {before} {PaperColour()}");
            }

            // --updates: Settings opens on its Updates section, which shows that canned state.
            if (options.Updates is not null && ContentFrame.Content is SettingsPage updatesPage)
            {
                updatesPage.ShowSection("updates");
                await FramesAsync(3);
            }

            // The gate controls arm one second after the last navigation; show them armed.
            await Task.Delay(HTierGuard.Hold + TimeSpan.FromMilliseconds(300));
            var gates = Shell.Desk;
            var preview = !gates.HasPreview ? "none" : gates.PreviewReady ? "ready" : gates.PreviewIsProblem ? "refused" : "loading";
            await Console.Out.WriteLineAsync($"preview {preview} approve {(gates.CanApprove ? "on" : "off")}");
            // Mica is not captured by RenderTargetBitmap: paint the chrome with its solid fallback, which is the paper
            // (read from the window, so it is the colour of the theme the window is in now).
            Root.Background = Paper.Background;
            await NextFrameAsync();
            await NextFrameAsync();

            await Console.Out.WriteLineAsync("caption " + CaptionColours());
            await Console.Out.WriteLineAsync("screen-check " + (EmptyReason(screen.Screen) ?? "ok"));
            if (ContentFrame.Content is DeskPage desk)
            {
                await Console.Out.WriteLineAsync(string.Create(CultureInfo.InvariantCulture, $"desk-rows-in-view {desk.RowsInView()}"));
                await Console.Out.WriteLineAsync("approve-in-view " + (desk.ApproveInView(Root) ? "yes" : "no"));
            }
            else
            {
                // A screen whose lists are empty (quiet) has nothing to keep in view: 0 of 0.
                var rows = ListRowsInView() ?? (0, 0);
                await Console.Out.WriteLineAsync(string.Create(CultureInfo.InvariantCulture, $"rows-in-view {rows.InView} {rows.Total}"));
            }

            await Console.Out.WriteLineAsync(string.Create(CultureInfo.InvariantCulture, $"window {Root.ActualWidth:F0}x{Root.ActualHeight:F0}"));

            // Start a run: the form's questions in view (--open-form drills in where the layout is stacked).
            // After the rows check above, which is of the list as the window first shows it.
            if (ContentFrame.Content is StartRunPage start)
            {
                if (options.OpenForm)
                {
                    start.OpenForm();
                }

                await FramesAsync(3);
                start.ShowFormQuestions(Root);
                await FramesAsync(3);
                await Console.Out.WriteLineAsync("form-in-view " + (start.FormInView(Root) ? "yes" : "no"));
            }

            var bitmap = new RenderTargetBitmap();
            await bitmap.RenderAsync(Root);
            var pixels = await bitmap.GetPixelsAsync();
            var dpi = 96 * Root.XamlRoot.RasterizationScale;
            using var stream = new InMemoryRandomAccessStream();
            var encoder = await BitmapEncoder.CreateAsync(BitmapEncoder.PngEncoderId, stream);
            encoder.SetPixelData(BitmapPixelFormat.Bgra8, BitmapAlphaMode.Premultiplied, (uint)bitmap.PixelWidth, (uint)bitmap.PixelHeight, dpi, dpi, pixels.ToArray());
            await encoder.FlushAsync();
            var bytes = new byte[stream.Size];
            using (var reader = new DataReader(stream.GetInputStreamAt(0)))
            {
                await reader.LoadAsync((uint)stream.Size);
                reader.ReadBytes(bytes);
            }

            await File.WriteAllBytesAsync(path, bytes);
            await Console.Out.WriteLineAsync("screenshot " + path);
            await Console.Out.FlushAsync();

            // The window as the screen shows it: the real backdrop behind the chrome again, and Windows' caption buttons.
            // screens.ps1 copies the rectangle off the screen to <png>-window.png; this waits for that file (20 s at most).
            if (options.WindowShot)
            {
                Root.Background = null;
                Activate();
                await FramesAsync(10);
                var (at, size) = (AppWindow.Position, AppWindow.Size);
                await Console.Out.WriteLineAsync(string.Create(CultureInfo.InvariantCulture, $"window-rect {at.X} {at.Y} {size.Width} {size.Height}"));
                await Console.Out.FlushAsync();
                var copied = System.IO.Path.ChangeExtension(path, null) + "-window.png";
                for (var i = 0; i < 200 && !File.Exists(copied); i++)
                {
                    await Task.Delay(100);
                }
            }

            Environment.Exit(0);
        }
        catch (Exception e)
        {
            await Console.Error.WriteLineAsync("screenshot failed: " + e);
            await Console.Error.FlushAsync();
            Environment.Exit(3);
        }
#pragma warning restore CA1031
    }

    // The window's paper as "#AARRGGBB", from the brush its ThemeResource resolved to.
    private string PaperColour() => Hex(ColourOf(Paper.Background));

    // The caption buttons' colours as Windows was given them ("none": Windows' own).
    private string CaptionColours()
    {
        var bar = AppWindow.TitleBar;
        return $"fg {Hex(bar.ButtonForegroundColor)} hover-fg {Hex(bar.ButtonHoverForegroundColor)} hover-bg {Hex(bar.ButtonHoverBackgroundColor)} "
            + $"pressed-fg {Hex(bar.ButtonPressedForegroundColor)} pressed-bg {Hex(bar.ButtonPressedBackgroundColor)} "
            + $"inactive-fg {Hex(bar.ButtonInactiveForegroundColor)} bg {Hex(bar.ButtonBackgroundColor)} inactive-bg {Hex(bar.ButtonInactiveBackgroundColor)}";
    }

    // The screen's first list with items (in tree order: the main table, or Start a run's presets), and how many of
    // its rows are wholly inside both the list and the window. Null when the screen has no such list.
    private (int InView, int Total)? ListRowsInView()
    {
        if (ContentFrame.Content is not Page page || FirstList(page) is not { } list)
        {
            return null;
        }

        var listBox = list.TransformToVisual(Root).TransformBounds(new Rect(0, 0, list.ActualWidth, list.ActualHeight));
        var top = Math.Max(0, listBox.Top);
        var bottom = Math.Min(Root.ActualHeight, listBox.Bottom);
        var count = 0;
        for (var i = 0; i < list.Items.Count; i++)
        {
            if (list.ContainerFromIndex(i) is FrameworkElement { Visibility: Visibility.Visible, ActualHeight: > 0 } row)
            {
                var box = row.TransformToVisual(Root).TransformBounds(new Rect(0, 0, row.ActualWidth, row.ActualHeight));
                if (box.Top >= top - 0.5 && box.Bottom <= bottom + 0.5)
                {
                    count++;
                }
            }
        }

        return (count, list.Items.Count);
    }

    private static ItemsControl? FirstList(DependencyObject node)
    {
        if (node is UIElement { Visibility: Visibility.Collapsed })
        {
            return null;
        }

        if (node is ItemsControl list && (list is ListViewBase || list.GetType() == typeof(ItemsControl)) && list.Items.Count > 0)
        {
            return list;
        }

        var children = VisualTreeHelper.GetChildrenCount(node);
        for (var i = 0; i < children; i++)
        {
            if (FirstList(VisualTreeHelper.GetChild(node, i)) is { } found)
            {
                return found;
            }
        }

        return null;
    }
}
#endif
