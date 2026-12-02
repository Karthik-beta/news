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
    private async Task CaptureAsync(Task firstRefresh, string path, ScreenInfo screen)
    {
#pragma warning disable CA1031 // The harness must exit with a code whatever went wrong.
        try
        {
            await firstRefresh;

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

            // The gate controls arm one second after the last navigation; show them armed.
            await Task.Delay(HTierGuard.Hold + TimeSpan.FromMilliseconds(300));
            // Mica is not captured by RenderTargetBitmap: paint the chrome with its solid fallback. (A cast from a resource
            // lookup is fine here, in the JIT-only Fixture build; AOT code reads brushes from typed properties.)
            Root.Background = (Brush)Application.Current.Resources["SolidBackgroundFillColorBaseBrush"];
            await NextFrameAsync();
            await NextFrameAsync();

            await Console.Out.WriteLineAsync("screen-check " + (EmptyReason(screen.Screen) ?? "ok"));
            if (ContentFrame.Content is DeskPage desk)
            {
                await Console.Out.WriteLineAsync(string.Create(CultureInfo.InvariantCulture, $"desk-rows-in-view {desk.RowsInView()}"));
            }
            else
            {
                // A screen whose lists are empty (quiet) has nothing to keep in view: 0 of 0.
                var rows = ListRowsInView() ?? (0, 0);
                await Console.Out.WriteLineAsync(string.Create(CultureInfo.InvariantCulture, $"rows-in-view {rows.InView} {rows.Total}"));
            }

            await Console.Out.WriteLineAsync(string.Create(CultureInfo.InvariantCulture, $"window {Root.ActualWidth:F0}x{Root.ActualHeight:F0}"));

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
