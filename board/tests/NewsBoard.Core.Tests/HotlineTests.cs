using System.Text;
using System.Text.Json;
using NewsBoard.Core.Hotline;
using NewsBoard.Core.Shell;

namespace NewsBoard.Core.Tests;

#pragma warning disable CA2000, CA2025 // HotlineClient owns and disposes the streams it is given.

/// <summary>Frames byte for byte, and the client against an in-memory service.</summary>
public sealed class HotlineTests
{
    // contracts/hotline/fixtures/framing.json (#147), "ping_request": the bytes the Rust service reads and writes.
    // TODO(#147): read framing.json once it is on main instead of copying its first frame here.
    private const string PingBody = "{\"args\":{},\"cmd\":\"service.ping\",\"id\":\"b-ping\",\"v\":1}";
    private const string PingFrameHex = "340000007b2261726773223a7b7d2c22636d64223a22736572766963652e70696e67222c226964223a22622d70696e67222c2276223a317d";

    [Fact]
    public void AFrameIsALittleEndianLengthThenTheBody()
    {
        Assert.Equal(PingFrameHex, Convert.ToHexStringLower(HotlineFrame.Encode(Encoding.UTF8.GetBytes(PingBody))));
    }

    [Fact]
    public async Task AFrameReadsBackToItsBody()
    {
        using var stream = new MemoryStream(Convert.FromHexString(PingFrameHex));
        var body = await HotlineFrame.ReadAsync(stream, TestContext.Current.CancellationToken);
        Assert.Equal(PingBody, Encoding.UTF8.GetString(body));
    }

    [Theory]
    [InlineData("00000000")]
    [InlineData("01001000")]
    public async Task ZeroAndOversizedLengthsAreRefused(string head)
    {
        using var stream = new MemoryStream(Convert.FromHexString(head));
        await Assert.ThrowsAsync<InvalidDataException>(() => HotlineFrame.ReadAsync(stream, TestContext.Current.CancellationToken));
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
        using var golden = JsonDocument.Parse(PingBody);
        Assert.True(JsonElement.DeepEquals(golden.RootElement, sent.RootElement));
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
        Assert.False(shell.IsBannerOpen);
        Assert.Equal("Bureau service up", shell.Desk.ServiceText);
        Assert.EndsWith(" IST", shell.Desk.DateLine, StringComparison.Ordinal);
    }

    [Fact]
    public async Task AnUnreachableServiceOpensTheBanner()
    {
        using var client = new HotlineClient(_ => throw new IOException("Board did not trust the Hotline: test."));
        using var shell = new ShellViewModel(client, TimeProvider.System);
        await shell.RefreshAsync(TestContext.Current.CancellationToken);
        Assert.Equal("Service not reachable", shell.StatusWords);
        Assert.True(shell.IsBannerOpen);
        Assert.Contains("did not trust", shell.BannerMessage, StringComparison.Ordinal);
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
