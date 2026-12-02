using System.Text;

namespace NewsBoard.Core.Updates;

/// <summary>
/// Updates as the self-test and the screenshot harness show them: canned channel files and no side effects, so CI
/// never reaches GitHub. <c>current</c>: both up to date with the fake Bureau (whose build is <c>+8631d29</c>);
/// <c>available</c>: a newer Board and service build; <c>failed</c>: GitHub cannot be reached. Every action refuses.
/// </summary>
public sealed class CannedUpdateHost : IUpdateHost
{
    private const string FakeBureauCommit = "8631d29";

    private readonly string _state;

    /// <summary>A host in <paramref name="state"/>: <c>current</c>, <c>available</c> or <c>failed</c>.</summary>
    public CannedUpdateHost(string state)
    {
        if (state is not ("current" or "available" or "failed"))
        {
            throw new ArgumentException("The canned update states are current, available and failed.", nameof(state));
        }

        _state = state;
    }

    /// <inheritdoc/>
    public Version? BoardVersion { get; } = new(1, 0, 12, 0);

    /// <inheritdoc/>
    public bool IsServiceInstalled => true;

    /// <inheritdoc/>
    public Task<byte[]> FetchAsync(Uri uri, CancellationToken cancellationToken)
    {
        if (_state == "failed")
        {
            throw new HttpRequestException("No such host is known. (github.com:443)");
        }

        var newer = _state == "available";
        if (uri == UpdateChannel.BoardChannel)
        {
            return Task.FromResult(Encoding.UTF8.GetBytes(AppInstaller(newer ? "1.0.14.0" : "1.0.12.0")));
        }

        if (uri == UpdateChannel.BureauManifest)
        {
            var commit = newer ? "4b1c9e27d0a6f3b8e5c2a9d4f7e0b3c6a1d8e5f2" : FakeBureauCommit + "c2e94a71f05b8d3e6a9c1f4b7d0e3a6c9";
            return Task.FromResult(Encoding.UTF8.GetBytes(
                "{\"commit\":\"" + commit + "\",\"sha256\":\"" + new string('a', 64) + "\",\"built_at\":\"2026-12-02T08:20:00Z\"}"));
        }

        throw new HttpRequestException("The canned host serves only the two channel files.");
    }

    /// <inheritdoc/>
    public string NewFolder(string name) => throw Refused();

    /// <inheritdoc/>
    public Task DownloadAsync(Uri uri, string path, IProgress<DownloadProgress>? progress, CancellationToken cancellationToken) => throw Refused();

    /// <inheritdoc/>
    public Task<string> Sha256Async(string path, CancellationToken cancellationToken) => throw Refused();

    /// <inheritdoc/>
    public Task<ToolResult?> GhAsync(IReadOnlyList<string> args, CancellationToken cancellationToken) => throw Refused();

    /// <inheritdoc/>
    public string? ReadBoardTrust() => throw Refused();

    /// <inheritdoc/>
    public Task<int?> StageAsync(string path, CancellationToken cancellationToken) => throw Refused();

    /// <inheritdoc/>
    public string? ReadStagedHash() => throw Refused();

    /// <inheritdoc/>
    public PackageSignature ReadSignature(string path) => throw Refused();

    /// <inheritdoc/>
    public Task<string?> InstallBoardAsync(string path, CancellationToken cancellationToken) => throw Refused();

    /// <summary>board-release.yml's App Installer file for <paramref name="version"/>.</summary>
    public static string AppInstaller(string version)
    {
        var downloads = UpdateChannel.Downloads.AbsoluteUri;
        return "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
            + "<AppInstaller xmlns=\"http://schemas.microsoft.com/appx/appinstaller/2021\" Version=\"" + version + "\" Uri=\"" + downloads + "board-channel/NewsBoard.appinstaller\">\n"
            + "  <MainPackage Name=\"News.Board\" Publisher=\"CN=News Board Signing\" Version=\"" + version + "\" ProcessorArchitecture=\"x64\" Uri=\"" + downloads + "board-v" + version + "/NewsBoard_" + version + "_x64.msix\" />\n"
            + "  <UpdateSettings>\n"
            + "    <OnLaunch HoursBetweenUpdateChecks=\"0\" ShowPrompt=\"false\" UpdateBlocksActivation=\"false\" />\n"
            + "    <AutomaticBackgroundTask />\n"
            + "    <ForceUpdateFromAnyVersion>false</ForceUpdateFromAnyVersion>\n"
            + "  </UpdateSettings>\n"
            + "</AppInstaller>\n";
    }

    private static InvalidDataException Refused() => new("Fixture data: Board does not update itself here.");
}
