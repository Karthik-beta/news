using System.Collections.Concurrent;
using System.Runtime.InteropServices;
using System.Text.Json;

namespace NewsBoard.Core.Hotline;

/// <summary>
/// The data <c>--self-test</c> renders every screen from, in every configuration. It is not a pipe: nothing is
/// opened and nothing is sent (ADR 0019 section 6.5). Each screen's reads answer with the first case of their contract
/// fixture (contracts/hotline/fixtures, embedded), and <c>run.show</c> with the first case about the run asked for, so
/// the self-test renders full screens under Native AOT.
/// </summary>
public sealed class BuiltInFixture : IHotline
{
    // contracts/hotline service.ping "up", with the zone Board shows in production and every command the contract has,
    // so no screen hides a feature (an absent list means none of the newer commands).
    private static readonly byte[] Ping =
        """
        {"v":1,"id":"","envelope":{"ok":true,"data":{"service":"bureau","state":"up","reason":null,"version":"0.0.1","build":"0.0.1+self-test","protocol":1,"pid":4812,"started_at":"2026-12-01T05:58:11.410000Z","settings_version":7,"time_zone":"Asia/Kolkata","text":"Bureau service up","commands":["credential.delete","credential.list","credential.set","docker.start","docker.status","docker.stop","eval.items","eval.label","form.submit","gate.approve","gate.changes","gate.reject","home.list","home.rollback","huddle.answer","huddle.questions","lineup.cancel","lineup.list","run.cancel","run.list","run.pause","run.presets","run.resume","run.show","run.start","run.start_after_pause","service.log","service.ping","service.update","sources.list","sources.probe","standing.get","standing.history","standing.set","status","subscribe","usage.history"]},"warnings":[],"truncated":false}}
        """u8.ToArray();

    // Read commands only: the self-test never sends a high-tier command.
    private static readonly string[] Reads =
    [
        "status", "run.list", "run.presets", "credential.list", "usage.history", "run.show", "service.log", "sources.list",
        "docker.status", "eval.items", "standing.get", "home.list",
    ];

    private readonly ConcurrentQueue<string> _refused = new();

    /// <summary>Each command asked for that has no built-in answer: a screen the self-test would show half empty.</summary>
    public IReadOnlyCollection<string> Refused => _refused;

    /// <inheritdoc/>
    public async Task<HotlineReply> RequestAsync(string command, ReadOnlyMemory<byte> args, CancellationToken cancellationToken = default)
    {
        if (command == Commands.ServicePing)
        {
            return HotlineReply.Parse(Ping, "");
        }

        if (!Reads.Contains(command, StringComparer.Ordinal))
        {
            _refused.Enqueue(command);
            throw new InvalidOperationException("The self-test fixture answers reads only, not " + command + ".");
        }

        await using var stream = typeof(BuiltInFixture).Assembly.GetManifestResourceStream("fixtures." + command + ".json")
            ?? throw new InvalidOperationException("No built-in fixture for " + command + ".");
        using var fixture = await JsonDocument.ParseAsync(stream, cancellationToken: cancellationToken).ConfigureAwait(false);
        var cases = fixture.RootElement.GetProperty("cases");
        var reply = cases[0].GetProperty("reply");

        // run.show answers about the run asked for when a case has it (Runs refuses a reply about another run).
        if (command == "run.show")
        {
            using var asked = JsonDocument.Parse(args);
            var run = asked.RootElement.GetProperty("run").GetString();
            foreach (var c in cases.EnumerateArray())
            {
                if (!c.GetProperty("reply").GetProperty("envelope").TryGetProperty("data", out var data))
                {
                    continue;
                }

                var shown = data.GetProperty("run");
                if (shown.GetProperty("short_id").GetString() == run || shown.GetProperty("run_id").GetString() == run)
                {
                    reply = c.GetProperty("reply");
                    break;
                }
            }
        }

        var id = reply.GetProperty("id").GetString() ?? "";
        return HotlineReply.Parse(JsonMarshal.GetRawUtf8Value(reply).ToArray(), id);
    }
}
