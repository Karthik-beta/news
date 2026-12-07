using System.Globalization;
using System.Text.Json;

namespace NewsBoard.Core.Desk;

/// <summary>One of the four views of the home page that a Frontpage gate's preview names (ADR 0010, section 6).</summary>
/// <param name="Theme"><c>light</c> or <c>dark</c>: the colour scheme the browser prefers.</param>
/// <param name="Size"><c>phone</c> or <c>desktop</c>.</param>
/// <param name="Width">The browser's width, in pixels.</param>
/// <param name="Height">The browser's height, in pixels.</param>
/// <param name="Url">The page, on this computer.</param>
public sealed record PreviewView(string Theme, string Size, int Width, int Height, Uri Url);

/// <summary>What the preview server answered in the very load that was photographed.</summary>
/// <param name="Header">That response's <c>X-News-Preview</c>, or null when it had none or was not a 200.</param>
/// <param name="Png">The screenshot.</param>
public sealed record PreviewCapture(string? Header, ReadOnlyMemory<byte> Png);

/// <summary>A screenshot Board shows: the view and its PNG.</summary>
/// <param name="View">The view it is of.</param>
/// <param name="Png">The PNG bytes.</param>
public sealed record PreviewShot(PreviewView View, ReadOnlyMemory<byte> Png)
{
    /// <summary><c>Light, phone, 390 by 844</c>.</summary>
    public string Label => char.ToUpperInvariant(View.Theme[0]) + View.Theme[1..] + ", " + View.Size + ", "
        + NewsFormat.Whole(View.Width) + " by " + NewsFormat.Whole(View.Height);
}

/// <summary>
/// Takes the screenshots of the home page with a draft (ADR 0005 and 0010: Board takes them, the CLI writes none). The
/// Windows implementation drives a headless Microsoft Edge out of process; tests and Board's self-test use others.
/// </summary>
public interface IPreviewShooter
{
    /// <summary>
    /// One capture per view, in order. A failure to take them (no browser, the server down, a timeout) throws
    /// <see cref="IOException"/> or <see cref="TimeoutException"/> with the reason in words.
    /// </summary>
    Task<IReadOnlyList<PreviewCapture>> ShootAsync(IReadOnlyList<PreviewView> views, CancellationToken cancellationToken);
}

/// <summary>A build with no browser to take screenshots with: every attempt says so.</summary>
public sealed class NoPreviewShooter : IPreviewShooter
{
    /// <inheritdoc/>
    public Task<IReadOnlyList<PreviewCapture>> ShootAsync(IReadOnlyList<PreviewView> views, CancellationToken cancellationToken) =>
        Task.FromException<IReadOnlyList<PreviewCapture>>(new IOException("this build has no browser to take them with."));
}

internal enum PreviewState
{
    /// <summary>The gate has no preview views: nothing to show, nothing held back.</summary>
    None,

    /// <summary>The screenshots are being taken.</summary>
    Loading,

    /// <summary>All four loaded and the server's header matched the gate's draft hash.</summary>
    Ready,

    /// <summary>No screenshots are shown: a different draft, no header, no browser or a malformed preview.</summary>
    Refused,
}

internal sealed record PreviewOutcome(PreviewState State, string Message, IReadOnlyList<PreviewShot> Shots, bool CanRetry = false)
{
    internal const string Stays = " Approve stays off.";

    internal static PreviewOutcome None { get; } = new(PreviewState.None, "", []);

    internal static PreviewOutcome Loading { get; } = new(
        PreviewState.Loading, "Taking four screenshots of the home page with this draft. Approve stays off until they load.", []);

    /// <summary>No screenshots, and why. <paramref name="retry"/>: pressing Try again can help (the server may get the draft back).</summary>
    internal static PreviewOutcome Refuse(string words, bool retry = false) => new(PreviewState.Refused, words + Stays, [], retry);
}

