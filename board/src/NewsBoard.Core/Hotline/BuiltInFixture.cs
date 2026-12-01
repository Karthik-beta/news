using System.Runtime.InteropServices;
using System.Text.Json;

namespace NewsBoard.Core.Hotline;

/// <summary>
/// The data <c>--self-test</c> renders its first screen from, in every configuration. It is not a pipe: nothing is
/// opened and nothing is sent (ADR 0019 section 6.5). The Desk's reads answer with the first case of their contract
/// fixture (contracts/hotline/fixtures, embedded), so the self-test renders a full inbox under Native AOT.
/// </summary>
public sealed class BuiltInFixture : IHotline
{
    // contracts/hotline service.ping "up", with the zone Board shows in production.
    private static readonly byte[] Ping =
        """
        {"v":1,"id":"","envelope":{"ok":true,"data":{"service":"bureau","state":"up","reason":null,"version":"0.0.1","build":"0.0.1+self-test","protocol":1,"pid":4812,"started_at":"2026-12-01T05:58:11.410000Z","settings_version":7,"time_zone":"Asia/Kolkata","text":"Bureau service up"},"warnings":[],"truncated":false}}
        """u8.ToArray();

    // Read commands only: the self-test never sends a high-tier command.
    private static readonly string[] Reads = ["status", "run.list", "run.presets", "credential.list", "usage.history"];

    /// <inheritdoc/>
    public async Task<HotlineReply> RequestAsync(string command, ReadOnlyMemory<byte> args, CancellationToken cancellationToken = default)
    {
        if (command == Commands.ServicePing)
        {
            return HotlineReply.Parse(Ping, "");
        }

        if (!Reads.Contains(command, StringComparer.Ordinal))
        {
            throw new InvalidOperationException("The self-test fixture answers reads only, not " + command + ".");
        }

        await using var stream = typeof(BuiltInFixture).Assembly.GetManifestResourceStream("fixtures." + command + ".json")
            ?? throw new InvalidOperationException("No built-in fixture for " + command + ".");
        using var fixture = await JsonDocument.ParseAsync(stream, cancellationToken: cancellationToken).ConfigureAwait(false);
        var reply = fixture.RootElement.GetProperty("cases")[0].GetProperty("reply");
        var id = reply.GetProperty("id").GetString() ?? "";
        return HotlineReply.Parse(JsonMarshal.GetRawUtf8Value(reply).ToArray(), id);
    }
}
