using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using NewsBoard.Core.Hotline;
using NewsBoard.Core.Shell;

namespace NewsBoard.Core.Tests;

#pragma warning disable CA2000 // The guard in each test is disposed by its using declaration; the analyzer cannot see through the helper.

/// <summary>The Sources and Usage view models against the frozen Hotline fixtures (contracts/hotline/fixtures).</summary>
public sealed class ScreenTests
{
    private static readonly DateTimeOffset Now = new(2026, 12, 1, 10, 0, 0, TimeSpan.Zero);

    [Fact]
    public void EverySourcesListReplyReadsIntoSourceItemsAndBackExactly()
    {
        using var fixture = Fixture("sources.list");
        var ok = 0;
        foreach (var c in fixture.RootElement.GetProperty("cases").EnumerateArray())
        {
            var reply = Reply("sources.list", c.GetProperty("name").GetString()!);
            if (reply.Error is not null)
            {
                continue;
            }

            ok++;
            var data = reply.Data.Deserialize(ScreenJson.Default.SourcesData);
            Assert.NotNull(data);
            using var back = JsonDocument.Parse(JsonSerializer.SerializeToUtf8Bytes(data, ScreenJson.Default.SourcesData));
            Assert.True(JsonElement.DeepEquals(reply.Data, back.RootElement), c.GetProperty("name").GetString());
        }

        Assert.Equal(2, ok);
    }

    [Fact]
    public void EveryUsageHistoryReplyReadsIntoUsageData()
    {
        using var fixture = Fixture("usage.history");
        var ok = 0;
        foreach (var c in fixture.RootElement.GetProperty("cases").EnumerateArray())
        {
            var reply = Reply("usage.history", c.GetProperty("name").GetString()!);
            if (reply.Error is not null)
            {
                continue;
            }

            ok++;
            var data = reply.Data.Deserialize(ScreenJson.Default.UsageData);
            Assert.NotNull(data);
            Assert.Equal(reply.Data.GetProperty("totals").GetProperty("tokens_counted").GetInt64(), data.Totals.TokensCounted);
            Assert.Equal(reply.Data.GetProperty("items").GetArrayLength(), data.Items.Count);
            Assert.Equal(reply.Data.GetProperty("by_model").GetArrayLength(), data.ByModel!.Count);
            Assert.Equal(reply.Data.GetProperty("by_step").GetArrayLength(), data.ByStep!.Count);
        }

        Assert.Equal(2, ok);
    }

    [Fact]
    public async Task SourcesShowHealthLastSuccessAndKeyStateInWords()
    {
        var hotline = new FakeHotline(c => c switch
        {
            "sources.list" => Reply("sources.list", "three_sources"),
            "service.ping" => Reply("service.ping", "up"),
            _ => throw new InvalidOperationException(c),
        });
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new SourcesViewModel(hotline, new FixedTime(Now), guard, () => TimeZoneInfo.Utc, new ServiceFeatures());

        await vm.LoadAsync(TestContext.Current.CancellationToken);

        Assert.Equal("Times in UTC", vm.ZoneLine);
        Assert.Equal("", vm.EmptyText);
        Assert.Equal("fred,sec-edgar,bls", string.Join(",", vm.Rows.Select(r => r.SourceId)));

        var fred = vm.Rows[0];
        Assert.Equal("Needs attention, since 29 Nov", fred.Health);
        Assert.Equal("no API key is set", fred.HealthDetail);
        Assert.Equal("Never", fred.LastSuccess);
        Assert.Equal("Key missing", fred.Key);
        Assert.Equal("Off", fred.State);
        Assert.Equal("Turn on", fred.ToggleLabel);

        var edgar = vm.Rows[1];
        Assert.Equal("Failing, since 30 Nov", edgar.Health);
        Assert.False(edgar.IsHealthy);
        Assert.Equal("no contact email is set\nLast fetch failed 30 Nov 21:14: 429 Too Many Requests", edgar.HealthDetail);
        Assert.Equal("26 Nov 04:12", edgar.LastSuccess);
        Assert.Equal("Contact email missing", edgar.Key);

        var bls = vm.Rows[2];
        Assert.Equal("Healthy", bls.Health);
        Assert.True(bls.IsHealthy);
        Assert.Equal("", bls.HealthDetail);
        Assert.Equal("06:03", bls.LastSuccess);
        Assert.Equal("None needed", bls.Key);
        Assert.Equal("On", bls.State);
        Assert.Equal("Turn off", bls.ToggleLabel);

        // The toggle is an H-tier control: it waits on the shell's guard, not on a default button.
        Assert.Same(guard, bls.Guard);
        Assert.Equal("Turn on FRED", fred.ToggleName);
        Assert.Equal("Probe BLS", bls.ProbeName);
    }