/// <summary>
/// A Frontpage gate's preview, read from its received bytes: <c>{draft_id, url, sha256, views}</c> (the CLI's
/// <c>news home preview</c> output; the hash covers it with the rest of the gate). Board shows the screenshots only
/// when the server's <c>X-News-Preview</c> equals <c>sha256</c>, the hash of the draft the gate asks about.
/// </summary>
internal sealed record HomePreviewPlan(string Sha, IReadOnlyList<PreviewView> Views, PreviewOutcome? Refusal, string DraftId = "")
{
    private const int MinSide = 200;
    private const int MaxSide = 4000;

    /// <summary>The plan, or null when the preview has no <c>views</c> (another gate, or an older shape).</summary>
    internal static HomePreviewPlan? Read(ReadOnlyMemory<byte>? preview)
    {
        if (preview is not { } bytes)
        {
            return null;
        }

        using var document = JsonDocument.Parse(bytes);
        var root = document.RootElement;
        if (root.ValueKind != JsonValueKind.Object || !root.TryGetProperty("views", out var list))
        {
            return null;
        }

        if (!root.TryGetProperty("sha256", out var sha) || sha.ValueKind != JsonValueKind.String || !IsSha(sha.GetString()))
        {
            return Refused("", PreviewOutcome.Refuse("This gate does not say which draft its preview shows, so Board shows no screenshots."));
        }

        var views = new List<PreviewView>();
        if (list.ValueKind == JsonValueKind.Array)
        {
            foreach (var item in list.EnumerateArray())
            {
                if (ReadView(item) is not { } view)
                {
                    break;
                }

                views.Add(view);
            }
        }

        var four = views.Count == 4 && views.Select(v => v.Theme + v.Size).Distinct(StringComparer.Ordinal).Count() == 4;
        if (!four)
        {
            return Refused("", PreviewOutcome.Refuse("The preview does not name four views of the home page that Board can photograph, so Board shows no screenshots."));
        }

        var draft = root.TryGetProperty("draft_id", out var id) && id.ValueKind == JsonValueKind.Number && id.TryGetInt64(out var number)
            ? number.ToString(CultureInfo.InvariantCulture)
            : "";
        return new HomePreviewPlan(sha.GetString()!, views, null, draft);
    }

    /// <summary>Board could not take the screenshots (the page did not answer, Edge failed): they can be tried again.</summary>
    internal PreviewOutcome Failed(string why) =>
        Retryable("Board could not take the screenshots: " + (why is [.., '.'] ? why : why + "."));

    // The way back from a refusal: put the draft on the preview server again (the same bytes, so the same hash), then try.
    private PreviewOutcome Retryable(string words) =>
        PreviewOutcome.Refuse(
            words + " Run `news home preview" + (DraftId.Length > 0 ? " " + DraftId : "") + "` to put this draft back on the preview server, then press Try again.",
            retry: true);

    /// <summary>
    /// What the captures say: all four with the gate's hash show; a missing header, another hash or a short answer do not.
    /// </summary>
    internal PreviewOutcome Judge(IReadOnlyList<PreviewCapture> captures)
    {
        if (captures.Count != Views.Count || captures.Any(c => c.Png.IsEmpty))
        {
            return Failed("the browser did not return a screenshot of each view.");
        }

        if (captures.Any(c => string.IsNullOrEmpty(c.Header)))
        {
            return Retryable("The preview server did not say which draft it holds (it sent no X-News-Preview), so Board shows no screenshots.");
        }

        if (captures.Any(c => !string.Equals(c.Header, Sha, StringComparison.Ordinal)))
        {
            return Retryable("The preview server holds a different draft from the one this gate asks about, so Board shows no screenshots.");
        }

        return new PreviewOutcome(PreviewState.Ready, "", [.. Views.Select((v, i) => new PreviewShot(v, captures[i].Png))]);
    }

    private static HomePreviewPlan Refused(string sha, PreviewOutcome refusal) => new(sha, [], refusal);

    private static bool IsSha(string? value) =>
        value is { Length: 64 } && value.All(c => c is (>= '0' and <= '9') or (>= 'a' and <= 'f'));

