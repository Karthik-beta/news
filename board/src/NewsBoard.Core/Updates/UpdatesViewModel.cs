using System.ComponentModel;
using System.Text;
using System.Text.Json;
using System.Xml;
using CommunityToolkit.Mvvm.ComponentModel;
using NewsBoard.Core.Hotline;
using NewsBoard.Core.Shell;

namespace NewsBoard.Core.Updates;

/// <summary>
/// Settings, Updates (ADR 0019 section 10, amended 2 Dec 2026): the installed and newest Board and service, Check for
/// updates, and Update Board and Update the service (H tier). Board downloads from the public releases, checks the
/// SHA-256 and the build's attestation with <c>gh</c> under the policy of <c>scripts/update-bureau.ps1</c>, then
/// either stages <c>news.exe</c> through the installed service binary (one UAC prompt) and sends <c>service.update</c>,
/// or checks the package's signer against the service's pin and installs it over itself.
/// </summary>
public sealed partial class UpdatesViewModel : ObservableObject
{
    private const string NoGh = "Board needs the GitHub CLI to check where a build came from, and there is no gh on PATH. "
        + "Install it (winget install GitHub.cli), sign in with gh auth login, start Board again, then try again.";

    private static readonly TimeSpan RestartWait = TimeSpan.FromMinutes(10);

    private readonly IHotline _hotline;
    private readonly IUpdateHost _host;
    private readonly TimeProvider _time;
    private readonly Func<TimeZoneInfo> _zone;
    private BoardRelease? _board;
    private ServiceRelease? _service;
    private bool _busy;

    /// <summary>Updates read through <paramref name="host"/> and the service through <paramref name="hotline"/>.</summary>
    public UpdatesViewModel(IHotline hotline, IUpdateHost host, HTierGuard guard, TimeProvider time, Func<TimeZoneInfo> zone)
    {
        _hotline = hotline;
        _host = host;
        _time = time;
        _zone = zone;
        Guard = guard;
        CheckedLine = "Not checked yet.";
        BoardInstalled = host.BoardVersion is { } version
            ? "Installed: version " + version
            : "Installed: none. This Board runs without its package (a development build), so it cannot update itself.";
        BoardLatest = "";
        ServiceInstalled = "";
        ServiceLatest = "";
        Step = "";
        Answer = "";
        Refusal = "";
        DeskLine = "";
        CanCheck = true;
        guard.PropertyChanged += OnGuardChanged;
    }

    /// <summary>The shell's high-tier guard.</summary>
    public HTierGuard Guard { get; }

    /// <summary>Set by the shell: the service is about to restart, so a dropped pipe is expected for a while.</summary>
    public Action? ServiceRestarting { get; set; }

    /// <summary>How often the restart wait asks the service for its build.</summary>
    internal TimeSpan PollEvery { get; set; } = TimeSpan.FromSeconds(3);

    /// <summary>"Checked 14:05", or why not yet.</summary>
    [ObservableProperty]
    public partial string CheckedLine { get; private set; }

    /// <summary>"Installed: version 1.0.12.0".</summary>
    [ObservableProperty]
    public partial string BoardInstalled { get; private set; }

    /// <summary>"Latest: version 1.0.14.0, newer than this one", or why it is not known.</summary>
    [ObservableProperty]
    public partial string BoardLatest { get; private set; }

    /// <summary>"Installed: version 0.1.0, commit 8631d29".</summary>
    [ObservableProperty]
    public partial string ServiceInstalled { get; private set; }

    /// <summary>"Latest: commit 4b1c9e2, built 2 Dec 13:50, newer than the installed one", or why it is not known.</summary>
    [ObservableProperty]
    public partial string ServiceLatest { get; private set; }

    /// <summary>What an update is doing now, in words; empty when none is running.</summary>
    [ObservableProperty]
    public partial string Step { get; private set; }

    /// <summary>A download's progress from 0 to 1.</summary>
    [ObservableProperty]
    public partial double Progress { get; private set; }

    /// <summary>Whether a download with a known size is running (the meter shows).</summary>
    [ObservableProperty]
    public partial bool HasProgress { get; private set; }