    [Fact]
    public async Task NoSourcesSaysSoAndAServiceThatIsNotUpIsRefusedInWords()
    {
        using var guard = new HTierGuard(TimeProvider.System);
        var none = new SourcesViewModel(new FakeHotline(c => c == "service.ping" ? Reply("service.ping", "up") : Reply("sources.list", "none_synced")), new FixedTime(Now), guard, () => TimeZoneInfo.Utc, new ServiceFeatures());
        await none.LoadAsync(TestContext.Current.CancellationToken);
        Assert.Empty(none.Rows);
        Assert.StartsWith("No sources are registered", none.EmptyText, StringComparison.Ordinal);

        var down = new SourcesViewModel(new FakeHotline(_ => Reply("sources.list", "service_not_up")), new FixedTime(Now), guard, () => TimeZoneInfo.Utc, new ServiceFeatures());
        await down.LoadAsync(TestContext.Current.CancellationToken);
        Assert.Equal("The Bureau service is starting or waiting for the database; try again shortly.", down.Refusal);
    }

    [Fact]
    public async Task TurningASourceOnSendsOneStandingChangeAtTheCurrentVersionThenReloads()
    {
        var hotline = new FakeHotline(c => c switch
        {
            "sources.list" => Reply("sources.list", "three_sources"),
            "service.ping" => Reply("service.ping", "up"),
            "standing.set" => Reply("standing.set", "two_changes"),
            _ => throw new InvalidOperationException(c),
        });
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new SourcesViewModel(hotline, new FixedTime(Now), guard, () => TimeZoneInfo.Utc, new ServiceFeatures());
        await vm.LoadAsync(TestContext.Current.CancellationToken);

        await vm.SetEnabledAsync(vm.Rows[0]);

        Assert.Equal("service.ping,sources.list,standing.set,service.ping,sources.list", string.Join(",", hotline.Sent.Select(s => s.Command)));
        Assert.Equal(
            "{\"base_version\":7,\"changes\":[{\"key\":\"sources.fred.enabled\",\"value\":true}]}",
            hotline.Sent.Single(s => s.Command == "standing.set").Args);
        Assert.Equal(Reply("standing.set", "two_changes").Data.GetProperty("text").GetString(), vm.Answer);
        Assert.Equal("", vm.Refusal);
    }

    [Fact]
    public async Task ARefusedChangeShowsTheServicesWordsAndNoAnswer()
    {
        var hotline = new FakeHotline(c => c switch
        {
            "sources.list" => Reply("sources.list", "three_sources"),
            "service.ping" => Reply("service.ping", "up"),
            "standing.set" => Reply("standing.set", "someone_else_changed_it"),
            _ => throw new InvalidOperationException(c),
        });
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new SourcesViewModel(hotline, new FixedTime(Now), guard, () => TimeZoneInfo.Utc, new ServiceFeatures());
        await vm.LoadAsync(TestContext.Current.CancellationToken);

        await vm.SetEnabledAsync(vm.Rows[2]);

        Assert.Equal("Standing changed since Board loaded it. Reload to see the current settings.", vm.Refusal);
        Assert.Equal("", vm.Answer);
        Assert.Contains("\"value\":false", hotline.Sent.Single(s => s.Command == "standing.set").Args, StringComparison.Ordinal);
    }

