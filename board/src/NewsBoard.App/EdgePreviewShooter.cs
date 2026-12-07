using NewsBoard.Core.Desk;
using NewsBoard.Platform;

namespace NewsBoard.Desktop;

/// <summary>
/// Takes the home preview's screenshots with a headless Microsoft Edge (<see cref="EdgeCapture"/>): the lightest way
/// that works under Native AOT and MSIX, since no browser control, WebView2 runtime or user-data folder is part of
/// Board, and the page's code runs in another process. The header it reads is from the load it photographs.
/// </summary>
internal sealed class EdgePreviewShooter : IPreviewShooter
{
    /// <inheritdoc/>
    public async Task<IReadOnlyList<PreviewCapture>> ShootAsync(IReadOnlyList<PreviewView> views, CancellationToken cancellationToken)
    {
        var taken = await EdgeCapture.TakeAsync(views.Select(v => new EdgeView(v.Theme, v.Width, v.Height, v.Url)).ToArray(), cancellationToken);
        return taken.Select(t => new PreviewCapture(t.Header, t.Png)).ToArray();
    }
}
