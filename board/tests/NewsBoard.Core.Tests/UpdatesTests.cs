using System.Text;
using System.Text.Json;
using NewsBoard.Core.Hotline;
using NewsBoard.Core.Shell;
using NewsBoard.Core.Updates;

namespace NewsBoard.Core.Tests;

#pragma warning disable CA2000 // Each guard is disposed by its using declaration; the analyzer cannot see through the helper.

/// <summary>Settings, Updates: the channel checks scripts/update-bureau.ps1 makes, and the update flows.</summary>
public sealed class UpdatesTests
{
    private const string OldCommit = "8631d29";
    private const string NewCommit = "4b1c9e27d0a6f3b8e5c2a9d4f7e0b3c6a1d8e5f2";
    private const string BoardCommit = "9f3e1a7c5b2d4e6f8a0c1b3d5e7f9a2c4b6d8e0f";
    private static readonly string ExeSha = new('e', 64);
    private static readonly string MsixSha = new('b', 64);
    private static readonly string Pin = new('c', 64);

    [Fact]
    public void BoardReleasesAppInstallerFileNamesItsPackage()
    {
        var release = UpdateChannel.ParseAppInstaller(CannedUpdateHost.AppInstaller("1.0.14.0"));
        Assert.Equal(new Version(1, 0, 14, 0), release.Version);
        Assert.Equal("board-v1.0.14.0", release.Tag);
        Assert.Equal("NewsBoard_1.0.14.0_x64.msix", release.Msix);
        Assert.Equal("https://github.com/Karthik-beta/news/releases/download/board-v1.0.14.0/NewsBoard_1.0.14.0_x64.msix", release.MsixUri.AbsoluteUri);
    }