    [Fact]
    public async Task UsageShowsTheWindowsFiguresAndPresetsFromTheFixture()
    {
        var hotline = new FakeHotline(_ => Reply("usage.history", "two_days"));
        var vm = new UsageViewModel(hotline);

        await vm.LoadAsync(TestContext.Current.CancellationToken);

        Assert.Equal("{\"days\":7}", hotline.Sent.Single().Args);
        Assert.Equal("2,740,000", vm.TokensFigure);
        Assert.Equal("532", vm.CallsFigure);
        Assert.Equal("Est. $17.60", vm.CostFigure);
        Assert.Equal("Estimated from token counts at list prices; not a bill.", vm.CostNote);
        Assert.StartsWith("Days in ", vm.ZoneLine, StringComparison.Ordinal);
        Assert.Equal("No daily cap is set, gate reserve 4,000,000 tokens", vm.CapLine);
        Assert.Equal("Tue 1 Dec counted the most tokens: 2,232,000", vm.ChartTitle);
        Assert.Equal("Mon 30 Nov,Tue 1 Dec", string.Join(",", vm.Bars.Select(b => b.Day)));
        Assert.False(vm.Bars[0].IsHighlight);
        Assert.True(vm.Bars[1].IsHighlight);
        Assert.True(vm.HasCalls);
        Assert.Equal("", vm.EmptyLine);
        Assert.Equal("edition,salvage,frontpage", string.Join(",", vm.Presets.Select(p => p.Name)));
        Assert.Equal("380,2,061,000,$13.10", vm.Presets[0].Calls + "," + vm.Presets[0].Tokens + "," + vm.Presets[0].Cost);
    }

    [Fact]
    public async Task UsageShowsTokensByModelAndByStepFromTheFixture()
    {
        var vm = new UsageViewModel(new FakeHotline(_ => Reply("usage.history", "two_days")));

        await vm.LoadAsync(TestContext.Current.CancellationToken);

        Assert.Equal("", vm.BreakdownNote);
        Assert.Equal(
            new[] { ("opus", "500", "2,569,000", "$16.50"), ("sonnet", "32", "171,000", "$1.10") },
            vm.Models.Select(m => (m.Name, m.Calls, m.Tokens, m.Cost)));
        Assert.Equal(
            new[] { ("A3", "380", "2,061,000", "$13.10"), ("A9", "120", "508,000", "$3.40"), ("A1", "32", "171,000", "$1.10") },
            vm.Steps.Select(t => (t.Name, t.Calls, t.Tokens, t.Cost)));
    }

    [Fact]
    public async Task AnEmptyWindowHasNoModelOrStepRowsAndAnOldServiceSaysItCannotSplitThem()
    {
        var empty = new UsageViewModel(new FakeHotline(_ => Reply("usage.history", "default_window_with_no_calls")));
        await empty.LoadAsync(TestContext.Current.CancellationToken);
        Assert.Empty(empty.Models);
        Assert.Empty(empty.Steps);
        Assert.Equal("", empty.BreakdownNote);

        // A service from before by_model and by_step sends neither.
        var old = new UsageViewModel(new FakeHotline(_ => HotlineReply.Parse(Encoding.UTF8.GetBytes(Capped), "b-1")));
        await old.LoadAsync(TestContext.Current.CancellationToken);
        Assert.Empty(old.Models);
        Assert.Empty(old.Steps);
        Assert.Equal("Tokens by model and by step are not available from this service.", old.BreakdownNote);
    }

    [Fact]
    public async Task ProbingASourceSendsItsIdAndShowsTheServicesText()
    {
        var (vm, hotline) = await LoadedSources("found");

        await vm.ProbeAsync(vm.Rows[0]);

        Assert.True(vm.CanProbe);
        Assert.Equal("", vm.ProbeNote);
        Assert.Equal("fred: the probe found 1 reference.", vm.ProbeAnswer);
        Assert.Equal("", vm.Refusal);
        Assert.Equal("""{"source":"fred"}""", hotline.Sent.Single(s => s.Command == "sources.probe").Args);
        Assert.DoesNotContain(hotline.Sent, s => s.Command == "standing.set");
        Assert.Equal("Probe FRED", vm.Rows[0].ProbeName);
    }

