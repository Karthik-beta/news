using System.Text;
using System.Text.Json;
using NewsBoard.Core.Hotline;
using NewsBoard.Core.Shell;

namespace NewsBoard.Core.Tests;

#pragma warning disable CA2000, CA2025 // HotlineClient owns and disposes the streams it is given.

/// <summary>
/// Frames byte for byte against the frozen contract (contracts/hotline/fixtures, #147), and the client against an
/// in-memory service.
/// </summary>
public sealed class HotlineTests
{
    [Theory]
    [InlineData("ping_request")]
    [InlineData("ping_reply")]
    public void AFrameIsALittleEndianLengthThenTheBody(string name)
    {
        using var framing = Fixture("framing.json");
        var frame = Frame(framing, name);
        var body = Encoding.UTF8.GetBytes(frame.GetProperty("body").GetString()!);
        Assert.Equal(frame.GetProperty("frame_hex").GetString(), Convert.ToHexStringLower(HotlineFrame.Encode(body)));
    }

    [Theory]
    [InlineData("ping_request")]
    [InlineData("ping_reply")]
    public async Task AFrameReadsBackToItsBody(string name)
    {
        using var framing = Fixture("framing.json");
        var frame = Frame(framing, name);
        using var stream = new MemoryStream(Convert.FromHexString(frame.GetProperty("frame_hex").GetString()!));
        var body = await HotlineFrame.ReadAsync(stream, TestContext.Current.CancellationToken);
        Assert.Equal(frame.GetProperty("body").GetString(), Encoding.UTF8.GetString(body));
    }

    [Fact]
    public async Task EveryBadFrameIsRefused()
    {
        using var framing = Fixture("framing.json");
        var bad = framing.RootElement.GetProperty("bad_frames").EnumerateArray().ToList();
        Assert.NotEmpty(bad);
        foreach (var frame in bad)
        {
            using var stream = new MemoryStream(Convert.FromHexString(frame.GetProperty("bytes_hex").GetString()!));
            await Assert.ThrowsAsync<InvalidDataException>(async () =>
                _ = HotlineReply.Parse(await HotlineFrame.ReadAsync(stream, TestContext.Current.CancellationToken), "b-ping"));
        }
    }

    [Fact]
    public void EveryServicePingReplyReadsIntoPingData()
    {
        using var ping = Fixture("service.ping.json");
        var cases = ping.RootElement.GetProperty("cases").EnumerateArray().ToList();
        Assert.NotEmpty(cases);
        foreach (var c in cases)
        {
            var sent = c.GetProperty("reply");
            var reply = HotlineReply.Parse(Encoding.UTF8.GetBytes(sent.GetRawText()), c.GetProperty("request").GetProperty("id").GetString()!);
            Assert.True(reply.Ok);
            var data = reply.Data.Deserialize(HotlineJson.Default.PingData);
            Assert.NotNull(data);
            Assert.All(new string?[] { data.Service, data.State, data.Version, data.Build, data.StartedAt, data.TimeZone, data.Text }, v => Assert.NotNull(v));

            // Written back, PingData must give the contract's data exactly: a field renamed, added or dropped fails.
            using var back = JsonDocument.Parse(JsonSerializer.SerializeToUtf8Bytes(data, HotlineJson.Default.PingData));
            Assert.True(JsonElement.DeepEquals(sent.GetProperty("envelope").GetProperty("data"), back.RootElement), c.GetProperty("name").GetString());
        }
    }

    [Fact]
    public async Task AClosedStreamIsAnEndOfStream()
    {
        using var stream = new MemoryStream(Convert.FromHexString("3400"));
        await Assert.ThrowsAsync<EndOfStreamException>(() => HotlineFrame.ReadAsync(stream, TestContext.Current.CancellationToken));
    }

    [Fact]
    public void ARequestCarriesVersionIdCommandAndArgs()
    {
        var body = HotlineFrame.Request("b-ping", "service.ping", "{}"u8);
        using var sent = JsonDocument.Parse(body);
        using var framing = Fixture("framing.json");
        Assert.True(JsonElement.DeepEquals(Frame(framing, "ping_request").GetProperty("json"), sent.RootElement));
        Assert.Throws<ArgumentException>(() => HotlineFrame.Request("b-1", "status", "[]"u8));
    }

