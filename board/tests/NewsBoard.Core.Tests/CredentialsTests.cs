using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using NewsBoard.Core.Hotline;
using NewsBoard.Core.Shell;

namespace NewsBoard.Core.Tests;

#pragma warning disable CA2000 // The guards' timers never fire again; nothing to dispose.

/// <summary>
/// The Credentials screen against the contract fixtures (contracts/hotline/fixtures/credential.*.json), with the
/// fixtures' sentinel as the only value ever typed (ADR 0019 section 9.7).
/// </summary>
public sealed class CredentialsTests
{
    private const string Sentinel = "sentinel-not-a-real-key";
    private static readonly DateTimeOffset Now = new(2026, 12, 1, 12, 0, 0, TimeSpan.Zero);
    private static readonly string[] UsageFields = ["last_used_at", "last_ok_at", "last_error_code"];

    private static CancellationToken Ct => TestContext.Current.CancellationToken;

    [Fact]
    public void TheNamesAreTheContractEnum()
    {
        using var common = Fixture("common.schema.json");
        var names = common.RootElement.GetProperty("$defs").GetProperty("credentialName").GetProperty("enum")
            .EnumerateArray().Select(e => e.GetString()!).ToList();
        Assert.Equal(names, CredentialsViewModel.Names);
    }

    [Fact]
    public async Task TheListShowsEachStateAndWhenItChanged()
    {
        var screen = Make(new FakeService { ListCase = "two_set" });
        await screen.RefreshAsync(Ct);

        Assert.Equal("2 of 5 credentials set.", screen.Summary);
        Assert.Equal(CredentialsViewModel.Names, screen.Rows.Select(r => r.Name));
        Assert.Equal(("Write API key", "Set", "28 Nov 14:42"), (screen.Rows[0].Label, screen.Rows[0].State, screen.Rows[0].Changed));
        Assert.Equal(("Set", "15:30"), (screen.Rows[1].State, screen.Rows[1].Changed));
        Assert.Equal(("Not set", ""), (screen.Rows[2].State, screen.Rows[2].Changed));
        Assert.Equal("Wire's BLS source", screen.Rows[2].UsedBy);
    }

    [Fact]
    public async Task TheListShowsWhenEachWasLastUsedAndAcceptedAndTheLastRefusal()
    {
        var screen = Make(new FakeService { ListCase = "two_set" });
        await screen.RefreshAsync(Ct);

        Assert.Equal("Last used, last accepted and the last refusal are recorded only since the service started.", screen.UsageNote);
        Assert.Equal(("15:10", "02:44", "Refused 15:10: unauthorised (HTTP 401)"), (screen.Rows[0].LastUsed, screen.Rows[0].LastAccepted, screen.Rows[0].LastError));
        Assert.Equal("forbidden (HTTP 403)", CredentialsViewModel.RefusalWords("http_403"));
        Assert.Equal("HTTP 418", CredentialsViewModel.RefusalWords("http_418"));
        Assert.Equal("dns failed", CredentialsViewModel.RefusalWords("dns_failed"));
        Assert.Equal(("15:35", "15:35", ""), (screen.Rows[1].LastUsed, screen.Rows[1].LastAccepted, screen.Rows[1].LastError));

        // Not set: nothing to say about use.
        Assert.Equal(("", "", ""), (screen.Rows[2].LastUsed, screen.Rows[2].LastAccepted, screen.Rows[2].LastError));

        // Null on a set credential is "none since the service started", not an empty cell.
        var unused = Make(new FakeService
        {
            ListCase = "two_set",
            Edit = reply => reply.Replace("\"last_used_at\": \"2026-12-01T10:05:12.000000Z\"", "\"last_used_at\": null", StringComparison.Ordinal)
                .Replace("\"last_ok_at\": \"2026-12-01T10:05:12.000000Z\"", "\"last_ok_at\": null", StringComparison.Ordinal),
        });
        await unused.RefreshAsync(Ct);
        Assert.Equal(("None yet", "None yet"), (unused.Rows[1].LastUsed, unused.Rows[1].LastAccepted));

        // A refusal with no send time names no time.
        var untimed = Make(new FakeService
        {
            ListCase = "two_set",
            Edit = reply => reply.Replace("\"last_used_at\": \"2026-12-01T09:40:02.000000Z\"", "\"last_used_at\": null", StringComparison.Ordinal),
        });
        await untimed.RefreshAsync(Ct);
        Assert.Equal(("None yet", "Refused: unauthorised (HTTP 401)"), (untimed.Rows[0].LastUsed, untimed.Rows[0].LastError));
    }

