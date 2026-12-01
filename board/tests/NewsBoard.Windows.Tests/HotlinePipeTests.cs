using System.Globalization;
using System.IO.Pipes;
using NewsBoard.Platform;

namespace NewsBoard.Windows.Tests;

/// <summary>
/// The Hotline server check (ADR 0019 section 6.3) against a <c>news-hotline-test-*</c> pipe this test process serves.
/// Only the image check can be reached here: it runs first, and passing it needs the server to be
/// <c>%ProgramFiles%\News\news.exe</c>, which only an administrator can write and a test must not install. So there is
/// no case where the image passes and the session (0) or the NewsBureau service check fails.
/// </summary>
public sealed class HotlinePipeTests
{
    [Fact]
    public async Task APipeServedByAnotherProgramIsRefusedWithNothingWritten()
    {
        var ct = TestContext.Current.CancellationToken;
        var name = "news-hotline-test-" + Guid.NewGuid().ToString("N", CultureInfo.InvariantCulture);
        await using var server = new NamedPipeServerStream(name, PipeDirection.InOut, 1, PipeTransmissionMode.Byte, PipeOptions.Asynchronous);
        var accepted = server.WaitForConnectionAsync(ct);

        var refused = await Assert.ThrowsAsync<IOException>(() => HotlinePipe.ConnectAsync(name, ct));

        Assert.StartsWith("Board did not trust the Hotline: the pipe is served by ", refused.Message, StringComparison.Ordinal);
        await accepted;
        // Board closed the pipe without sending a byte: the server reads the end of the stream.
        Assert.Equal(0, await server.ReadAsync(new byte[1], ct));
    }
}