    [Theory]
    [InlineData("appinstaller/2021", "appinstaller/2017", "is not an App Installer file")]
    [InlineData("board-channel/NewsBoard.appinstaller\">", "elsewhere/NewsBoard.appinstaller\">", "updates from")]
    [InlineData("<ForceUpdateFromAnyVersion>false", "<ForceUpdateFromAnyVersion>true", "forces a downgrade")]
    [InlineData("Version=\"1.0.14.0\" ProcessorArchitecture", "Version=\"2.0.14.0\" ProcessorArchitecture", "names version")]
    [InlineData("CN=News Board Signing", "CN=Someone Else", "names News.Board by CN=Someone Else")]
    [InlineData("download/board-v1.0.14.0/", "download/board-v1.0.13.0/", "downloads from")]
    [InlineData("  <UpdateSettings>", "  <OptionalPackages />\n  <UpdateSettings>", "is not one main package")]
    [InlineData("<?xml version=\"1.0\" encoding=\"utf-8\"?>", "<!DOCTYPE AppInstaller [<!ENTITY x \"y\">]>", "is not XML")]
    public void AnythingElseOnBoardChannelIsRefused(string from, string to, string why)
    {
        var xml = CannedUpdateHost.AppInstaller("1.0.14.0").Replace(from, to, StringComparison.Ordinal);
        var e = Assert.Throws<InvalidDataException>(() => UpdateChannel.ParseAppInstaller(xml));
        Assert.Contains(why, e.Message, StringComparison.Ordinal);
        Assert.StartsWith("Refused: board-channel's NewsBoard.appinstaller ", e.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void BureauJsonNamesACommitAndAHash()
    {
        var release = UpdateChannel.ParseBureau(Bureau(NewCommit, ExeSha));
        Assert.Equal(NewCommit, release.Commit);
        Assert.Equal(ExeSha, release.Sha256);
        Assert.Equal(new DateTimeOffset(2026, 12, 2, 8, 20, 0, TimeSpan.Zero), release.BuiltAt);

        Assert.Throws<InvalidDataException>(() => UpdateChannel.ParseBureau(Bureau("abc", ExeSha)));
        Assert.Throws<InvalidDataException>(() => UpdateChannel.ParseBureau(Bureau(NewCommit, "zz")));
        Assert.Throws<InvalidDataException>(() => UpdateChannel.ParseBureau("{}"u8));
        Assert.Throws<InvalidDataException>(() => UpdateChannel.ParseBureau("not json"u8));
    }

    [Fact]
    public void ThePinFileMustBeTheBoardFamilysWithValidSigners()
    {
        Assert.Equal(new[] { Pin, Pin.ToUpperInvariant() }, UpdateChannel.ParsePins(Trust(Pin, Pin.ToUpperInvariant())));
        Assert.Contains("is for 'Other_123'", Assert.Throws<InvalidDataException>(() => UpdateChannel.ParsePins(Trust(Pin).Replace(UpdateChannel.BoardFamily, "Other_123", StringComparison.Ordinal))).Message, StringComparison.Ordinal);
        Assert.Contains("no valid signer list", Assert.Throws<InvalidDataException>(() => UpdateChannel.ParsePins(Trust())).Message, StringComparison.Ordinal);
        Assert.Contains("no valid signer list", Assert.Throws<InvalidDataException>(() => UpdateChannel.ParsePins(Trust(Pin, "abc"))).Message, StringComparison.Ordinal);
        Assert.Throws<InvalidDataException>(() => UpdateChannel.ParsePins("{"));
    }

    [Fact]
    public void TheNewestBoardTagIsComparedAsAVersion()
    {
        const string List = "[{\"tagName\":\"board-v1.0.9.0\"},{\"tagName\":\"board-channel\"},{\"tagName\":\"board-v1.0.10.0\"},{\"tagName\":\"v2\"}]";
        Assert.Equal("board-v1.0.10.0", UpdateChannel.LatestBoardTag(List));
        Assert.Null(UpdateChannel.LatestBoardTag("[{\"tagName\":\"board-channel\"}]"));
    }

    [Theory]
    [InlineData("0.1.0+" + NewCommit, NewCommit)]
    [InlineData("0.0.1+8631d29", "8631d29")]
    [InlineData("0.1.0+dev", null)]
    [InlineData("0.0.1+self-test", null)]
    [InlineData("0.1.0", null)]
    public void TheServicesCommitComesFromItsBuild(string build, string? commit) =>
        Assert.Equal(commit, UpdateChannel.CommitOf(build));

    [Fact]
    public void CommitsAndHashesCompareWithoutCase()
    {
        Assert.True(UpdateChannel.IsCurrent("4B1C9E2", NewCommit));
        Assert.False(UpdateChannel.IsCurrent(OldCommit, NewCommit));
        Assert.False(UpdateChannel.IsCurrent(null, NewCommit));
        Assert.True(UpdateChannel.SameHash(ExeSha.ToUpperInvariant() + "\n", ExeSha));
        Assert.False(UpdateChannel.SameHash(ExeSha, MsixSha));
        Assert.False(UpdateChannel.SameHash(null, ExeSha));
        Assert.False(UpdateChannel.SameHash("", ""));
    }

    [Fact]
    public void TheAttestationPolicyIsTheScripts() =>
        Assert.Equal(
            "attestation verify f.exe --bundle f.jsonl --repo Karthik-beta/news --signer-workflow Karthik-beta/news/.github/workflows/release-exe.yml "
            + "--source-ref refs/heads/main --source-digest " + NewCommit + " --deny-self-hosted-runners",
            string.Join(" ", UpdateChannel.AttestationArgs("f.exe", "f.jsonl", UpdateChannel.ServiceWorkflow, NewCommit)));

    [Fact]
    public void ThePackageMustBeSignedByAPinnedKeyThatWindowsCallsValid()
    {
        Assert.Null(UpdateChannel.SignerRefusal(new PackageSignature(Pin.ToUpperInvariant(), true, "Valid"), [Pin]));
        Assert.Equal("Refused: the package is not signed.", UpdateChannel.SignerRefusal(new PackageSignature(null, false, "not signed"), [Pin]));
        Assert.Contains("which the service has not pinned", UpdateChannel.SignerRefusal(new PackageSignature(MsixSha, true, "Valid"), [Pin]), StringComparison.Ordinal);
        Assert.Equal(
            "Refused: Windows reports the package's signature as a bad digest (the file changed after signing).",
            UpdateChannel.SignerRefusal(new PackageSignature(Pin, false, "a bad digest (the file changed after signing)"), [Pin]));
    }

    [Fact]
    public async Task ACheckSaysWhatIsInstalledAndWhatIsNewer()
    {
        var (vm, _, _) = Make(new FakeHost(), new Service());
        await vm.CheckAsync(TestContext.Current.CancellationToken);

        Assert.Equal("Installed: version 1.0.12.0", vm.BoardInstalled);
        Assert.Equal("Latest: version 1.0.14.0, newer than this one", vm.BoardLatest);
        Assert.Equal("Installed: version 0.1.0, commit 8631d29", vm.ServiceInstalled);
        Assert.Equal("Latest: commit 4b1c9e2, built 13:50, not the one installed", vm.ServiceLatest);
        Assert.Equal("Checked 14:05 IST.", vm.CheckedLine);
        Assert.True(vm.IsBoardNewer && vm.IsServiceNewer);
        Assert.Equal("Updates are ready for Board and the service: Settings, Updates.", vm.DeskLine);
    }

    [Theory]
    [InlineData("current", false, false, "")]
    [InlineData("available", true, true, "Updates are ready for Board and the service: Settings, Updates.")]
    [InlineData("failed", false, false, "")]
    public async Task TheCannedStatesTheScreenshotsShow(string state, bool board, bool service, string desk)
    {
        var (vm, _, _) = Make(new CannedUpdateHost(state), new Service());
        await vm.CheckAsync(TestContext.Current.CancellationToken);
        Assert.Equal(board, vm.IsBoardNewer);
        Assert.Equal(service, vm.IsServiceNewer);
        Assert.Equal(desk, vm.DeskLine);
        if (state == "failed")
        {
            Assert.Equal("Latest: not known. No such host is known. (github.com:443)", vm.BoardLatest);
            Assert.StartsWith("Latest: not known.", vm.ServiceLatest, StringComparison.Ordinal);
        }
    }

    [Fact]
    public async Task AServiceWithoutACommitIdIsOfferedTheChannelsBuildAndAnUnreachableOneIsNot()
    {
        var service = new Service { Build = "0.1.0+dev" };
        var (vm, _, _) = Make(new FakeHost(), service);
        await vm.CheckAsync(TestContext.Current.CancellationToken);
        Assert.Equal("Installed: version 0.1.0, built without a commit id (0.1.0+dev)", vm.ServiceInstalled);
        Assert.True(vm.IsServiceNewer);

        service.Down = true;
        await vm.CheckAsync(TestContext.Current.CancellationToken);
        Assert.StartsWith("Installed: not known. The service is not reachable", vm.ServiceInstalled, StringComparison.Ordinal);
        Assert.False(vm.IsServiceNewer);
        Assert.False(vm.CanUpdateService);
    }

    [Fact]
    public async Task UpdateTheServiceVerifiesStagesSendsOnceAndWaitsForTheNewBuild()
    {
        var host = new FakeHost();
        var service = new Service();
        var (vm, time, guard) = Make(host, service);
        var restarting = false;
        vm.ServiceRestarting = () => restarting = true;
        await vm.CheckAsync(TestContext.Current.CancellationToken);
        time.Advance(HTierGuard.Hold);
        Assert.True(vm.CanUpdateService);

        await vm.UpdateServiceAsync();

        Assert.Equal("", vm.Refusal);
        Assert.Equal("The service now runs commit 4b1c9e2.", vm.Answer);
        Assert.True(restarting);
        Assert.Equal(
            "download news.exe,sha256 news.exe,download news.exe.intoto.jsonl,gh attestation,stage news.exe",
            string.Join(",", host.Calls));
        Assert.Contains("--signer-workflow Karthik-beta/news/.github/workflows/release-exe.yml", host.Attested, StringComparison.Ordinal);
        Assert.Contains("--source-digest " + NewCommit, host.Attested, StringComparison.Ordinal);
        Assert.Equal(1, service.Sent.Count(c => c == "service.update"));
        Assert.Equal("Latest: commit 4b1c9e2, built 13:50, the one installed", vm.ServiceLatest);
        Assert.False(vm.IsServiceNewer);
        Assert.False(guard.IsArmed);
        Assert.Equal("", vm.Step);
    }

    [Fact]
    public async Task ABuildTheScriptAlreadyStagedIsNotStagedAgain()
    {
        var host = new FakeHost { Staged = ExeSha.ToUpperInvariant() + "\n" };
        var service = new Service();
        var (vm, time, _) = Make(host, service);
        await vm.CheckAsync(TestContext.Current.CancellationToken);
        time.Advance(HTierGuard.Hold);

        await vm.UpdateServiceAsync();

        Assert.DoesNotContain("stage news.exe", host.Calls);
        Assert.Equal(1, service.Sent.Count(c => c == "service.update"));
    }

    [Theory]
    [InlineData("hash", "Refused: the downloaded news.exe has SHA-256")]
    [InlineData("attestation", "Refused: the build-provenance attestation did not verify (X509: certificate chain did not verify).")]
    [InlineData("no-gh", "Board needs the GitHub CLI")]
    [InlineData("declined", "You declined the administrator prompt, so nothing was staged or sent to the service.")]
    [InlineData("stage-failed", "The elevated stage ended with code 1.")]
    [InlineData("staged-other", "Refused: the staged copy (" + "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd) is not the verified build")]
    [InlineData("not-installed", "The Bureau service is not installed yet")]
    public async Task EveryRefusalSendsNothingToTheService(string fault, string words)
    {
        var host = new FakeHost();
        switch (fault)
        {
            case "hash": host.ExeHash = MsixSha; break;
            case "attestation": host.Attest = new ToolResult(1, "Error: verifying\nX509: certificate chain did not verify"); break;
            case "no-gh": host.GhMissing = true; break;
            case "declined": host.StageExit = null; break;
            case "stage-failed": host.StageExit = 1; break;
            case "staged-other": host.StageWrites = new string('d', 64); break;
            case "not-installed": host.IsServiceInstalled = false; break;
            default: throw new ArgumentOutOfRangeException(nameof(fault));
        }

        var service = new Service();
        var (vm, time, _) = Make(host, service);
        await vm.CheckAsync(TestContext.Current.CancellationToken);
        time.Advance(HTierGuard.Hold);

        await vm.UpdateServiceAsync();

        Assert.Contains(words, vm.Refusal, StringComparison.Ordinal);
        Assert.DoesNotContain("service.update", service.Sent);
        Assert.Equal("", vm.Answer);
        Assert.True(vm.CanCheck);
    }

    [Fact]
    public async Task NothingCanBePressedWhileAnUpdateRuns()
    {
        var hold = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var host = new FakeHost { HoldDownload = hold };
        var (vm, time, _) = Make(host, new Service());
        await vm.CheckAsync(TestContext.Current.CancellationToken);
        time.Advance(HTierGuard.Hold);

        var update = vm.UpdateServiceAsync();
        time.Advance(HTierGuard.Hold);
        Assert.False(vm.CanUpdateService);
        Assert.False(vm.CanUpdateBoard);
        Assert.False(vm.CanCheck);
        Assert.Equal("Downloading news.exe.", vm.Step);
        // A second press while it runs does nothing.
        await vm.UpdateServiceAsync();

        hold.SetResult();
        await update;
        Assert.Equal(1, host.Calls.Count(c => c == "download news.exe"));
    }

    [Fact]
    public async Task UpdateBoardChecksTheReleaseHashProvenanceAndPinThenInstalls()
    {
        var host = new FakeHost();
        var (vm, time, _) = Make(host, new Service());
        await vm.CheckAsync(TestContext.Current.CancellationToken);
        time.Advance(HTierGuard.Hold);
        Assert.True(vm.CanUpdateBoard);

        await vm.UpdateBoardAsync();

        Assert.Equal("", vm.Refusal);
        Assert.Equal(
            "gh release,download NewsBoard_1.0.14.0_x64.msix,fetch .sha256,sha256 NewsBoard_1.0.14.0_x64.msix,gh api,"
            + "download NewsBoard_1.0.14.0_x64.msix.intoto.jsonl,gh attestation,signature,install NewsBoard_1.0.14.0_x64.msix",
            string.Join(",", host.Calls));
        Assert.Contains("--signer-workflow Karthik-beta/news/.github/workflows/board-release.yml", host.Attested, StringComparison.Ordinal);
        Assert.Contains("--source-digest " + BoardCommit, host.Attested, StringComparison.Ordinal);
        Assert.Equal("Board 1.0.14.0 is installed. Close Board and open it again to use it.", vm.Answer);
    }

    [Theory]
    [InlineData("no-pin", "Refused: the service has no Board signing pin yet")]
    [InlineData("stale-channel", "Refused: board-channel names board-v1.0.14.0, but the newest release is board-v1.0.15.0.")]
    [InlineData("hash", "Refused: NewsBoard_1.0.14.0_x64.msix has SHA-256")]
    [InlineData("unpinned", "which the service has not pinned")]
    [InlineData("invalid", "Refused: Windows reports the package's signature as signed by an untrusted root.")]
    [InlineData("windows", "Windows did not install Board 1.0.14.0: Deployment failed (0x80073CF3)")]
    public async Task UpdateBoardRefusesAndInstallsNothing(string fault, string words)
    {
        var host = new FakeHost();
        switch (fault)
        {
            case "no-pin": host.TrustText = null; break;
            case "stale-channel": host.Releases = "[{\"tagName\":\"board-v1.0.15.0\"},{\"tagName\":\"board-v1.0.14.0\"}]"; break;
            case "hash": host.MsixHash = ExeSha; break;
            case "unpinned": host.Signature = new PackageSignature(MsixSha, true, "Valid"); break;
            case "invalid": host.Signature = new PackageSignature(Pin, false, "signed by an untrusted root"); break;
            case "windows": host.InstallRefusal = "Deployment failed (0x80073CF3)"; break;
            default: throw new ArgumentOutOfRangeException(nameof(fault));
        }

        var (vm, time, _) = Make(host, new Service());
        await vm.CheckAsync(TestContext.Current.CancellationToken);
        time.Advance(HTierGuard.Hold);

        await vm.UpdateBoardAsync();

        Assert.Contains(words, vm.Refusal, StringComparison.Ordinal);
        Assert.Equal(fault == "windows", host.Calls.Any(c => c.StartsWith("install", StringComparison.Ordinal)));
    }

    [Fact]
    public async Task ADevelopmentBoardCannotUpdateItself()
    {
        var (vm, time, _) = Make(new FakeHost { BoardVersion = null }, new Service());
        await vm.CheckAsync(TestContext.Current.CancellationToken);
        time.Advance(HTierGuard.Hold);
        Assert.StartsWith("Installed: none.", vm.BoardInstalled, StringComparison.Ordinal);
        Assert.Equal("Latest: version 1.0.14.0", vm.BoardLatest);
        Assert.False(vm.CanUpdateBoard);
        Assert.Equal("A new service build is ready: Settings, Updates.", vm.DeskLine);
    }

    [Fact]
    public async Task TheShellCallsADroppedPipeARestartWhileTheUpdateSwapsTheBuild()
    {
        var service = new Service();
        var time = new ManualTime();
        using var shell = new ShellViewModel(new FakeHotline(service), time, new FakeHost());
        service.Down = true;
        await shell.RefreshAsync(TestContext.Current.CancellationToken);
        Assert.Equal("Service not reachable", shell.StatusWords);

        shell.Updates.ServiceRestarting!();
        await shell.RefreshAsync(TestContext.Current.CancellationToken);
        Assert.Equal("Service restarting", shell.StatusWords);
        Assert.Equal("The service is restarting with its update", shell.BannerTitle);

        time.Advance(TimeSpan.FromMinutes(11));
        await shell.RefreshAsync(TestContext.Current.CancellationToken);
        Assert.Equal("Service not reachable", shell.StatusWords);
    }

    [Fact]
    public async Task TheDeskShowsTheLineFromTheShellsCheck()
    {
        var time = new ManualTime();
        using var shell = new ShellViewModel(new FakeHotline(new Service()), time, new CannedUpdateHost("available"));
        await shell.Updates.CheckAsync(TestContext.Current.CancellationToken);
        Assert.Equal("Updates are ready for Board and the service: Settings, Updates.", shell.Desk.UpdateLine);
    }

    private static (UpdatesViewModel Vm, ManualTime Time, HTierGuard Guard) Make(IUpdateHost host, Service service)
    {
        var time = new ManualTime();
        var guard = Armable(time);
        var vm = new UpdatesViewModel(new FakeHotline(service), host, guard, time, () => NewsFormat.Zone("Asia/Kolkata")) { PollEvery = TimeSpan.Zero };
        return (vm, time, guard);
    }

    private static HTierGuard Armable(ManualTime time)
    {
        // Without a UI context the guard arms on the timer's own call, so the test can see it at once.
        var context = SynchronizationContext.Current;
        SynchronizationContext.SetSynchronizationContext(null);
        try
        {
            return new HTierGuard(time);
        }
        finally
        {
            SynchronizationContext.SetSynchronizationContext(context);
        }
    }

    private static byte[] Bureau(string commit, string sha) =>
        Encoding.UTF8.GetBytes("{\"commit\":\"" + commit + "\",\"sha256\":\"" + sha + "\",\"built_at\":\"2026-12-02T08:20:00Z\"}");

    private static string Trust(params string[] signers) =>
        "{\"family\":\"" + UpdateChannel.BoardFamily + "\",\"signers_sha256\":[" + string.Join(",", signers.Select(s => "\"" + s + "\"")) + "]}";

    /// <summary>A Bureau whose build moves to the new commit once service.update has been answered.</summary>
    private sealed class Service
    {
        public string Build { get; set; } = "0.1.0+" + OldCommit;

        public bool Down { get; set; }

        public List<string> Sent { get; } = [];

        public HotlineReply Answer(string command)
        {
            Sent.Add(command);
            if (Down)
            {
                throw new IOException("The pipe is being closed.");
            }

            return command switch
            {
                "service.ping" => Raw("{\"service\":\"bureau\",\"state\":\"up\",\"reason\":null,\"version\":\"0.1.0\",\"build\":\"" + Build
                    + "\",\"protocol\":1,\"pid\":4812,\"started_at\":\"2026-12-02T08:00:00Z\",\"settings_version\":7,\"time_zone\":\"Asia/Kolkata\",\"text\":\"Bureau service up\"}"),
                "service.update" => Update(),
                _ => throw new InvalidOperationException(command),
            };
        }

        private HotlineReply Update()
        {
            Build = "0.1.0+" + NewCommit;
            using var fixture = JsonDocument.Parse(File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "hotline", "service.update.json")));
            var c = fixture.RootElement.GetProperty("cases").EnumerateArray().Single(x => x.GetProperty("name").GetString() == "restarting");
            return HotlineReply.Parse(Encoding.UTF8.GetBytes(c.GetProperty("reply").GetRawText()), c.GetProperty("request").GetProperty("id").GetString()!);
        }

        private static HotlineReply Raw(string data) =>
            HotlineReply.Parse(Encoding.UTF8.GetBytes("{\"v\":1,\"id\":\"b-1\",\"envelope\":{\"ok\":true,\"data\":" + data + ",\"warnings\":[],\"truncated\":false}}"), "b-1");
    }

