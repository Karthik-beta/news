using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using NewsBoard.Core.Updates;
using NewsBoard.Platform;
using Windows.ApplicationModel;
using Windows.Management.Deployment;

namespace NewsBoard.Desktop;

/// <summary>
/// Settings, Updates on this laptop (ADR 0019 section 10, amended 2 Dec 2026): downloads from the public releases into
/// Board's own folder, <c>gh</c> from PATH for the provenance check, the installed <c>news.exe service stage</c> run
/// elevated (one UAC prompt), WinVerifyTrust for the package's signer, and <c>PackageManager</c> to install Board over
/// itself. The service itself never downloads anything.
/// </summary>
internal sealed partial class WindowsUpdateHost : IUpdateHost, IDisposable
{
    // ERROR_CANCELLED: the UAC prompt was declined.
    private const int ErrorCancelled = 1223;

    private readonly HttpClient _http;

    public WindowsUpdateHost()
    {
#pragma warning disable CA2000 // The client owns its handler and disposes it.
        _http = new HttpClient(new HttpClientHandler { CheckCertificateRevocationList = true }, disposeHandler: true)
        {
            // Generous: news.exe and the package are tens of megabytes, and the link can be slow.
            Timeout = TimeSpan.FromMinutes(30),
        };
#pragma warning restore CA2000
        _http.DefaultRequestHeaders.UserAgent.ParseAdd("NewsBoard");
        if (AppPackage.IsPackaged)
        {
            var version = Package.Current.Id.Version;
            BoardVersion = new Version(version.Major, version.Minor, version.Build, version.Revision);
        }
    }

    public Version? BoardVersion { get; }

    public bool IsServiceInstalled => File.Exists(Path.Combine(PackageUpdate.NewsFolder, "news.exe"));

    public Task<byte[]> FetchAsync(Uri uri, CancellationToken cancellationToken) => _http.GetByteArrayAsync(uri, cancellationToken);

    public string NewFolder(string name)
    {
        var root = Path.Combine(CrashLog.LocalState(), "updates");
        if (Directory.Exists(root))
        {
            foreach (var old in Directory.GetDirectories(root))
            {
                try
                {
                    Directory.Delete(old, recursive: true);
                }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException)
                {
                    // A file still open from an earlier update: it goes next time.
                }
            }
        }

