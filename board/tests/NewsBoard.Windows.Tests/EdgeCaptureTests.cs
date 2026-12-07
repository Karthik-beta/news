using System.Buffers.Binary;
using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Text;
using NewsBoard.Platform;

namespace NewsBoard.Windows.Tests;

/// <summary>
/// The home preview's screenshots (ADR 0010, section 6) by the headless Microsoft Edge that Windows 11 has, against a
/// page this test process serves on a loopback port: the size and colour scheme of each view, and the header of the
/// very load that was photographed.
/// </summary>
public sealed class EdgeCaptureTests
{
    private const string Sha = "5d2a9f0c7e41b8a63c1f0e9d4b7a2c85f3e6d1a09b8c7e4f2a5d3c6b1e0f9a74";

    [Fact]
    public async Task EachViewIsPhotographedAtItsSizeAndColourSchemeWithTheHeaderOfThatLoad()
    {
        using var server = new Server("X-News-Preview: " + Sha);

        var shots = await EdgeCapture.TakeAsync(
            [new EdgeView("light", 390, 844, server.Url), new EdgeView("dark", 390, 844, server.Url), new EdgeView("dark", 1440, 900, server.Url)],
            TestContext.Current.CancellationToken);

        Assert.Equal(3, shots.Count);
        Assert.All(shots, s => Assert.Equal(Sha, s.Header));
        Assert.Equal((390, 844), SizeOf(shots[0].Png.Span));
        Assert.Equal((390, 844), SizeOf(shots[1].Png.Span));
        Assert.Equal((1440, 900), SizeOf(shots[2].Png.Span));
        // The page paints white for a light browser and navy for a dark one.
        Assert.False(shots[0].Png.Span.SequenceEqual(shots[1].Png.Span));
    }

    [Fact]
    public async Task AServerThatSendsNoHeaderGivesNone()
    {
        using var server = new Server(null);

        var shots = await EdgeCapture.TakeAsync([new EdgeView("light", 390, 844, server.Url)], TestContext.Current.CancellationToken);

        Assert.Null(Assert.Single(shots).Header);
    }

    [Fact]
    public async Task AServerThatIsNotThereIsAnIoError()
    {
        int port;
        using (var free = Listen())
        {
            port = ((IPEndPoint)free.LocalEndPoint!).Port;
        }

        var failure = await Assert.ThrowsAsync<IOException>(() => EdgeCapture.TakeAsync(
            [new EdgeView("light", 390, 844, new Uri("http://127.0.0.1:" + port.ToString(CultureInfo.InvariantCulture) + "/"))],
            TestContext.Current.CancellationToken));

        Assert.Contains("did not answer", failure.Message, StringComparison.Ordinal);
    }

    [Fact]
    public async Task ACancelledCaptureClosesEdgeAndDeletesItsProfileFolder()
    {
        var ct = TestContext.Current.CancellationToken;
        var before = ProfileFolders();
        using var server = new Server(null, hang: true);
        using var cancel = CancellationTokenSource.CreateLinkedTokenSource(ct);

        var capture = EdgeCapture.TakeAsync([new EdgeView("light", 390, 844, server.Url)], cancel.Token);
        string? folder = null;
        for (var i = 0; i < 200 && folder is null; i++)
        {
            folder = ProfileFolders().Except(before).FirstOrDefault();
            await Task.Delay(50, ct);
        }

        Assert.NotNull(folder);
        await cancel.CancelAsync();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => capture);

        // Edge was killed (it holds its profile open) and the folder removed.
        for (var i = 0; i < 100 && Directory.Exists(folder); i++)
        {
            await Task.Delay(100, ct);
        }

        Assert.False(Directory.Exists(folder));
    }

    private static string[] ProfileFolders() => Directory.GetDirectories(Path.GetTempPath(), "news-board-preview-*");

    // A socket listening on a free loopback port.
    private static Socket Listen()
    {
        var socket = new Socket(AddressFamily.InterNetwork, SocketType.Stream, ProtocolType.Tcp);
        socket.Bind(new IPEndPoint(IPAddress.Loopback, 0));
        socket.Listen(16);
        return socket;
    }

    private static (int Width, int Height) SizeOf(ReadOnlySpan<byte> png) =>
        ((int)BinaryPrimitives.ReadUInt32BigEndian(png[16..20]), (int)BinaryPrimitives.ReadUInt32BigEndian(png[20..24]));

    /// <summary>One page on a loopback port, with the header line given (none for no header).</summary>
    private sealed class Server : IDisposable
    {
        private const string Page = "<!doctype html><meta charset=utf-8><style>body{margin:0;background:#fff}@media (prefers-color-scheme:dark){body{background:#123456}}</style><h1>Home</h1>";

        private readonly Socket _listener = Listen();
        private readonly CancellationTokenSource _stop = new();
        private readonly byte[] _response;

        private readonly bool _hang;

        public Server(string? header, bool hang = false)
        {
            _hang = hang;
            _response = Encoding.UTF8.GetBytes(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\n" + (header is null ? "" : header + "\r\n")
                + "Content-Length: " + Encoding.UTF8.GetByteCount(Page).ToString(CultureInfo.InvariantCulture) + "\r\nConnection: close\r\n\r\n" + Page);
            Url = new Uri("http://127.0.0.1:" + ((IPEndPoint)_listener.LocalEndPoint!).Port.ToString(CultureInfo.InvariantCulture) + "/");
            _ = AcceptAsync();
        }

        public Uri Url { get; }

        public void Dispose()
        {
            _stop.Cancel();
            _listener.Dispose();
            _stop.Dispose();
            GC.SuppressFinalize(this);
        }

        private async Task AcceptAsync()
        {
            try
            {
                while (true)
                {
                    _ = ServeAsync(await _listener.AcceptAsync(_stop.Token));
                }
            }
            catch (Exception e) when (e is OperationCanceledException or ObjectDisposedException or SocketException)
            {
                // Stopped.
            }
        }

        // Answers the one request on a connection (Edge may also open one that sends nothing).
        private async Task ServeAsync(Socket client)
        {
            using (client)
            {
                try
                {
                    using var stream = new NetworkStream(client, ownsSocket: false);
                    var request = new StringBuilder();
                    var buffer = new byte[4096];
                    while (!request.ToString().Contains("\r\n\r\n", StringComparison.Ordinal))
                    {
                        var read = await stream.ReadAsync(buffer, _stop.Token);
                        if (read == 0)
                        {
                            return;
                        }

                        request.Append(Encoding.ASCII.GetString(buffer, 0, read));
                    }

                    if (_hang)
                    {
                        // Edge waits for an answer that never comes.
                        await Task.Delay(Timeout.Infinite, _stop.Token);
                    }

                    await stream.WriteAsync(_response, _stop.Token);
                }
                catch (Exception e) when (e is IOException or OperationCanceledException or ObjectDisposedException or InvalidOperationException)
                {
                    // The browser went away.
                }
            }
        }
    }
}