    private sealed class FakeHotline(Service service) : IHotline
    {
        public Task<HotlineReply> RequestAsync(string command, ReadOnlyMemory<byte> args, CancellationToken cancellationToken = default) =>
            Task.FromResult(service.Answer(command));
    }

    /// <summary>The laptop as the update sees it, with every answer settable and every call recorded.</summary>
    private sealed class FakeHost : IUpdateHost
    {
        public Version? BoardVersion { get; set; } = new(1, 0, 12, 0);

        public bool IsServiceInstalled { get; set; } = true;

        public List<string> Calls { get; } = [];

        public string Attested { get; private set; } = "";

        public string ExeHash { get; set; } = ExeSha;

        public string MsixHash { get; set; } = MsixSha;

        public ToolResult Attest { get; set; } = new(0, "Verification succeeded!");

        public string Releases { get; set; } = "[{\"tagName\":\"board-v1.0.14.0\"},{\"tagName\":\"board-channel\"}]";

        public bool GhMissing { get; set; }

        public string? Staged { get; set; }

        public int? StageExit { get; set; } = 0;

        public string? StageWrites { get; set; } = ExeSha;

        public string? TrustText { get; set; } = Trust(Pin);

        public PackageSignature Signature { get; set; } = new(Pin.ToUpperInvariant(), true, "Valid");