    [Fact]
    public async Task AProbeTheSourceRefusedShowsTheSecondsLeftOrTheServicesWords()
    {
        var (soon, _) = await LoadedSources("probed_too_soon");
        await soon.ProbeAsync(soon.Rows[0]);
        Assert.Equal("FRED was probed a moment ago. Try again in 22 seconds.", soon.Refusal);
        Assert.Equal("", soon.ProbeAnswer);

        // The source's own 429 has no retry_after_seconds: only its words.
        var (limited, _) = await LoadedSources("rate_limited");
        await limited.ProbeAsync(limited.Rows[1]);
        Assert.Equal("SEC EDGAR: HTTP 429 from data.sec.gov", limited.Refusal);

        var (disabled, _) = await LoadedSources("disabled");
        await disabled.ProbeAsync(disabled.Rows[0]);
        Assert.Equal("FRED: source \"openalex\" is disabled", disabled.Refusal);

        var (down, _) = await LoadedSources("service_not_up");
        await down.ProbeAsync(down.Rows[0]);
        Assert.Equal("FRED: The Bureau service is starting or waiting for the database; try again shortly.", down.Refusal);
    }

    [Fact]
    public async Task ASuccessfulProbeThatMadeNoRequestShowsTheWarningInItsText()
    {
        var (vm, _) = await LoadedSources("no_request_made");
        await vm.ProbeAsync(vm.Rows[0]);
        Assert.Equal("ons: ons has no tracked ids to ask about yet: probe made no request.", vm.ProbeAnswer);
    }

    [Fact]
    public async Task ProbeIsOffWithItsNoteWhenTheServiceDoesNotListTheCommand()
    {
        var features = new ServiceFeatures();
        var (vm, hotline) = await LoadedSources("found", features);
        Assert.True(vm.CanProbe);

        var seen = new List<string?>();
        vm.PropertyChanged += (_, e) => seen.Add(e.PropertyName);
        features.Update(["sources.list", "standing.set"]);

        Assert.False(vm.CanProbe);
        Assert.Equal("Probe is not available from this service.", vm.ProbeNote);
        Assert.Contains(nameof(SourcesViewModel.CanProbe), seen);
        await vm.ProbeAsync(vm.Rows[0]);
        Assert.DoesNotContain(hotline.Sent, s => s.Command == "sources.probe");

        features.Update(["sources.list", "sources.probe"]);
        Assert.True(vm.CanProbe);
        Assert.Equal("", vm.ProbeNote);

        // An old service sends no list: it answers none of the newer commands.
        features.Update(null);
        Assert.False(vm.CanProbe);
        Assert.Equal("Probe is not available from this service.", vm.ProbeNote);
    }

    [Fact]
    public void EverySourcesProbeReplyIsReadAsTheContractSays()
    {
        using var fixture = Fixture("sources.probe");
        var names = fixture.RootElement.GetProperty("cases").EnumerateArray().Select(c => c.GetProperty("name").GetString()!).ToList();
        Assert.Equal(10, names.Count);
        foreach (var name in names)
        {
            var reply = Reply("sources.probe", name);
            if (reply.Error is null)
            {
                Assert.False(string.IsNullOrEmpty(reply.Data.GetProperty("text").GetString()), name);
            }
            else
            {
                Assert.NotNull(reply.Error.Text ?? reply.Error.Message);
            }
        }
    }