    [Fact]
    public async Task AServiceThatDoesNotReportUsageSaysSoAndLeavesTheCellsEmpty()
    {
        var screen = Make(new FakeService
        {
            ListCase = "two_set",
            Edit = reply =>
            {
                var node = JsonNode.Parse(reply)!;
                foreach (var item in node["envelope"]!["data"]!["items"]!.AsArray())
                {
                    foreach (var field in UsageFields)
                    {
                        item!.AsObject().Remove(field);
                    }
                }

                return node.ToJsonString();
            },
        });
        await screen.RefreshAsync(Ct);

        Assert.Equal("Last used, last accepted and the last refusal are not available from this service.", screen.UsageNote);
        Assert.All(screen.Rows, r => Assert.Equal(("", "", ""), (r.LastUsed, r.LastAccepted, r.LastError)));
    }

    [Fact]
    public async Task ANameOutsideTheContractEnumIsNeverShown()
    {
        var screen = Make(new FakeService
        {
            ListCase = "two_set",
            Edit = reply => reply.Replace("\"bls-api-key\"", "\"../bls-api-key\"", StringComparison.Ordinal),
        });
        await screen.RefreshAsync(Ct);
        Assert.DoesNotContain(screen.Rows, r => r.Name.Contains("bls", StringComparison.Ordinal));
        Assert.Equal(4, screen.Rows.Count);
    }

    [Fact]
    public async Task AListRefusalShowsInWords()
    {
        var screen = Make(new FakeService { ListCase = "service_not_up" });
        await screen.RefreshAsync(Ct);
        Assert.Equal("The Bureau service is starting or waiting for the database; try again shortly.", screen.Summary);
        Assert.Empty(screen.Rows);
    }

    [Fact]
    public async Task SetSendsTheValueOnceAndZeroesItsBuffer()
    {
        var service = new FakeService { ListCase = "none_set", SetCase = "saved" };
        var screen = Make(service);
        await screen.RefreshAsync(Ct);
        screen.Selected = screen.Rows[1];
        Assert.Equal("Set", screen.SetLabel);
        Assert.False(screen.CanDelete);

        await screen.SetAsync(Sentinel, Ct);

        var set = Assert.Single(service.Requests, r => r.Command == "credential.set");
        using (var args = JsonDocument.Parse(set.Copy))
        {
            Assert.Equal("fred-api-key", args.RootElement.GetProperty("name").GetString());
            Assert.Equal(Sentinel, args.RootElement.GetProperty("value").GetString());
        }

        Assert.Equal(1, Count(Encoding.UTF8.GetString(set.Copy), Sentinel));
        Assert.True(set.Sent.Span.IndexOfAnyExcept((byte)0) < 0, "the args buffer is zeroed after the send");
        Assert.Equal("FRED API key (free) saved in the service's vault.", screen.Answer);
        Assert.Equal(("Set", "15:30"), (screen.Rows[1].State, screen.Rows[1].Changed));
        Assert.Equal(screen.Rows[1], screen.Selected);
        Assert.Equal("Replace", screen.SetLabel);
    }

    [Theory]
    [InlineData("saved")]
    [InlineData("not_from_board")]
    [InlineData("service_not_up")]
    [InlineData("no_vault")]
    [InlineData("value_has_a_control_character")]
    [InlineData("pipe_broke")]
    [InlineData("typed_a_line_break")]
    [InlineData("typed_a_lone_surrogate")]
    public async Task TheValueNeverAppearsInAnyTextLogOrError(string outcome)
    {
        var service = new FakeService { ListCase = "two_set", SetCase = outcome };
        if (outcome == "pipe_broke")
        {
            service.Throw = new IOException("The Hotline pipe closed.");
        }

        var screen = Make(service);
        await screen.RefreshAsync(Ct);
        screen.Selected = screen.Rows[1];

        using var console = new StringWriter(CultureInfo.InvariantCulture);
        var (stdout, stderr) = (Console.Out, Console.Error);
        Console.SetOut(console);
        Console.SetError(console);
        try
        {
            var typed = outcome switch
            {
                "typed_a_line_break" => Sentinel + "\n",
                "typed_a_lone_surrogate" => Sentinel + "\uD800",
                _ => Sentinel,
            };
            await screen.SetAsync(typed, Ct);
        }
        finally
        {
            Console.SetOut(stdout);
            Console.SetError(stderr);
        }

        if (outcome.StartsWith("typed_", StringComparison.Ordinal))
        {
            Assert.DoesNotContain(service.Requests, r => r.Command == "credential.set");
            Assert.NotEmpty(screen.FieldError);
        }
        else if (outcome != "saved")
        {
            Assert.NotEmpty(screen.Refusal);
        }

        var texts = typeof(CredentialsViewModel).GetProperties()
            .Where(p => p.GetIndexParameters().Length == 0 && !p.GetMethod!.IsStatic)
            .Select(p => p.GetValue(screen)?.ToString() ?? "")
            .Concat(screen.Rows.Select(r => r.ToString()))
            .Append(screen.ToString())
            .Append(console.ToString());
        Assert.All(texts, t => Assert.DoesNotContain(Sentinel, t, StringComparison.Ordinal));
    }