        public string? InstallRefusal { get; set; }

        public TaskCompletionSource? HoldDownload { get; set; }

        public Task<byte[]> FetchAsync(Uri uri, CancellationToken cancellationToken)
        {
            if (uri == UpdateChannel.BoardChannel)
            {
                return Task.FromResult(Encoding.UTF8.GetBytes(CannedUpdateHost.AppInstaller("1.0.14.0")));
            }

            if (uri == UpdateChannel.BureauManifest)
            {
                return Task.FromResult(Bureau(NewCommit, ExeSha));
            }

            Calls.Add("fetch " + Path.GetExtension(uri.AbsolutePath));
            return Task.FromResult(Encoding.UTF8.GetBytes(MsixSha + "\n"));
        }

        public string NewFolder(string name) => Path.Combine("updates", name);

        public async Task DownloadAsync(Uri uri, string path, IProgress<DownloadProgress>? progress, CancellationToken cancellationToken)
        {
            Calls.Add("download " + Path.GetFileName(path));
            if (HoldDownload is { } hold)
            {
                HoldDownload = null;
                await hold.Task;
            }
        }

        public Task<string> Sha256Async(string path, CancellationToken cancellationToken)
        {
            Calls.Add("sha256 " + Path.GetFileName(path));
            return Task.FromResult(path.EndsWith(".msix", StringComparison.Ordinal) ? MsixHash : ExeHash);
        }