    /// <summary>The result of the last update.</summary>
    [ObservableProperty]
    public partial string Answer { get; private set; }

    /// <summary>A refusal or failure in words, in bold ink.</summary>
    [ObservableProperty]
    public partial string Refusal { get; private set; }

    /// <summary>The Desk's short line when something is newer; empty otherwise.</summary>
    [ObservableProperty]
    public partial string DeskLine { get; private set; }

    /// <summary>Whether the channel has a newer Board than the installed package.</summary>
    [ObservableProperty]
    public partial bool IsBoardNewer { get; private set; }

    /// <summary>Whether the channel's service build is not the one the service runs.</summary>
    [ObservableProperty]
    public partial bool IsServiceNewer { get; private set; }

    /// <summary>Whether Check for updates may be pressed.</summary>
    [ObservableProperty]
    public partial bool CanCheck { get; private set; }

    /// <summary>Whether Update Board may be pressed: a newer package, the guard armed, nothing running.</summary>
    [ObservableProperty]
    public partial bool CanUpdateBoard { get; private set; }

    /// <summary>Whether Update the service may be pressed: a newer build, the guard armed, nothing running.</summary>
    [ObservableProperty]
    public partial bool CanUpdateService { get; private set; }

    /// <summary>Check for updates.</summary>
    public void Check() => _ = CheckAsync();

    /// <summary>Update Board (H tier).</summary>
    public void UpdateBoard() => _ = UpdateBoardAsync();

    /// <summary>Update the service (H tier).</summary>
    public void UpdateService() => _ = UpdateServiceAsync();

    /// <summary>Reads the installed versions and the channels. Each part fails alone and says why; never throws.</summary>
    public async Task CheckAsync(CancellationToken cancellationToken = default)
    {
        if (_busy)
        {
            return;
        }

        _busy = true;
        Recompute();
        try
        {
            await ReadAsync(cancellationToken);
        }
        finally
        {
            _busy = false;
            Recompute();
        }
    }

    /// <summary>Downloads, verifies, stages and swaps in the channel's <c>news.exe</c>, then waits for the restart.</summary>
    public async Task UpdateServiceAsync()
    {
        // Before any await: the buttons are off while this runs, whatever the guard said a moment ago.
        Guard.Disarm();
        if (_busy || !IsServiceNewer || _service is not { } release)
        {
            return;
        }

        _busy = true;
        Recompute();
        Answer = "";
        Refusal = "";
        try
        {
            await StageServiceAsync(release);
            Step = "Asking the service to swap in the new build.";
            HasProgress = false;
            // Sent once, never retried (H tier).
            var reply = await _hotline.RequestAsync("service.update", Commands.NoArgs);
            if (reply.Error is { } error)
            {
                Refusal = error.Text ?? error.Message;
                return;
            }

            Answer = reply.Data.TryGetProperty("text", out var text) ? text.GetString() ?? "" : "";
            ServiceRestarting?.Invoke();
            await WaitForServiceAsync(release.Commit);
        }
        catch (Exception e) when (IsFailure(e))
        {
            Refusal = e.Message;
        }
        finally
        {
            await ReadAfterAsync();
        }
    }

    /// <summary>Downloads and verifies the channel's Board package, then installs it over this Board.</summary>
    public async Task UpdateBoardAsync()
    {
        Guard.Disarm();
        if (_busy || !IsBoardNewer || _board is not { } release)
        {
            return;
        }

        _busy = true;
        Recompute();
        Answer = "";
        Refusal = "";
        try
        {
            var msix = await VerifyBoardAsync(release);
            Step = "Installing Board " + release.Version + ". Windows closes Board and opens it again when it is done.";
            HasProgress = false;
            var refused = await _host.InstallBoardAsync(msix, CancellationToken.None);
            if (refused is null)
            {
                Answer = "Board " + release.Version + " is installed. Close Board and open it again to use it.";
            }
            else
            {
                Refusal = "Windows did not install Board " + release.Version + ": " + refused;
            }
        }
        catch (Exception e) when (IsFailure(e))
        {
            Refusal = e.Message;
        }
        finally
        {
            await ReadAfterAsync();
        }
    }