    [Fact]
    public async Task NothingIsSentWhileTheGuardHolds()
    {
        var service = new FakeService { ListCase = "two_set", SetCase = "saved", DeleteCase = "removed" };
        var screen = Make(service, arms: false);
        await screen.RefreshAsync(Ct);
        screen.Selected = screen.Rows[1];
        Assert.False(screen.CanAct);

        await screen.SetAsync(Sentinel, Ct);
        await screen.DeleteAsync(screen.Rows[1], Ct);

        Assert.All(service.Requests, r => Assert.Equal("credential.list", r.Command));
    }

    [Fact]
    public async Task DeleteClearsTheRowAndNamesWhatHappened()
    {
        var service = new FakeService { ListCase = "two_set", DeleteCase = "removed" };
        var screen = Make(service);
        await screen.RefreshAsync(Ct);
        screen.Selected = screen.Rows[1];
        Assert.True(screen.CanDelete);

        await screen.DeleteAsync(screen.Rows[1], Ct);

        var delete = Assert.Single(service.Requests, r => r.Command == "credential.delete");
        Assert.Equal("{\"name\":\"fred-api-key\"}", Encoding.UTF8.GetString(delete.Copy));
        Assert.Equal(("Not set", ""), (screen.Rows[1].State, screen.Rows[1].Changed));
        Assert.Equal("FRED API key (free) removed from the service's vault.", screen.Answer);
        Assert.False(screen.CanDelete);
    }

    private static CredentialsViewModel Make(FakeService service, bool arms = true)
    {
        // Without a UI context the guard arms on the timer's own call.
        var context = SynchronizationContext.Current;
        SynchronizationContext.SetSynchronizationContext(null);
        try
        {
            var clock = new Clock(arms);
            return new CredentialsViewModel(service, new HTierGuard(clock), clock, () => NewsFormat.Zone("Asia/Kolkata"));
        }
        finally
        {
            SynchronizationContext.SetSynchronizationContext(context);
        }
    }

    private static int Count(string text, string part)
    {
        var n = 0;
        for (var i = text.IndexOf(part, StringComparison.Ordinal); i >= 0; i = text.IndexOf(part, i + 1, StringComparison.Ordinal))
        {
            n++;
        }

        return n;
    }

    private static JsonDocument Fixture(string name) =>
        JsonDocument.Parse(File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "hotline", name)));

    /// <summary>Answers each command with the named case of its contract fixture and keeps what was sent.</summary>
    private sealed class FakeService : IHotline
    {
        public string ListCase { get; init; } = "two_set";

        public string SetCase { get; init; } = "saved";

        public string DeleteCase { get; init; } = "removed";

        public Func<string, string> Edit { get; init; } = reply => reply;

        public Exception? Throw { get; set; }

        /// <summary>Each request: a copy of its args, and the caller's own buffer (to see it zeroed afterwards).</summary>
        public List<(string Command, byte[] Copy, ReadOnlyMemory<byte> Sent)> Requests { get; } = [];

        public Task<HotlineReply> RequestAsync(string command, ReadOnlyMemory<byte> args, CancellationToken cancellationToken = default)
        {
            Requests.Add((command, args.ToArray(), args));
            if (Throw is not null && command != "credential.list")
            {
                return Task.FromException<HotlineReply>(Throw);
            }

            var name = command switch
            {
                "credential.list" => ListCase,
                "credential.set" => SetCase,
                _ => DeleteCase,
            };
            using var fixture = Fixture(command + ".json");
            var c = fixture.RootElement.GetProperty("cases").EnumerateArray().Single(x => x.GetProperty("name").GetString() == name);
            var reply = Edit(c.GetProperty("reply").GetRawText());
            return Task.FromResult(HotlineReply.Parse(Encoding.UTF8.GetBytes(reply), c.GetProperty("request").GetProperty("id").GetString()!));
        }
    }

    /// <summary>A fixed now; a hold either ends at once or never.</summary>
    private sealed class Clock(bool arms) : TimeProvider
    {
        public override DateTimeOffset GetUtcNow() => Now;

        public override ITimer CreateTimer(TimerCallback callback, object? state, TimeSpan dueTime, TimeSpan period)
        {
            if (arms)
            {
                callback(state);
            }

            return new Stopped();
        }

        private sealed class Stopped : ITimer
        {
            public bool Change(TimeSpan dueTime, TimeSpan period) => true;

            public void Dispose()
            {
            }

            public ValueTask DisposeAsync() => ValueTask.CompletedTask;
        }
    }
}