        public Task<ToolResult?> GhAsync(IReadOnlyList<string> args, CancellationToken cancellationToken)
        {
            if (GhMissing)
            {
                return Task.FromResult<ToolResult?>(null);
            }

            Calls.Add("gh " + args[0]);
            switch (args[0])
            {
                case "attestation":
                    Attested = string.Join(" ", args);
                    return Task.FromResult<ToolResult?>(Attest);
                case "release":
                    return Task.FromResult<ToolResult?>(new ToolResult(0, Releases));
                default:
                    return Task.FromResult<ToolResult?>(new ToolResult(0, BoardCommit + "\n"));
            }
        }

        public string? ReadBoardTrust() => TrustText;

        public Task<int?> StageAsync(string path, CancellationToken cancellationToken)
        {
            Calls.Add("stage " + Path.GetFileName(path));
            if (StageExit == 0)
            {
                Staged = StageWrites;
            }

            return Task.FromResult(StageExit);
        }

        public string? ReadStagedHash() => Staged;

        public PackageSignature ReadSignature(string path)
        {
            Calls.Add("signature");
            return Signature;
        }

        public Task<string?> InstallBoardAsync(string path, CancellationToken cancellationToken)
        {
            Calls.Add("install " + Path.GetFileName(path));
            return Task.FromResult(InstallRefusal);
        }
    }