    [Fact]
    public async Task TheShellTellsTheScreensWhichCommandsTheServiceAnswers()
    {
        using var shell = new ShellViewModel(new FakeHotline(_ => Reply("service.ping", "up")), TimeProvider.System);
        Assert.True(shell.Features.Has("home.list"));

        await shell.RefreshAsync(TestContext.Current.CancellationToken);
        Assert.True(shell.Features.Has("sources.probe", "home.list", "home.rollback"));
        Assert.False(shell.Features.Has("sources.nothing"));

        using var fewer = new ShellViewModel(new FakeHotline(_ => EditedPing(data => data["commands"] = new JsonArray("status", "home.rollback"))), TimeProvider.System);
        await fewer.RefreshAsync(TestContext.Current.CancellationToken);
        Assert.False(fewer.Features.Has("home.list"));
        Assert.False(fewer.Features.Has("home.list", "home.rollback"));
        Assert.True(fewer.Features.Has("home.rollback"));

        // A service from before `commands` sends no list: it answers none of the newer commands.
        using var old = new ShellViewModel(new FakeHotline(_ => EditedPing(data => data.Remove("commands"))), TimeProvider.System);
        await old.RefreshAsync(TestContext.Current.CancellationToken);
        Assert.False(old.Features.Has("home.list"));
        Assert.False(old.Features.Has("sources.probe"));

        // A service that is not up yet has not said what it answers: the last list stands.
        using var starting = new ShellViewModel(new FakeHotline(_ => Reply("service.ping", "waiting_for_database")), TimeProvider.System);
        starting.Features.Update(["status"]);
        await starting.RefreshAsync(TestContext.Current.CancellationToken);
        Assert.False(starting.Features.Has("home.list"));
    }

    [Fact]
    public async Task ADayNearTheCapIsTheOneHighlightAndBarsFollowThePlotWidth()
    {
        var hotline = new FakeHotline(_ => HotlineReply.Parse(Encoding.UTF8.GetBytes(Capped), "b-1"));
        var vm = new UsageViewModel(hotline);
        vm.SetPlotWidth(300);

        await vm.LoadAsync(TestContext.Current.CancellationToken);

        Assert.Equal("1 of 2 days used at least 90% of the daily token cap", vm.ChartTitle);
        Assert.Equal("Daily cap 3,000,000 tokens, gate reserve 500,000 tokens", vm.CapLine);
        Assert.True(vm.Bars[0].IsHighlight);
        Assert.False(vm.Bars[1].IsHighlight);
        Assert.Equal(280, vm.Bars[0].BarWidth);
        Assert.Equal(100, vm.Bars[1].BarWidth);
        Assert.Equal(300, vm.Bars[1].CapX);

        vm.SetPlotWidth(150);
        Assert.Equal(140, vm.Bars[0].BarWidth);
    }

    [Fact]
    public async Task AnEmptyWindowDrawsNoBarsAndAnErrorIsShownInWords()
    {
        var empty = new UsageViewModel(new FakeHotline(_ => Reply("usage.history", "default_window_with_no_calls")));
        await empty.LoadAsync(TestContext.Current.CancellationToken);
        Assert.Empty(empty.Bars);
        Assert.False(empty.HasCalls);
        Assert.Equal("No AI calls recorded in the last 30 days.", empty.EmptyLine);
        Assert.Equal("0", empty.TokensFigure);
        Assert.Equal("Est. $0.00", empty.CostFigure);

        var down = new UsageViewModel(new FakeHotline(_ => Reply("usage.history", "service_not_up")));
        await down.LoadAsync(TestContext.Current.CancellationToken);
        Assert.Equal("The Bureau service is starting or waiting for the database; try again shortly.", down.Refusal);
    }

