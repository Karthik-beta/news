using System.Globalization;
using Microsoft.UI.Windowing;
using Windows.Graphics;
using Windows.Storage;

namespace NewsBoard.Desktop;

/// <summary>
/// Size, position and maximised state in <c>ApplicationData.LocalSettings</c> (ADR 0019 section 4). A window that
/// would land off every screen opens on the primary monitor. Packaged runs only: unpackaged there is no
/// <c>ApplicationData</c>.
/// </summary>
internal static class WindowPlacement
{
    private const string Key = "window-placement";

    public static void Restore(AppWindow window)
    {
        if (ApplicationData.Current.LocalSettings.Values[Key] is not string saved)
        {
            return;
        }

        var parts = saved.Split(',');
        if (parts.Length != 5 || !parts.Take(4).All(p => int.TryParse(p, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out _)))
        {
            return;
        }

        var n = parts.Take(4).Select(p => int.Parse(p, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture)).ToArray();
        var rect = new RectInt32(n[0], n[1], Math.Max(n[2], 1), Math.Max(n[3], 1));
        if (DisplayArea.GetFromRect(rect, DisplayAreaFallback.None) is null)
        {
            var work = DisplayArea.Primary.WorkArea;
            rect = new RectInt32(work.X, work.Y, Math.Min(rect.Width, work.Width), Math.Min(rect.Height, work.Height));
        }

        window.MoveAndResize(rect);
        if (parts[4] == "max" && window.Presenter is OverlappedPresenter presenter)
        {
            presenter.Maximize();
        }
    }

    public static void Save(AppWindow window)
    {
        var maximised = window.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Maximized };
        // shortcut: a maximised window saves its maximised bounds, so un-maximising after a restart keeps that size.
        // Store the restored bounds (GetWindowPlacement) if that annoys.
        ApplicationData.Current.LocalSettings.Values[Key] = string.Create(
            CultureInfo.InvariantCulture,
            $"{window.Position.X},{window.Position.Y},{window.Size.Width},{window.Size.Height},{(maximised ? "max" : "normal")}");
    }
}