    /// <summary>A clock tests move by hand.</summary>
    private sealed class ManualTime : TimeProvider
    {
        private readonly List<ManualTimer> _timers = [];
        private DateTimeOffset _now = new(2026, 12, 2, 8, 35, 0, TimeSpan.Zero);

        public override DateTimeOffset GetUtcNow() => _now;

        public override ITimer CreateTimer(TimerCallback callback, object? state, TimeSpan dueTime, TimeSpan period)
        {
            var timer = new ManualTimer(this, callback, state);
            timer.Change(dueTime, period);
            _timers.Add(timer);
            return timer;
        }

        public void Advance(TimeSpan by)
        {
            _now += by;
            foreach (var timer in _timers.Where(t => t.Due <= _now).ToList())
            {
                timer.Fire();
            }
        }

        private sealed class ManualTimer(ManualTime time, TimerCallback callback, object? state) : ITimer
        {
            public DateTimeOffset Due { get; private set; } = DateTimeOffset.MaxValue;

            public bool Change(TimeSpan dueTime, TimeSpan period)
            {
                Due = dueTime == Timeout.InfiniteTimeSpan ? DateTimeOffset.MaxValue : time._now + dueTime;
                return true;
            }

            public void Fire()
            {
                Due = DateTimeOffset.MaxValue;
                callback(state);
            }

            public void Dispose() => Due = DateTimeOffset.MaxValue;

            public ValueTask DisposeAsync()
            {
                Dispose();
                return ValueTask.CompletedTask;
            }
        }
    }
}