    [Fact]
    public async Task TheClientSendsOneFrameAndReadsItsReply()
    {
        var reply = "{\"v\":1,\"id\":\"b-1\",\"envelope\":{\"ok\":true,\"data\":{\"n\":1},\"warnings\":[],\"truncated\":false}}"u8.ToArray();
        var service = new ScriptedStream(HotlineFrame.Encode(reply));
        using var client = new HotlineClient(_ => Task.FromResult<Stream>(service));

        var answer = await client.RequestAsync("status", "{}"u8.ToArray(), TestContext.Current.CancellationToken);

        Assert.True(answer.Ok);
        Assert.Equal(1, answer.Data.GetProperty("n").GetInt32());
        Assert.Equal(reply, answer.Body.ToArray());
        using var sent = new MemoryStream(service.Written.ToArray());
        using var request = JsonDocument.Parse(await HotlineFrame.ReadAsync(sent, TestContext.Current.CancellationToken));
        Assert.Equal("b-1", request.RootElement.GetProperty("id").GetString());
        Assert.Equal("status", request.RootElement.GetProperty("cmd").GetString());
    }

    [Fact]
    public async Task AnErrorEnvelopeKeepsItsCodeAndRefusal()
    {
        var reply = "{\"v\":1,\"id\":\"b-1\",\"envelope\":{\"ok\":false,\"error\":{\"code\":\"gated\",\"message\":\"m\",\"retryable\":false,\"details\":{\"refusal\":\"not_board\"},\"text\":\"Only Board can do that\"}}}"u8.ToArray();
        using var client = new HotlineClient(_ => Task.FromResult<Stream>(new ScriptedStream(HotlineFrame.Encode(reply))));

        var answer = await client.RequestAsync("run.start", "{}"u8.ToArray(), TestContext.Current.CancellationToken);

        Assert.False(answer.Ok);
        Assert.Equal("gated", answer.Error!.Code);
        Assert.Equal("Only Board can do that", answer.Error.Text);
        Assert.Equal("not_board", answer.Error.Details!.Value.GetProperty("refusal").GetString());
    }

    [Fact]
    public async Task AReplyToAnotherRequestIsRefusedAndTheConnectionDropped()
    {
        var connects = 0;
        var reply = "{\"v\":1,\"id\":\"b-9\",\"envelope\":{\"ok\":true,\"data\":{},\"warnings\":[],\"truncated\":false}}"u8.ToArray();
        using var client = new HotlineClient(_ =>
        {
            connects++;
            return Task.FromResult<Stream>(new ScriptedStream(HotlineFrame.Encode(reply)));
        });

        await Assert.ThrowsAsync<InvalidDataException>(() => client.RequestAsync("status", "{}"u8.ToArray(), TestContext.Current.CancellationToken));
        await Assert.ThrowsAsync<InvalidDataException>(() => client.RequestAsync("status", "{}"u8.ToArray(), TestContext.Current.CancellationToken));
        Assert.Equal(2, connects);
    }

    [Fact]
    public async Task TheSelfTestFixtureShowsTheServiceUp()
    {
        using var shell = new ShellViewModel(new BuiltInFixture(), TimeProvider.System);
        await shell.RefreshAsync(TestContext.Current.CancellationToken);
        Assert.Equal("Service up", shell.StatusWords);
        Assert.True(shell.IsServiceUp);
        Assert.False(shell.IsBannerOpen);
        Assert.Equal("IST", NewsFormat.ZoneLabel(shell.Zone));
        Assert.True(shell.Desk.IsLoaded);
        Assert.NotEmpty(shell.Desk.Rows);
    }

    // --self-test shows every screen from BuiltInFixture: each first load must find its reads there, with rows to draw.
    [Fact]
    public async Task TheSelfTestFixtureAnswersEveryScreensReads()
    {
        var ct = TestContext.Current.CancellationToken;
        var fixture = new BuiltInFixture();
        using var shell = new ShellViewModel(fixture, TimeProvider.System);
        var runs = new RunsViewModel(fixture, shell.Guard, TimeProvider.System, () => shell.Zone, [], [], [], []);
        await shell.RefreshAsync(ct);
        await runs.RefreshAsync(ct);
        await shell.Credentials.RefreshAsync(ct);
        await shell.Sources.LoadAsync(ct);
        await shell.Usage.LoadAsync(ct);
        await shell.StartRun.LoadAsync(ct);
        await shell.Labelling.LoadAsync(ct);
        await shell.Settings.LoadAsync(ct);
        await shell.HomeVersions.LoadAsync(ct);
        await shell.Docker.LoadAsync(ct);

        Assert.Empty(fixture.Refused);
        Assert.NotEmpty(runs.Runs);
        Assert.NotEmpty(shell.Credentials.Rows);
        Assert.NotEmpty(shell.Sources.Rows);
        Assert.NotEmpty(shell.Usage.Bars);
        Assert.NotEmpty(shell.StartRun.Rows);
        Assert.NotEmpty(shell.Docker.Rows);
        Assert.NotEmpty(shell.HomeVersions.Rows);
        Assert.True(shell.Features.Has("home.list", "sources.probe"));
    }