        var folder = Path.Combine(root, name + "-" + Convert.ToHexString(RandomNumberGenerator.GetBytes(4)));
        Directory.CreateDirectory(folder);
        return folder;
    }

    public async Task DownloadAsync(Uri uri, string path, IProgress<DownloadProgress>? progress, CancellationToken cancellationToken)
    {
        using var response = await _http.GetAsync(uri, HttpCompletionOption.ResponseHeadersRead, cancellationToken).ConfigureAwait(false);
        response.EnsureSuccessStatusCode();
        var total = response.Content.Headers.ContentLength;
        var source = await response.Content.ReadAsStreamAsync(cancellationToken).ConfigureAwait(false);
        await using (source.ConfigureAwait(false))
        {
            var target = new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.None, 81920, useAsync: true);
            await using (target.ConfigureAwait(false))
            {
                var buffer = new byte[81920];
                long done = 0;
                long reported = 0;
                int read;
                while ((read = await source.ReadAsync(buffer, cancellationToken).ConfigureAwait(false)) > 0)
                {
                    await target.WriteAsync(buffer.AsMemory(0, read), cancellationToken).ConfigureAwait(false);
                    done += read;
                    if (done - reported >= 256 * 1024)
                    {
                        progress?.Report(new DownloadProgress(done, total));
                        reported = done;
                    }
                }

                progress?.Report(new DownloadProgress(done, total));
            }
        }
    }

    public async Task<string> Sha256Async(string path, CancellationToken cancellationToken)
    {
        var stream = File.OpenRead(path);
        await using (stream.ConfigureAwait(false))
        {
            return Convert.ToHexString(await SHA256.HashDataAsync(stream, cancellationToken).ConfigureAwait(false));
        }
    }

    public async Task<ToolResult?> GhAsync(IReadOnlyList<string> args, CancellationToken cancellationToken)
    {
        if (FindOnPath("gh.exe") is not { } gh)
        {
            return null;
        }

        var start = new ProcessStartInfo(gh)
        {
            UseShellExecute = false,
            CreateNoWindow = true,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
        };
        foreach (var arg in args)
        {
            start.ArgumentList.Add(arg);
        }

        // No terminal: no prompts, colours or update notices in what Board reads.
        start.Environment["GH_PROMPT_DISABLED"] = "1";
        start.Environment["GH_NO_UPDATE_NOTIFIER"] = "1";
        start.Environment["NO_COLOR"] = "1";
        using var process = Process.Start(start) ?? throw new IOException("gh did not start.");
        var output = process.StandardOutput.ReadToEndAsync(cancellationToken);
        var error = process.StandardError.ReadToEndAsync(cancellationToken);
        await process.WaitForExitAsync(cancellationToken).ConfigureAwait(false);
        var stdout = await output.ConfigureAwait(false);
        var stderr = await error.ConfigureAwait(false);
        return new ToolResult(process.ExitCode, process.ExitCode == 0 ? stdout : stdout + "\n" + stderr);
    }

    public string? ReadBoardTrust() => ReadOrNull(Path.Combine(PackageUpdate.NewsFolder, "board-trust.json"));

    public async Task<int?> StageAsync(string path, CancellationToken cancellationToken)
    {
        // The installed binary in the admin-only folder re-checks nothing about where the file came from: Board
        // verified it above, and the elevated copy hashes what it put in the folder (ReadStagedHash).
        var start = new ProcessStartInfo(Path.Combine(PackageUpdate.NewsFolder, "news.exe"))
        {
            UseShellExecute = true,
            Verb = "runas",
            WindowStyle = ProcessWindowStyle.Hidden,
        };
        start.ArgumentList.Add("service");
        start.ArgumentList.Add("stage");
        start.ArgumentList.Add(path);
        try
        {
            using var process = Process.Start(start) ?? throw new IOException("news.exe did not start.");
            await process.WaitForExitAsync(cancellationToken).ConfigureAwait(false);
            return process.ExitCode;
        }
        catch (Win32Exception e) when (e.NativeErrorCode == ErrorCancelled)
        {
            return null;
        }
        catch (Win32Exception e)
        {
            throw new IOException("Cannot start the installed news.exe: " + e.Message, e);
        }
    }

    public string? ReadStagedHash() => ReadOrNull(Path.Combine(PackageUpdate.NewsFolder, "news.exe.new.sha256"));

    public PackageSignature ReadSignature(string path)
    {
        var (leaf, valid, status) = PackageUpdate.ReadSignature(path);
        return new PackageSignature(leaf, valid, status);
    }

    public async Task<string?> InstallBoardAsync(string path, CancellationToken cancellationToken)
    {
        try
        {
            // Windows closes Board to replace it; Restart Manager starts it again (a desktop app must ask first).
            PackageUpdate.RestartAfterUpdate();
            var result = await new PackageManager().AddPackageAsync(new Uri(path), null, DeploymentOptions.ForceTargetApplicationShutdown);
            return result.IsRegistered ? null : result.ErrorText;
        }
        catch (Exception e) when (e is COMException or UnauthorizedAccessException or ArgumentException)
        {
            return e.Message + " (0x" + e.HResult.ToString("X8", System.Globalization.CultureInfo.InvariantCulture) + ")";
        }
    }

    public void Dispose() => _http.Dispose();

    private static string? ReadOrNull(string path)
    {
        try
        {
            return File.ReadAllText(path);
        }
        catch (Exception e) when (e is FileNotFoundException or DirectoryNotFoundException)
        {
            return null;
        }
    }

    // The first gh.exe on PATH, as a terminal would run it.
    private static string? FindOnPath(string exe) =>
        (Environment.GetEnvironmentVariable("PATH") ?? "")
            .Split(';', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries)
            .Select(dir => Path.Combine(dir.Trim('"'), exe))
            .FirstOrDefault(File.Exists);
}