    [Fact]
    public async Task TheSwitchFollowsTheEffectiveValueSoItCanBeTurnedOnThenOff()
    {
        // The registry says off but Standing already says on (the first click took, the registry has not caught up).
        var service = new StandingService { Registry = false, Setting = true };
        var hotline = new FakeHotline(service.Answer);
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new SourcesViewModel(hotline, new FixedTime(Now), guard, () => TimeZoneInfo.Utc, new ServiceFeatures());
        await vm.LoadAsync(TestContext.Current.CancellationToken);
        Assert.Equal("Off", vm.Rows[0].State);
        Assert.Equal("Standing says on", vm.Rows[0].StateNote);
        Assert.Equal("Turn off", vm.Rows[0].ToggleLabel);

        await vm.SetEnabledAsync(vm.Rows[0]);
        Assert.Equal("Turn on", vm.Rows[0].ToggleLabel);
        await vm.SetEnabledAsync(vm.Rows[0]);
        Assert.Equal("Turn off", vm.Rows[0].ToggleLabel);

        Assert.Equal(2, service.StandingArgs.Count);
        Assert.Contains("\"value\":false", service.StandingArgs[0], StringComparison.Ordinal);
        Assert.Contains("\"value\":true", service.StandingArgs[1], StringComparison.Ordinal);
        Assert.Equal("", vm.Refusal);
    }

    [Fact]
    public async Task AChangeIsSentAtTheVersionTheScreenLoadedSoAnotherChangeIsAConflict()
    {
        var service = new StandingService { Registry = true };
        var hotline = new FakeHotline(service.Answer);
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new SourcesViewModel(hotline, new FixedTime(Now), guard, () => TimeZoneInfo.Utc, new ServiceFeatures());
        await vm.LoadAsync(TestContext.Current.CancellationToken);

        service.Version = 8; // Standing was changed elsewhere after this screen loaded.
        await vm.SetEnabledAsync(vm.Rows[0]);

        Assert.Equal("Standing changed since Board loaded it. Reload to see the current settings.", vm.Refusal);
        Assert.Empty(service.StandingArgs);
        Assert.Contains("\"base_version\":7", hotline.Sent.Single(s => s.Command == "standing.set").Args, StringComparison.Ordinal);

        // The reload that follows a refusal picks up version 8, so the next click is accepted.
        await vm.SetEnabledAsync(vm.Rows[0]);
        Assert.Contains("\"base_version\":8", hotline.Sent.Last(s => s.Command == "standing.set").Args, StringComparison.Ordinal);
        Assert.Single(service.StandingArgs);
        Assert.Equal("", vm.Refusal);
    }

    private const string Capped =
        """
        {"v":1,"id":"b-1","envelope":{"ok":true,"data":{"days":2,"time_zone":"UTC","cost_note":"n","cap_daily_tokens":3000000,"reserve_daily_tokens":500000,"items":[{"day":"2026-11-30","calls":1,"tokens_in":1,"tokens_out":1,"cache_read":0,"tokens_counted":2800000,"est_cost_usd":1.5,"by_preset":[]},{"day":"2026-12-01","calls":1,"tokens_in":1,"tokens_out":1,"cache_read":0,"tokens_counted":1000000,"est_cost_usd":0.5,"by_preset":[]}],"totals":{"calls":2,"tokens_in":2,"tokens_out":2,"cache_read":0,"tokens_counted":3800000,"est_cost_usd":2},"by_preset":[]},"warnings":[],"truncated":false}}
        """;

    private static async Task<(SourcesViewModel Vm, FakeHotline Hotline)> LoadedSources(string probeCase, ServiceFeatures? features = null)
    {
        var hotline = new FakeHotline(c => c switch
        {
            "sources.list" => Reply("sources.list", "three_sources"),
            "service.ping" => Reply("service.ping", "up"),
            "sources.probe" => Reply("sources.probe", probeCase),
            _ => throw new InvalidOperationException(c),
        });
        var vm = new SourcesViewModel(hotline, new FixedTime(Now), new HTierGuard(TimeProvider.System), () => TimeZoneInfo.Utc, features ?? new ServiceFeatures());
        await vm.LoadAsync(TestContext.Current.CancellationToken);
        return (vm, hotline);
    }

    // The "up" ping with its data changed, answering request b-1.
    private static HotlineReply EditedPing(Action<JsonObject> change)
    {
        var node = JsonNode.Parse(Reply("service.ping", "up").Body.Span)!;
        node["id"] = "b-1";
        change(node["envelope"]!["data"]!.AsObject());
        return Raw(node.ToJsonString());
    }

