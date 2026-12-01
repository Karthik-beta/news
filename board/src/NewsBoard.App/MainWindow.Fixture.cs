#if FIXTURE
using System.Globalization;
using System.Runtime.InteropServices.WindowsRuntime;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using NewsBoard.Core.Shell;
using NewsBoard.Desktop.Views;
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
}
#endif