    [Fact]
    public async Task AnUnreachableServiceOpensTheBanner()
    {
        using var client = new HotlineClient(_ => throw new IOException("Board did not trust the Hotline: test."));
        using var shell = new ShellViewModel(client, TimeProvider.System);
        await shell.RefreshAsync(TestContext.Current.CancellationToken);
        Assert.Equal("Service not reachable", shell.StatusWords);
        Assert.False(shell.IsServiceUp);
        Assert.True(shell.IsBannerOpen);
        Assert.Contains("did not trust", shell.BannerMessage, StringComparison.Ordinal);
    }

    [Fact]
    public async Task ASecretGoesOnItsOwnConnectionAndClosesIt()
    {
        // ADR 0019 6.3: credential.set opens a fresh connection, sends one request and closes.
        var streams = new List<ScriptedStream>();
        using var client = new HotlineClient(_ =>
        {
            var id = "b-" + (streams.Count + 1).ToString(System.Globalization.CultureInfo.InvariantCulture);
            var stream = new ScriptedStream(HotlineFrame.Encode(Encoding.UTF8.GetBytes("{\"v\":1,\"id\":\"" + id + "\",\"envelope\":{\"ok\":true,\"data\":{},\"warnings\":[],\"truncated\":false}}")));
            streams.Add(stream);
            return Task.FromResult<Stream>(stream);
        });

        await client.RequestAsync("credential.list", "{}"u8.ToArray(), TestContext.Current.CancellationToken);
        await client.RequestAsync("credential.set", "{\"name\":\"fred-api-key\",\"value\":\"sentinel-not-a-real-key\"}"u8.ToArray(), TestContext.Current.CancellationToken);
        Assert.Equal(2, streams.Count);
        Assert.False(streams[0].CanRead, "the earlier connection is closed before the secret goes");
        Assert.False(streams[1].CanRead, "the secret's connection is closed after its reply");

        await client.RequestAsync("credential.list", "{}"u8.ToArray(), TestContext.Current.CancellationToken);
        Assert.Equal(3, streams.Count);
    }

    [Fact]
    public async Task TheRequestBufferIsZeroedAfterTheSend()
    {
        var reply = "{\"v\":1,\"id\":\"b-1\",\"envelope\":{\"ok\":true,\"data\":{},\"warnings\":[],\"truncated\":false}}"u8.ToArray();
        var service = new KeepingStream(HotlineFrame.Encode(reply));
        using var client = new HotlineClient(_ => Task.FromResult<Stream>(service));

        await client.RequestAsync("credential.set", "{\"name\":\"fred-api-key\",\"value\":\"sentinel-not-a-real-key\"}"u8.ToArray(), TestContext.Current.CancellationToken);

        Assert.True(service.Kept.Length > 4);
        Assert.True(service.Kept.Span.IndexOfAnyExcept((byte)0) < 0, "the frame the stream was given is zeroed after the send");
    }

    private static JsonDocument Fixture(string name) =>
        JsonDocument.Parse(File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "hotline", name)));

    private static JsonElement Frame(JsonDocument framing, string name) =>
        framing.RootElement.GetProperty("frames").EnumerateArray().Single(f => f.GetProperty("name").GetString() == name);

    /// <summary>Reads back a scripted reply and keeps the caller's own buffer (no copy), to see it zeroed afterwards.</summary>
    private sealed class KeepingStream(byte[] replies) : MemoryStream(replies)
    {
        public ReadOnlyMemory<byte> Kept { get; private set; }

        public override ValueTask WriteAsync(ReadOnlyMemory<byte> buffer, CancellationToken cancellationToken = default)
        {
            Kept = buffer;
            return ValueTask.CompletedTask;
        }
    }

    /// <summary>Reads back a scripted reply and records what was written.</summary>
    private sealed class ScriptedStream(byte[] replies) : MemoryStream(replies)
    {
        public MemoryStream Written { get; } = new();

        public override void Write(byte[] buffer, int offset, int count) => Written.Write(buffer, offset, count);

        public override Task WriteAsync(byte[] buffer, int offset, int count, CancellationToken cancellationToken) =>
            Written.WriteAsync(buffer, offset, count, cancellationToken);

        public override ValueTask WriteAsync(ReadOnlyMemory<byte> buffer, CancellationToken cancellationToken = default) =>
            Written.WriteAsync(buffer, cancellationToken);

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                Written.Dispose();
            }

            base.Dispose(disposing);
        }
    }
}