    // What scripts/update-bureau.ps1 does for news.exe, then its stage through the installed binary. Throws with the
    // reason in words on any refusal.
    private async Task StageServiceAsync(ServiceRelease release)
    {
        var folder = _host.NewFolder("service-" + release.Commit[..12]);
        var exe = Path.Combine(folder, "news.exe");
        await DownloadAsync(UpdateChannel.BureauExe, exe, "news.exe");
        Step = "Checking its SHA-256.";
        var got = await _host.Sha256Async(exe, CancellationToken.None);
        if (!UpdateChannel.SameHash(got, release.Sha256))
        {
            throw new InvalidDataException("Refused: the downloaded news.exe has SHA-256 " + got + ", not the channel's "
                + release.Sha256 + ". If a build is being published now, check again in a few minutes.");
        }

        var bundle = Path.Combine(folder, "news.exe.intoto.jsonl");
        await _host.DownloadAsync(UpdateChannel.BureauBundle, bundle, null, CancellationToken.None);
        await VerifyProvenanceAsync(exe, bundle, UpdateChannel.ServiceWorkflow, release.Commit);

        if (!_host.IsServiceInstalled)
        {
            throw new InvalidDataException("The Bureau service is not installed yet: run news service install from a build you trust, once.");
        }

        // A build the script staged already is not staged twice (no second UAC prompt).
        if (UpdateChannel.SameHash(_host.ReadStagedHash(), got))
        {
            return;
        }

        Step = "Staging it in the install folder. Windows asks for administrator permission.";
        var code = await _host.StageAsync(exe, CancellationToken.None);
        if (code is null)
        {
            throw new InvalidDataException("You declined the administrator prompt, so nothing was staged or sent to the service.");
        }

        if (code != 0)
        {
            throw new InvalidDataException("The elevated stage ended with code " + NewsFormat.Whole(code.Value)
                + ". Nothing was sent to the service. To see why, run news service stage \"" + exe + "\" in a terminal.");
        }

        // The elevated copy hashed the file it put in the admin-only folder; it must be the build verified above.
        var staged = _host.ReadStagedHash();
        if (!UpdateChannel.SameHash(staged, got))
        {
            throw new InvalidDataException("Refused: the staged copy (" + (staged?.Trim() ?? "no hash") + ") is not the verified build ("
                + got + "). Nothing was sent to the service; press Update the service again.");
        }
    }

    // What scripts/update-bureau.ps1 -Board checks before it installs. Returns the verified package's path.
    private async Task<string> VerifyBoardAsync(BoardRelease release)
    {
        if (_host.ReadBoardTrust() is not { } trust)
        {
            throw new InvalidDataException("Refused: the service has no Board signing pin yet (board-trust.json in the News install folder). "
                + "Create the signing key first (K9: news service trust-board), then try again.");
        }

        var pins = UpdateChannel.ParsePins(trust);
        Step = "Finding the newest Board release.";
        var list = await GhAsync(["release", "list", "--repo", UpdateChannel.Repo, "--exclude-drafts", "--limit", "100", "--json", "tagName"]);
        if (list.ExitCode != 0)
        {
            throw new InvalidDataException("Cannot list the releases (gh release list failed): " + LastLine(list.Output));
        }

        var latest = UpdateChannel.LatestBoardTag(list.Output)
            ?? throw new InvalidDataException("Refused: there is no board-v release yet.");
        if (latest != release.Tag)
        {
            throw new InvalidDataException("Refused: board-channel names " + release.Tag + ", but the newest release is " + latest
                + ". If a release is publishing now, check again in a few minutes.");
        }

        var folder = _host.NewFolder(release.Tag);
        var msix = Path.Combine(folder, release.Msix);
        await DownloadAsync(release.MsixUri, msix, release.Msix);
        Step = "Checking its SHA-256.";
        var want = Encoding.UTF8.GetString(await _host.FetchAsync(new Uri(release.MsixUri.AbsoluteUri + ".sha256"), CancellationToken.None)).Trim();
        var got = await _host.Sha256Async(msix, CancellationToken.None);
        if (!UpdateChannel.SameHash(got, want))
        {
            throw new InvalidDataException("Refused: " + release.Msix + " has SHA-256 " + got + ", not the release's (" + want + ").");
        }

        var commit = await GhAsync(["api", "repos/" + UpdateChannel.Repo + "/commits/" + release.Tag, "--jq", ".sha"]);
        var sha = commit.Output.Trim();
        if (commit.ExitCode != 0 || !UpdateChannel.IsHex(sha, 40))
        {
            throw new InvalidDataException("Refused: cannot resolve " + release.Tag + " to a commit (" + LastLine(commit.Output) + ").");
        }

        var bundle = msix + ".intoto.jsonl";
        await _host.DownloadAsync(new Uri(release.MsixUri.AbsoluteUri + ".intoto.jsonl"), bundle, null, CancellationToken.None);
        await VerifyProvenanceAsync(msix, bundle, UpdateChannel.BoardWorkflow, sha);
        Step = "Checking its signature against the service's pin.";
        if (UpdateChannel.SignerRefusal(_host.ReadSignature(msix), pins) is { } refusal)
        {
            throw new InvalidDataException(refusal);
        }

        return msix;
    }