    private static JsonDocument Fixture(string name) =>
        JsonDocument.Parse(File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "hotline", name + ".json")));

    private static HotlineReply Reply(string file, string name)
    {
        using var fixture = Fixture(file);
        var c = fixture.RootElement.GetProperty("cases").EnumerateArray().Single(x => x.GetProperty("name").GetString() == name);
        return HotlineReply.Parse(Encoding.UTF8.GetBytes(c.GetProperty("reply").GetRawText()), c.GetProperty("request").GetProperty("id").GetString()!);
    }

    /// <summary>Answers each command from a function and records what was sent.</summary>
    private sealed class FakeHotline : IHotline
    {
        private readonly Func<string, string, HotlineReply> _answer;

        public FakeHotline(Func<string, HotlineReply> answer) => _answer = (command, _) => answer(command);

        public FakeHotline(Func<string, string, HotlineReply> answer) => _answer = answer;

        public List<(string Command, string Args)> Sent { get; } = [];

        public Task<HotlineReply> RequestAsync(string command, ReadOnlyMemory<byte> args, CancellationToken cancellationToken = default)
        {
            var text = Encoding.UTF8.GetString(args.Span);
            Sent.Add((command, text));
            return Task.FromResult(_answer(command, text));
        }
    }

    /// <summary>One source whose registry switch and Standing setting move as standing.set is applied.</summary>
    private sealed class StandingService
    {
        public long Version { get; set; } = 7;

        public bool Registry { get; set; }

        public bool? Setting { get; set; }

        public List<string> StandingArgs { get; } = [];

        public HotlineReply Answer(string command, string args) => command switch
        {
            "service.ping" => Raw(
                "{\"v\":1,\"id\":\"b-1\",\"envelope\":{\"ok\":true,\"data\":{\"service\":\"bureau\",\"state\":\"up\",\"reason\":null,\"version\":\"0.0.1\",\"build\":\"b\",\"protocol\":1,\"pid\":1,\"started_at\":\"2026-12-01T05:58:11.410000Z\",\"settings_version\":"
                + Version.ToString(System.Globalization.CultureInfo.InvariantCulture)
                + ",\"time_zone\":\"UTC\",\"text\":\"t\"},\"warnings\":[],\"truncated\":false}}"),
            "sources.list" => Raw(
                "{\"v\":1,\"id\":\"b-1\",\"envelope\":{\"ok\":true,\"data\":{\"items\":[{\"source_id\":\"fred\",\"name\":\"FRED\",\"publisher\":\"P\",\"source_tier\":1,\"licence\":\"custom\",\"attribution\":\"a\",\"enabled\":"
                + Json(Registry) + ",\"enabled_setting\":" + Json(Setting)
                + ",\"needs_key\":false,\"key_secret\":null,\"key_set\":null,\"needs_contact\":false,\"contact_set\":null,\"health\":\"green\",\"health_reason\":null,\"health_since\":null,\"last_success_at\":null,\"last_fetch_at\":null,\"last_outcome\":\"never\",\"last_error\":null}]},\"warnings\":[],\"truncated\":false}}"),
            "standing.set" => Set(args),
            _ => throw new InvalidOperationException(command),
        };

        private static string Json(bool? value) => value is { } v ? (v ? "true" : "false") : "null";

        private HotlineReply Set(string args)
        {
            using var request = JsonDocument.Parse(args);
            if (request.RootElement.GetProperty("base_version").GetInt64() != Version)
            {
                return Reply("standing.set", "someone_else_changed_it");
            }

            Setting = request.RootElement.GetProperty("changes")[0].GetProperty("value").GetBoolean();
            Version++;
            StandingArgs.Add(args);
            return Reply("standing.set", "two_changes");
        }
    }

    private static HotlineReply Raw(string json) => HotlineReply.Parse(Encoding.UTF8.GetBytes(json), "b-1");

    private sealed class FixedTime(DateTimeOffset now) : TimeProvider
    {
        public override DateTimeOffset GetUtcNow() => now;
    }
}
