using System.Text;
using System.Text.Json;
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
        var vm = new SourcesViewModel(hotline, new FixedTime(Now), guard, () => TimeZoneInfo.Utc);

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
        Assert.Equal("no contact email is set\nLast fetch failed 30 Nov 21:14: 429 Too Many Requests", edgar.HealthDetail);
        Assert.Equal("26 Nov 04:12", edgar.LastSuccess);
        Assert.Equal("Contact email missing", edgar.Key);

        var bls = vm.Rows[2];
        Assert.Equal("Healthy", bls.Health);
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
        var none = new SourcesViewModel(new FakeHotline(c => c == "service.ping" ? Reply("service.ping", "up") : Reply("sources.list", "none_synced")), new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
        await none.LoadAsync(TestContext.Current.CancellationToken);
        Assert.Empty(none.Rows);
        Assert.StartsWith("No sources are registered", none.EmptyText, StringComparison.Ordinal);

        var down = new SourcesViewModel(new FakeHotline(_ => Reply("sources.list", "service_not_up")), new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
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
        var vm = new SourcesViewModel(hotline, new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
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
        var vm = new SourcesViewModel(hotline, new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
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
        Assert.Equal("Tokens counted per day, with no daily cap set", vm.ChartTitle);
        Assert.Equal("Mon 30 Nov,Tue 1 Dec", string.Join(",", vm.Bars.Select(b => b.Day)));
        Assert.All(vm.Bars, b => Assert.False(b.IsHighlight));
        Assert.Equal("edition,salvage,frontpage", string.Join(",", vm.Presets.Select(p => p.Name)));
        Assert.Equal("380,2,061,000,$13.10", vm.Presets[0].Calls + "," + vm.Presets[0].Tokens + "," + vm.Presets[0].Cost);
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
        var vm = new SourcesViewModel(hotline, new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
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
        var vm = new SourcesViewModel(hotline, new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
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
