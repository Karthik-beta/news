namespace News.Board.Core.Hotline;

/// <summary>
/// The data <c>--self-test</c> renders its first screen from, in every configuration. It is not a pipe: nothing is
/// opened and nothing is sent (ADR 0019 section 6.5).
/// </summary>
public sealed class BuiltInFixture : IHotline
{
    // contracts/hotline service.ping "up", with the zone Board shows in production.
    private static readonly byte[] Ping =
        """
        {"v":1,"id":"","envelope":{"ok":true,"data":{"service":"bureau","state":"up","reason":null,"version":"0.0.1","build":"0.0.1+self-test","protocol":1,"pid":4812,"started_at":"2026-12-01T05:58:11.410000Z","settings_version":7,"time_zone":"Asia/Kolkata","text":"Bureau service up"},"warnings":[],"truncated":false}}
        """u8.ToArray();

    /// <inheritdoc/>
    public Task<HotlineReply> RequestAsync(string command, ReadOnlyMemory<byte> args, CancellationToken cancellationToken = default) =>
        command == Commands.ServicePing
            ? Task.FromResult(HotlineReply.Parse(Ping, ""))
            : throw new InvalidOperationException("The self-test fixture answers service.ping only, not " + command + ".");
}
