using System.Diagnostics;
using System.Globalization;
using System.IO.Pipes;
using NewsBoard.Core.Desk;
using NewsBoard.Core.Hotline;
using NewsBoard.Core.Shell;

namespace NewsBoard.Windows.Tests;

#pragma warning disable CA2000 // HotlineClient owns and disposes the pipes it opens.

/// <summary>
/// End to end against <c>news-fake-bureau</c> (ADR 0019 section 7.4), which runs the real Hotline loop and checks a
/// sent <c>subject_sha</c> against the fixture's golden hash. CI's Board (Windows) job builds the fake and sets
/// <c>NEWS_FAKE_BUREAU</c> to it; without it these tests are skipped.
/// </summary>
public sealed class FakeBureauTests
{
    [Fact]
    public async Task TheDeskApprovesTheGateItShowsAndTheServiceSaysApproved()
    {
        var ct = TestContext.Current.CancellationToken;
        await using var fake = await FakeBureau.StartAsync("needs-you", ct);
        using var client = new HotlineClient(c => Connect(fake.Pipe, c));

        // No UI thread here: the guard arms on its timer's own thread.
        var context = SynchronizationContext.Current;
        SynchronizationContext.SetSynchronizationContext(null);
        using var guard = new HTierGuard(TimeProvider.System);
        SynchronizationContext.SetSynchronizationContext(context);
        var desk = new DeskViewModel(client, guard);

        await desk.RefreshAsync(ct);
        Assert.True(desk.IsLoaded, desk.InboxNote);
        Assert.True(desk.IsGateDetail, "The first load selects the oldest gate");
        Assert.False(desk.CanDecide);
        await WaitUntilAsync(() => desk.CanDecide, ct);

        // gate_sha computed by CanonicalJson from the received summary and preview: the fake's golden hash.
        await desk.ApproveAsync();
        Assert.False(desk.AnswerIsRefusal, desk.AnswerLine + desk.DecisionAnswer);
        Assert.Equal("Gate publish of r_f4v8 approved; the run is running.", desk.AnswerLine);
    }

    [Fact]
    public async Task AnApprovalBoundToAnotherSubjectIsGated()
    {
        var ct = TestContext.Current.CancellationToken;
        await using var fake = await FakeBureau.StartAsync("needs-you", ct);
        using var client = new HotlineClient(c => Connect(fake.Pipe, c));
        var wrong = new string('0', 64);
        var args = "{\"run\":\"r_f4v8\",\"gate\":\"publish\",\"round\":1,\"subject_sha\":\"" + wrong + "\"}";

        var reply = await client.RequestAsync("gate.approve", System.Text.Encoding.UTF8.GetBytes(args), ct);

        Assert.Equal("gated", reply.Error?.Code);
        Assert.Equal("subject_changed", reply.Error?.Details?.GetProperty("reason").GetString());
    }

    private static async Task<Stream> Connect(string pipe, CancellationToken ct)
    {
        var stream = new NamedPipeClientStream(".", pipe, PipeDirection.InOut, PipeOptions.Asynchronous);
        await stream.ConnectAsync(5000, ct);
        return stream;
    }

    private static async Task WaitUntilAsync(Func<bool> condition, CancellationToken ct)
    {
        var watch = Stopwatch.StartNew();
        while (!condition())
        {
            Assert.True(watch.Elapsed < TimeSpan.FromSeconds(10), "timed out");
            await Task.Delay(50, ct);
        }
    }

    /// <summary>One fake Bureau process on its own pipe; it exits when its stdin closes (<c>--exit-with-stdin</c>).</summary>
    private sealed class FakeBureau : IAsyncDisposable
    {
        private readonly Process _process;

        private FakeBureau(Process process, string pipe)
        {
            _process = process;
            Pipe = pipe;
        }

        public string Pipe { get; }

        public static async Task<FakeBureau> StartAsync(string scenario, CancellationToken ct)
        {
            var exe = Environment.GetEnvironmentVariable("NEWS_FAKE_BUREAU") ?? "";
            if (exe.Length == 0)
            {
                Assert.Skip("NEWS_FAKE_BUREAU is not set; CI's Board (Windows) job sets it to the built news-fake-bureau.exe.");
            }

            var pipe = "news-hotline-test-" + Guid.NewGuid().ToString("N", CultureInfo.InvariantCulture);
            var start = new ProcessStartInfo(exe)
            {
                RedirectStandardInput = true,
                RedirectStandardOutput = true,
                UseShellExecute = false,
            };
            foreach (var arg in (string[])["--pipe", pipe, "--scenario", scenario, "--exit-with-stdin"])
            {
                start.ArgumentList.Add(arg);
            }

            var process = Process.Start(start) ?? throw new InvalidOperationException("news-fake-bureau did not start");
            var line = await process.StandardOutput.ReadLineAsync(ct);
            Assert.StartsWith("listening ", line ?? "", StringComparison.Ordinal);
            return new FakeBureau(process, pipe);
        }

        public async ValueTask DisposeAsync()
        {
            _process.StandardInput.Close();
            using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(10));
            try
            {
                await _process.WaitForExitAsync(timeout.Token);
            }
            catch (OperationCanceledException)
            {
                _process.Kill();
            }

            _process.Dispose();
        }
    }
}