    // One view, or null when it is not one Board will photograph: only the page on this computer, over http.
    private static PreviewView? ReadView(JsonElement item)
    {
        if (item.ValueKind != JsonValueKind.Object)
        {
            return null;
        }

        var theme = Text(item, "theme");
        var size = Text(item, "size");
        var width = Side(item, "width");
        var height = Side(item, "height");
        if (theme is not ("light" or "dark") || size is not ("phone" or "desktop") || width is null || height is null
            || !Uri.TryCreate(Text(item, "url"), UriKind.Absolute, out var url)
            || url.Scheme != Uri.UriSchemeHttp || !url.IsLoopback || url.UserInfo.Length > 0)
        {
            return null;
        }

        return new PreviewView(theme, size, width.Value, height.Value, url);
    }

    private static string? Text(JsonElement item, string name) =>
        item.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String ? value.GetString() : null;

    private static int? Side(JsonElement item, string name) =>
        item.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.Number && value.TryGetInt32(out var side) && side is >= MinSide and <= MaxSide
            ? side
            : null;
}

/// <summary>
/// Takes a gate's screenshots once per subject: a refresh that brings the same gate keeps what is shown or being
/// taken; another gate, or another version of this one, stops the taking (the browser is closed) and starts again.
/// </summary>
internal sealed class PreviewLoader(IPreviewShooter shooter, Action<PreviewOutcome> show)
{
    // A load failure gets one more go after this; a hash that does not match does not.
    private static readonly TimeSpan RetryAfter = TimeSpan.FromMilliseconds(500);

    private GateSnapshot? _for;
    private Action? _cancel;
    private int _generation;

    /// <summary>Follows the gate now shown (null: none).</summary>
    internal void Apply(GateSnapshot? gate)
    {
        var plan = gate is null ? null : HomePreviewPlan.Read(gate.Preview);
        if (plan is null)
        {
            Stop();
            _for = null;
            show(PreviewOutcome.None);
            return;
        }

        if (_for is not null && _for.Equals(gate))
        {
            return;
        }

        Stop();
        _for = gate;
        if (plan.Refusal is { } refusal)
        {
            show(refusal);
            return;
        }

        show(PreviewOutcome.Loading);
        _ = TakeAsync(plan, _generation);
    }

    /// <summary>"Try again": takes the shown gate's screenshots again, after a failure or a refusal that can change.</summary>
    internal void Retry()
    {
        if (_for is null || HomePreviewPlan.Read(_for.Preview) is not { Refusal: null } plan)
        {
            return;
        }

        Stop();
        show(PreviewOutcome.Loading);
        _ = TakeAsync(plan, _generation);
    }

    /// <summary>Stops the taking (the browser is closed). The window calls it as it closes.</summary>
    internal void Stop()
    {
        _generation++;
        var cancel = _cancel;
        _cancel = null;
        try
        {
            cancel?.Invoke();
        }
        catch (ObjectDisposedException)
        {
            // The taking had just finished.
        }
    }

    private async Task TakeAsync(HomePreviewPlan plan, int generation)
    {
        using var source = new CancellationTokenSource();
        _cancel = source.Cancel;
        PreviewOutcome? outcome = null;
        string? failure = null;
        for (var attempt = 0; attempt < 2 && outcome is null; attempt++)
        {
            try
            {
                if (attempt > 0)
                {
                    await Task.Delay(RetryAfter, source.Token);
                }

                outcome = plan.Judge(await shooter.ShootAsync(plan.Views, source.Token));
            }
            catch (OperationCanceledException)
            {
                return;
            }
#pragma warning disable CA1031 // However the browser fails, the Desk says why and keeps Approve off; it never crashes or waits for ever.
            catch (Exception e)
            {
                failure = e.Message;
            }
#pragma warning restore CA1031
        }

        outcome ??= plan.Failed(failure ?? "no reason was given.");

        if (generation == _generation)
        {
            _cancel = null;
            show(outcome);
        }
    }
}