    private async Task VerifyProvenanceAsync(string file, string bundle, string workflow, string commit)
    {
        Step = "Checking where it was built (gh attestation verify).";
        var result = await GhAsync(UpdateChannel.AttestationArgs(file, bundle, workflow, commit));
        if (result.ExitCode != 0)
        {
            throw new InvalidDataException("Refused: the build-provenance attestation did not verify (" + LastLine(result.Output) + ").");
        }
    }

    private async Task<ToolResult> GhAsync(IReadOnlyList<string> args) =>
        await _host.GhAsync(args, CancellationToken.None) ?? throw new InvalidDataException(NoGh);

    private async Task DownloadAsync(Uri uri, string path, string name)
    {
        Step = "Downloading " + name + ".";
        Progress = 0;
        HasProgress = false;
        // Progress<T> reports on the thread that made it (the UI thread in the app).
        var progress = new Progress<DownloadProgress>(p =>
        {
            if (p.Total is { } total && total > 0)
            {
                Progress = Math.Clamp((double)p.Done / total, 0, 1);
                HasProgress = true;
                Step = "Downloading " + name + ": " + NewsFormat.Megabytes(p.Done) + " of " + NewsFormat.Megabytes(total) + ".";
            }
            else
            {
                Step = "Downloading " + name + ": " + NewsFormat.Megabytes(p.Done) + ".";
            }
        });
        await _host.DownloadAsync(uri, path, progress, CancellationToken.None);
        HasProgress = false;
    }

    // Asks the service for its build until it runs the new one. A dropped pipe is the restart, not a failure.
    private async Task WaitForServiceAsync(string commit)
    {
        Step = "Waiting for the service to restart with the new build. Windows starts it again within a minute of the swap.";
        var until = _time.GetUtcNow() + RestartWait;
        while (_time.GetUtcNow() < until)
        {
            await Task.Delay(PollEvery, _time);
            try
            {
                var reply = await _hotline.RequestAsync(Commands.ServicePing, Commands.NoArgs);
                var ping = reply.Ok ? reply.Data.Deserialize(HotlineJson.Default.PingData) : null;
                if (ping is { State: "up" } && UpdateChannel.IsCurrent(UpdateChannel.CommitOf(ping.Build), commit))
                {
                    Answer = "The service now runs commit " + commit[..7] + ".";
                    return;
                }
            }
            catch (Exception e) when (IsServiceFailure(e))
            {
                // Restarting: keep waiting.
            }
        }

        Answer = "The service has not come back with the new build after " + NewsFormat.Duration(RestartWait)
            + ". If it was waiting for AI calls or publishes to finish, it swaps when they have; this section shows the build it runs.";
    }

