using System.Diagnostics;
using System.Globalization;
using System.Security.Cryptography;

namespace NewsBoard.Core.Hotline;

/// <summary>
/// What every view model talks to (ADR 0019 section 2). A screen never builds frames.
/// </summary>
public interface IHotline
{
    /// <summary>Sends one command; <paramref name="args"/> is its JSON object (<c>{}</c> when it takes none).</summary>
    Task<HotlineReply> RequestAsync(string command, ReadOnlyMemory<byte> args, CancellationToken cancellationToken = default);
}

/// <summary>
/// The Hotline client: one request at a time on one connection, as the service reads them. The connection comes
/// from <c>connect</c> (the verified pipe in the app, an in-memory stream in tests). A failed request drops the
/// connection and the next one opens a new one; nothing is retried here, so an H-tier command is never sent twice.
/// </summary>
public sealed class HotlineClient(Func<CancellationToken, Task<Stream>> connect) : IHotline, IDisposable
{
    // The service closes a request connection after 60 s idle; reconnect a little before that.
    private static readonly TimeSpan IdleLimit = TimeSpan.FromSeconds(50);

    // contracts/hotline: the one command whose args carry a secret (x-news-secret).
    private const string SecretCommand = "credential.set";

    private readonly SemaphoreSlim _one = new(1, 1);
    private Stream? _stream;
    private long _lastUsed;
    private long _next;

    /// <inheritdoc/>
    public async Task<HotlineReply> RequestAsync(string command, ReadOnlyMemory<byte> args, CancellationToken cancellationToken = default)
    {
        await _one.WaitAsync(cancellationToken).ConfigureAwait(false);
        try
        {
            var id = "b-" + Interlocked.Increment(ref _next).ToString(CultureInfo.InvariantCulture);
            var body = HotlineFrame.Request(id, command, args.Span);

            // ADR 0019 6.3: a request that carries a secret opens a fresh connection, sends one request and closes.
            var secret = command == SecretCommand;
            try
            {
                if (secret || (_stream is not null && Stopwatch.GetElapsedTime(_lastUsed) > IdleLimit))
                {
                    await DropAsync().ConfigureAwait(false);
                }

                _stream ??= await connect(cancellationToken).ConfigureAwait(false);
                try
                {
                    await HotlineFrame.WriteAsync(_stream, body, cancellationToken).ConfigureAwait(false);
                    CryptographicOperations.ZeroMemory(body);
                    var reply = HotlineReply.Parse(await HotlineFrame.ReadAsync(_stream, cancellationToken).ConfigureAwait(false), id);
                    _lastUsed = Stopwatch.GetTimestamp();
                    return reply;
                }
                catch
                {
                    await DropAsync().ConfigureAwait(false);
                    throw;
                }
            }
            finally
            {
                // A credential.set body carries a value (ADR 0019 9.4): zeroed even when the connect fails.
                CryptographicOperations.ZeroMemory(body);
                if (secret)
                {
                    await DropAsync().ConfigureAwait(false);
                }
            }
        }
        finally
        {
            _one.Release();
        }
    }

    /// <inheritdoc/>
    public void Dispose()
    {
        _stream?.Dispose();
        _one.Dispose();
        GC.SuppressFinalize(this);
    }

    private async Task DropAsync()
    {
        if (_stream is not null)
        {
            await _stream.DisposeAsync().ConfigureAwait(false);
            _stream = null;
        }
    }
}
