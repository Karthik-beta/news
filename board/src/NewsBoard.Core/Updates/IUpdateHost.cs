namespace NewsBoard.Core.Updates;

/// <summary>How far a download has got.</summary>
/// <param name="Done">Bytes received.</param>
/// <param name="Total">The whole size, when the server said.</param>
public readonly record struct DownloadProgress(long Done, long? Total);

/// <summary>A program's exit code and its standard output and error, together.</summary>
/// <param name="ExitCode">The exit code.</param>
/// <param name="Output">What it printed.</param>
public sealed record ToolResult(int ExitCode, string Output);

/// <summary>A package's Authenticode signature as Windows reports it.</summary>
/// <param name="LeafSha256">The SHA-256 of the signer certificate's DER, as hex; null when unsigned.</param>
/// <param name="IsValid">Whether WinVerifyTrust returned success.</param>
/// <param name="Status">Windows' verdict in words or as its code, for a refusal.</param>
public sealed record PackageSignature(string? LeafSha256, bool IsValid, string Status);

/// <summary>
/// Everything an update does outside Board's own memory: the network, files, <c>gh</c>, the elevated
/// <c>news service stage</c>, the Authenticode check and the package install. The app implements it on Windows
/// (<c>WindowsUpdateHost</c>); tests, the self-test and the screenshot harness use canned answers
/// (<see cref="CannedUpdateHost"/>), so nothing in CI reaches GitHub.
/// </summary>
public interface IUpdateHost
{
    /// <summary>The installed package's version; null when Board runs without package identity.</summary>
    Version? BoardVersion { get; }

    /// <summary>Whether <c>%ProgramFiles%\News\news.exe</c> exists.</summary>
    bool IsServiceInstalled { get; }

    /// <summary>Fetches a small public file (a manifest, a hash).</summary>
    Task<byte[]> FetchAsync(Uri uri, CancellationToken cancellationToken);

    /// <summary>A new, empty folder of Board's own for one update's downloads; older ones are removed.</summary>
    string NewFolder(string name);

    /// <summary>Downloads <paramref name="uri"/> to <paramref name="path"/>, reporting progress when given.</summary>
    Task DownloadAsync(Uri uri, string path, IProgress<DownloadProgress>? progress, CancellationToken cancellationToken);

    /// <summary>The file's SHA-256 as hex.</summary>
    Task<string> Sha256Async(string path, CancellationToken cancellationToken);

    /// <summary>Runs <c>gh</c> from PATH with <paramref name="args"/>; null when there is no <c>gh</c> on PATH.</summary>
    Task<ToolResult?> GhAsync(IReadOnlyList<string> args, CancellationToken cancellationToken);

    /// <summary>The text of the service's <c>%ProgramFiles%\News\board-trust.json</c>, or null when there is none.</summary>
    string? ReadBoardTrust();

    /// <summary>
    /// Runs the installed <c>%ProgramFiles%\News\news.exe service stage &lt;path&gt;</c> elevated (one UAC prompt)
    /// and returns its exit code; null when the prompt was declined.
    /// </summary>
    Task<int?> StageAsync(string path, CancellationToken cancellationToken);

    /// <summary>The staged build's recorded hash (<c>news.exe.new.sha256</c> in the install folder), or null.</summary>
    string? ReadStagedHash();

    /// <summary>The package's signature: its signer and whether Windows calls it valid.</summary>
    PackageSignature ReadSignature(string path);

    /// <summary>
    /// Installs the package over the running Board, which Windows closes; Board asks to be started again first.
    /// Returns only when Windows refused (with its reason) or when Board was not closed (null).
    /// </summary>
    Task<string?> InstallBoardAsync(string path, CancellationToken cancellationToken);
}