    // The refresh after an answer: still busy (H tier), so nothing can be pressed until the lines are current.
    private async Task ReadAfterAsync()
    {
        Step = "";
        HasProgress = false;
        try
        {
            await ReadAsync(CancellationToken.None);
        }
        finally
        {
            _busy = false;
            Guard.Disarm();
            Recompute();
        }
    }

    private async Task ReadAsync(CancellationToken cancellationToken)
    {
        var zone = _zone();
        var now = _time.GetUtcNow();
        var installedBoard = _host.BoardVersion;
        try
        {
            _board = UpdateChannel.ParseAppInstaller(Encoding.UTF8.GetString(await _host.FetchAsync(UpdateChannel.BoardChannel, cancellationToken)));
            IsBoardNewer = installedBoard is not null && _board.Version > installedBoard;
            BoardLatest = "Latest: version " + _board.Version + (IsBoardNewer ? ", newer than this one" : installedBoard is null ? "" : ", the one installed");
        }
        catch (Exception e) when (IsFailure(e))
        {
            _board = null;
            IsBoardNewer = false;
            BoardLatest = "Latest: not known. " + e.Message;
        }

        string? installedCommit = null;
        var serviceKnown = false;
        try
        {
            var reply = await _hotline.RequestAsync(Commands.ServicePing, Commands.NoArgs, cancellationToken);
            if (reply.Error is { } error)
            {
                ServiceInstalled = "Installed: not known. " + (error.Text ?? error.Message);
            }
            else
            {
                var ping = reply.Data.Deserialize(HotlineJson.Default.PingData)
                    ?? throw new InvalidDataException("The service sent an empty status.");
                installedCommit = UpdateChannel.CommitOf(ping.Build);
                serviceKnown = true;
                ServiceInstalled = "Installed: version " + ping.Version
                    + (installedCommit is null ? ", built without a commit id (" + ping.Build + ")" : ", commit " + installedCommit[..7]);
            }
        }
        catch (Exception e) when (IsServiceFailure(e))
        {
            ServiceInstalled = "Installed: not known. The service is not reachable: " + e.Message;
        }

        try
        {
            _service = UpdateChannel.ParseBureau(await _host.FetchAsync(UpdateChannel.BureauManifest, cancellationToken));
            IsServiceNewer = serviceKnown && !UpdateChannel.IsCurrent(installedCommit, _service.Commit);
            ServiceLatest = "Latest: commit " + _service.Commit[..7]
                + (_service.BuiltAt is { } at ? ", built " + NewsFormat.Time(at, now, zone) : "")
                + (IsServiceNewer ? ", not the one installed" : serviceKnown ? ", the one installed" : "");
        }
        catch (Exception e) when (IsFailure(e))
        {
            _service = null;
            IsServiceNewer = false;
            ServiceLatest = "Latest: not known. " + e.Message;
        }

        CheckedLine = "Checked " + NewsFormat.Time(now, now, zone) + " " + NewsFormat.ZoneLabel(zone) + ".";
        DeskLine = (IsBoardNewer, IsServiceNewer) switch
        {
            (true, true) => "Updates are ready for Board and the service: Settings, Updates.",
            (true, false) => "Board " + _board!.Version + " is ready to install: Settings, Updates.",
            (false, true) => "A new service build is ready: Settings, Updates.",
            _ => "",
        };
    }

    private void Recompute()
    {
        CanCheck = !_busy;
        CanUpdateBoard = Guard.IsArmed && !_busy && IsBoardNewer;
        CanUpdateService = Guard.IsArmed && !_busy && IsServiceNewer;
    }

    private void OnGuardChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(HTierGuard.IsArmed))
        {
            Recompute();
        }
    }

    private static string LastLine(string output) =>
        output.Split('\n', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries).LastOrDefault() ?? "no output";

    private static bool IsServiceFailure(Exception e) =>
        e is IOException or TimeoutException or InvalidDataException or JsonException or UnauthorizedAccessException or FormatException;

    // Network, file and parse failures, and every refusal (InvalidDataException, an IOException).
    private static bool IsFailure(Exception e) =>
        IsServiceFailure(e) || e is HttpRequestException or OperationCanceledException or XmlException or InvalidOperationException;
}
