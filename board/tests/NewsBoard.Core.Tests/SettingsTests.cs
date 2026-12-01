using System.Globalization;
using System.Text;
using System.Text.Json;
using NewsBoard.Core.Hotline;
using NewsBoard.Core.Shell;

namespace NewsBoard.Core.Tests;

#pragma warning disable CA2000 // The guard in each test is disposed by its using declaration; the analyzer cannot see through the helper.

/// <summary>The Settings view model against the frozen Hotline fixtures (contracts/hotline/fixtures).</summary>
public sealed class SettingsTests
{
    private static readonly DateTimeOffset Now = new(2026, 12, 1, 10, 0, 0, TimeSpan.Zero);

    [Fact]
    public void TheStandingAndLogFixturesReadIntoTheScreensTypes()
    {
        var standing = Reply("recorded/standing.get", "quiet_hours_keys").Data.Deserialize(SettingsJson.Default.StandingData);
        Assert.NotNull(standing);
        Assert.Equal(7, standing.Version);
        Assert.Equal(
            "quiet_hours.ai_slots,quiet_hours.enabled,quiet_hours.end,quiet_hours.mode,quiet_hours.start",
            string.Join(",", standing.Items.Select(i => i.Key)));
        Assert.Equal("dont_start,reduced", string.Join(",", standing.Items[3].Choices!));
        Assert.Equal(32, standing.Items[0].Max);

        var log = Reply("service.log", "newest_lines").Data.Deserialize(SettingsJson.Default.ServiceLogData);
        Assert.NotNull(log);
        Assert.Equal(2000, log.LastSeq);
        Assert.Equal(3, log.Items.Count);
        Assert.Equal("warn", log.Items[2].Level);
    }

    [Fact]
    public async Task LoadShowsStandingSchedulesServiceAndLogInWords()
    {
        var service = new Service();
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new SettingsViewModel(new FakeHotline(service.Answer), new FixedTime(Now), guard, () => TimeZoneInfo.Utc);

        await vm.LoadAsync(TestContext.Current.CancellationToken);

        Assert.Equal("", vm.Refusal);
        Assert.Equal(
            "chief.stall_minutes,quiet_hours.enabled,quiet_hours.mode,quota.bureau_daily_tokens,rota.time_zone",
            string.Join(",", vm.Settings.Select(r => r.Key)));
        Assert.Equal("Default 30, from 1 to 240", vm.Settings[0].Detail);
        Assert.Equal("Default dont_start, one of dont_start, reduced", vm.Settings[2].Detail);
        Assert.Equal("Default none", vm.Settings[3].Detail);
        Assert.True(vm.Settings[1].IsBool);
        Assert.True(vm.Settings[1].BoolValue);
        Assert.Equal("Value of chief.stall_minutes", vm.Settings[0].ValueName);

        var schedule = Assert.Single(vm.Schedules);
        Assert.Equal("frontpage-evening", schedule.Id);
        Assert.Equal("Preset frontpage", schedule.Summary);
        Assert.Equal("0 18 */2 * *", schedule.Cron);
        Assert.True(schedule.Enabled);
        Assert.Equal("Cron lines run in Asia/Kolkata", vm.ScheduleZoneLine);

        Assert.Equal("Bureau service up", vm.ServiceLine);
        Assert.Equal("Version 0.0.1, build 0.0.1+8631d29, started 05:58, Standing version 7", vm.ServiceDetail);
        Assert.Equal("08:31,08:52,09:12", string.Join(",", vm.Log.Select(l => l.Time)));
        Assert.Equal("Info,Info,Warning", string.Join(",", vm.Log.Select(l => l.Level)));
        Assert.Equal("r_a7k2 has not reported for 41 minutes", vm.Log[2].Message);
        Assert.Equal("", vm.LogNote);
        Assert.False(vm.HasChanges);
        Assert.Equal("service.ping,standing.get,service.log", string.Join(",", service.Sent.Select(s => s.Command)));
    }

    [Fact]
    public async Task SaveSendsOnlyChangedKeysTypedAtTheLoadedVersionThenReloads()
    {
        var service = new Service();
        var time = new ManualTime();
        using var guard = Armable(time);
        var vm = new SettingsViewModel(new FakeHotline(service.Answer), time, guard, () => TimeZoneInfo.Utc);
        await vm.LoadAsync(TestContext.Current.CancellationToken);
        time.Advance(HTierGuard.Hold);
        Assert.False(vm.CanSave);

        vm.Settings[0].ValueText = "45";
        vm.Settings[1].BoolValue = false;
        vm.Settings[3].ValueText = "2000000";
        vm.Settings[3].ValueText = ""; // back to the original (empty), so not a change

        Assert.True(vm.HasChanges);
        Assert.True(vm.CanSave);
        Assert.Equal("Save 2 changed settings", vm.SaveName);
        var reloadDuringSave = true;
        service.OnSet = () =>
        {
            reloadDuringSave = vm.CanReload;
            return (guard.IsArmed, vm.CanSave);
        };

        await vm.SaveAsync();

        Assert.Equal(
            "{\"base_version\":7,\"changes\":[{\"key\":\"chief.stall_minutes\",\"value\":45},{\"key\":\"quiet_hours.enabled\",\"value\":false}]}",
            service.Sent.Single(s => s.Command == "standing.set").Args);
        // The action was disabled and the guard disarmed before the request went out, and the screen reloaded after.
        Assert.Equal((false, false), service.SeenDuringSet);
        Assert.False(reloadDuringSave);
        Assert.True(vm.CanReload);
        Assert.Equal("service.ping,standing.get,service.log,standing.set,service.ping,standing.get,service.log", string.Join(",", service.Sent.Select(s => s.Command)));
        Assert.Equal(Reply("standing.set", "two_changes").Data.GetProperty("text").GetString(), vm.Answer);
        Assert.Equal("", vm.Refusal);
        Assert.False(vm.HasChanges);
        Assert.False(vm.CanSave);
    }

    [Fact]
    public async Task AScheduleEditIsSentAsTheWholeScheduleValue()
    {
        var service = new Service();
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new SettingsViewModel(new FakeHotline(service.Answer), new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
        await vm.LoadAsync(TestContext.Current.CancellationToken);

        vm.Schedules[0].Cron = "30 6 * * *";
        vm.Schedules[0].Enabled = false;
        await vm.SaveAsync();

        Assert.Equal(
            "{\"base_version\":7,\"changes\":[{\"key\":\"schedules.frontpage-evening\",\"value\":{\"preset\":\"frontpage\",\"args\":{},\"cron\":\"30 6 * * *\",\"enabled\":false}}]}",
            service.Sent.Single(s => s.Command == "standing.set").Args);
    }

    [Fact]
    public async Task AChangeMadeElsewhereIsAConflictThatKeepsTheEditsAndSendsTheLoadedVersion()
    {
        var service = new Service();
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new SettingsViewModel(new FakeHotline(service.Answer), new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
        await vm.LoadAsync(TestContext.Current.CancellationToken);
        vm.Settings[0].ValueText = "45";

        service.Version = 8; // Standing was changed elsewhere after this screen loaded.
        await vm.SaveAsync();

        Assert.Equal("Standing changed since Board loaded it. Reload to see the current settings.", vm.Refusal);
        Assert.Equal("", vm.Answer);
        Assert.Contains("\"base_version\":7", service.Sent.Single(s => s.Command == "standing.set").Args, StringComparison.Ordinal);
        // No re-read between the load and the send, and nothing re-read after the refusal: the edits are still there.
        Assert.Equal("service.ping,standing.get,service.log,standing.set", string.Join(",", service.Sent.Select(s => s.Command)));
        Assert.True(vm.HasChanges);
        Assert.Equal("45", vm.Settings[0].ValueText);

        // Saving again at the same version is refused again; Reload picks up version 8 and drops the edit.
        await vm.SaveAsync();
        Assert.Equal(2, service.Sent.Count(s => s.Command == "standing.set"));
        await vm.LoadAsync(TestContext.Current.CancellationToken);
        Assert.False(vm.HasChanges);
        vm.Settings[0].ValueText = "50";
        await vm.SaveAsync();
        Assert.Contains("\"base_version\":8", service.Sent.Last(s => s.Command == "standing.set").Args, StringComparison.Ordinal);
        Assert.Equal("", vm.Refusal);
    }

    [Fact]
    public async Task TheVersionTheSaveCreatedIsKeptSoAFailedReReadCannotCauseAFalseConflict()
    {
        var service = new Service();
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new SettingsViewModel(new FakeHotline(service.Answer), new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
        await vm.LoadAsync(TestContext.Current.CancellationToken);
        vm.Settings[0].ValueText = "45";

        service.FailReads = true;
        await vm.SaveAsync();
        Assert.Equal("The pipe closed.", vm.Refusal);

        service.FailReads = false;
        vm.Settings[0].ValueText = "50";
        await vm.SaveAsync();

        Assert.Contains("\"base_version\":8", service.Sent.Last(s => s.Command == "standing.set").Args, StringComparison.Ordinal);
        Assert.Equal("", vm.Refusal);
    }

    [Fact]
    public async Task ValuesThatCannotBeSentAreRefusedUnderTheirFieldAndNothingGoesOut()
    {
        var service = new Service();
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new SettingsViewModel(new FakeHotline(service.Answer), new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
        await vm.LoadAsync(TestContext.Current.CancellationToken);

        vm.Settings[0].ValueText = "forty";
        vm.Schedules[0].Cron = "0 18 *";
        await vm.SaveAsync();

        Assert.True(vm.Settings[0].HasError);
        Assert.Equal("Enter a whole number, such as 45.", vm.Settings[0].Error);
        Assert.StartsWith("A schedule has five fields", vm.Schedules[0].Error, StringComparison.Ordinal);
        Assert.Equal("Fix the values marked in the lists first. Nothing was sent.", vm.Refusal);
        Assert.DoesNotContain(service.Sent, s => s.Command == "standing.set");

        vm.Settings[0].ValueText = "45";
        Assert.False(vm.Settings[0].HasError);
    }

    [Fact]
    public async Task AServiceThatIsNotUpIsRefusedInWordsAndALogErrorOnlyEmptiesTheLog()
    {
        using var guard = new HTierGuard(TimeProvider.System);
        var down = new SettingsViewModel(new FakeHotline(c => c == "service.ping" ? Reply("service.ping", "up") : Reply("standing.get", "service_not_up")), new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
        await down.LoadAsync(TestContext.Current.CancellationToken);
        Assert.Equal("The Bureau service is starting or waiting for the database; try again shortly.", down.Refusal);
        Assert.Empty(down.Settings);

        var service = new Service();
        var noLog = new SettingsViewModel(
            new FakeHotline((c, a) => c == "service.log" ? Reply("service.log", "limit_too_big") : service.Answer(c, a)),
            new FixedTime(Now),
            guard,
            () => TimeZoneInfo.Utc);
        await noLog.LoadAsync(TestContext.Current.CancellationToken);
        Assert.Equal("", noLog.Refusal);
        Assert.NotEmpty(noLog.Settings);
        Assert.Empty(noLog.Log);
        Assert.StartsWith("service.log: invalid args", noLog.LogNote, StringComparison.Ordinal);
    }

    [Fact]
    public void ThemeNotificationsAndWindowPlacementStayOnThisLaptop()
    {
        using var guard = new HTierGuard(TimeProvider.System);
        var store = new MemoryLocalStore();
        var vm = new SettingsViewModel(new FakeHotline(_ => throw new InvalidOperationException()), new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
        vm.UseStore(store);
        Assert.Equal("system", vm.Theme);
        Assert.False(vm.IsWindowPlacementForgotten);
        Assert.Equal("Gates waiting,Run failed,Run finished,Credential warnings,Service state", string.Join(",", vm.Notifications.Select(n => n.Title)));
        Assert.All(vm.Notifications, n => Assert.True(n.IsOn));

        vm.SetTheme("dark");
        vm.SetTheme("neon"); // not a theme: ignored
        vm.Notifications[1].IsOn = false;
        store.Save(SettingsViewModel.WindowPlacementKey, "1,2,3,4,normal");

        var again = new SettingsViewModel(new FakeHotline(_ => throw new InvalidOperationException()), new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
        again.UseStore(store);
        Assert.Equal("dark", again.Theme);
        Assert.False(again.Notifications[1].IsOn);
        Assert.True(again.Notifications[0].IsOn);

        again.ForgetWindowPlacement();
        Assert.True(again.IsWindowPlacementForgotten);
        Assert.Null(store.Load(SettingsViewModel.WindowPlacementKey));
        Assert.StartsWith("The saved window position is forgotten", again.Answer, StringComparison.Ordinal);
    }

    private static HTierGuard Armable(ManualTime time)
    {
        // Without a UI context the guard arms on the timer's own call, so the test can see it at once.
        var context = SynchronizationContext.Current;
        SynchronizationContext.SetSynchronizationContext(null);
        try
        {
            return new HTierGuard(time);
        }
        finally
        {
            SynchronizationContext.SetSynchronizationContext(context);
        }
    }

    private static JsonDocument Fixture(string name) =>
        JsonDocument.Parse(File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "hotline", name + ".json")));

    private static HotlineReply Reply(string file, string name)
    {
        using var fixture = Fixture(file);
        var c = fixture.RootElement.GetProperty("cases").EnumerateArray().Single(x => x.GetProperty("name").GetString() == name);
        return HotlineReply.Parse(Encoding.UTF8.GetBytes(c.GetProperty("reply").GetRawText()), c.GetProperty("request").GetProperty("id").GetString()!);
    }

    private static HotlineReply Raw(string json) => HotlineReply.Parse(Encoding.UTF8.GetBytes(json), "b-1");

    /// <summary>Answers each command from a function and records what was sent.</summary>
    private sealed class FakeHotline : IHotline
    {
        private readonly Func<string, string, HotlineReply> _answer;

        public FakeHotline(Func<string, HotlineReply> answer) => _answer = (command, _) => answer(command);

        public FakeHotline(Func<string, string, HotlineReply> answer) => _answer = answer;

        public Task<HotlineReply> RequestAsync(string command, ReadOnlyMemory<byte> args, CancellationToken cancellationToken = default) =>
            Task.FromResult(_answer(command, Encoding.UTF8.GetString(args.Span)));
    }

    /// <summary>A Bureau with six Standing keys, one of them a schedule, at a version that standing.set checks.</summary>
    private sealed class Service
    {
        public long Version { get; set; } = 7;

        public List<(string Command, string Args)> Sent { get; } = [];

        public Func<(bool Armed, bool CanSave)>? OnSet { get; set; }

        public (bool Armed, bool CanSave) SeenDuringSet { get; private set; }

        public bool FailReads { get; set; }

        public HotlineReply Answer(string command, string args)
        {
            Sent.Add((command, args));
            if (FailReads && command != "standing.set")
            {
                throw new IOException("The pipe closed.");
            }

            return command switch
            {
                "service.ping" => Reply("service.ping", "up"),
                "service.log" => Reply("service.log", "newest_lines"),
                "standing.get" => Raw(StandingJson()),
                "standing.set" => Set(args),
                _ => throw new InvalidOperationException(command),
            };
        }

        private HotlineReply Set(string args)
        {
            SeenDuringSet = OnSet?.Invoke() ?? default;
            using var request = JsonDocument.Parse(args);
            if (request.RootElement.GetProperty("base_version").GetInt64() != Version)
            {
                return Reply("standing.set", "someone_else_changed_it");
            }

            Version++;
            return Reply("standing.set", "two_changes");
        }

        private string StandingJson() =>
            "{\"v\":1,\"id\":\"b-1\",\"envelope\":{\"ok\":true,\"data\":{\"version\":" + Version.ToString(CultureInfo.InvariantCulture)
            + ",\"created_at\":\"2026-12-01T09:00:00Z\",\"items\":["
            + "{\"key\":\"chief.stall_minutes\",\"value\":30,\"default\":30,\"is_set\":false,\"type\":\"integer\",\"doc\":\"Minutes without a report before a run is called stalled\",\"choices\":null,\"min\":1,\"max\":240},"
            + "{\"key\":\"quiet_hours.enabled\",\"value\":true,\"default\":false,\"is_set\":true,\"type\":\"boolean\",\"doc\":\"Quiet hours on or off\",\"choices\":null,\"min\":null,\"max\":null},"
            + "{\"key\":\"quiet_hours.mode\",\"value\":\"dont_start\",\"default\":\"dont_start\",\"is_set\":false,\"type\":\"enum\",\"doc\":\"What quiet hours do to heavy starts\",\"choices\":[\"dont_start\",\"reduced\"],\"min\":null,\"max\":null},"
            + "{\"key\":\"quota.bureau_daily_tokens\",\"value\":null,\"default\":null,\"is_set\":false,\"type\":\"tokens\",\"doc\":\"Cap on Bureau's own tokens per local day (null: no cap)\",\"choices\":null,\"min\":null,\"max\":null},"
            + "{\"key\":\"rota.time_zone\",\"value\":\"Asia/Kolkata\",\"default\":\"Asia/Kolkata\",\"is_set\":false,\"type\":\"time_zone\",\"doc\":\"Time zone of every schedule\",\"choices\":null,\"min\":null,\"max\":null},"
            + "{\"key\":\"schedules.frontpage-evening\",\"value\":{\"preset\":\"frontpage\",\"args\":{},\"cron\":\"0 18 */2 * *\",\"enabled\":true},\"default\":null,\"is_set\":true,\"type\":\"schedule\",\"doc\":\"A Rota schedule\",\"choices\":null,\"min\":null,\"max\":null}"
            + "]},\"warnings\":[],\"truncated\":false}}";
    }

    private sealed class FixedTime(DateTimeOffset now) : TimeProvider
    {
        public override DateTimeOffset GetUtcNow() => now;
    }

    /// <summary>A clock tests move by hand.</summary>
    private sealed class ManualTime : TimeProvider
    {
        private readonly List<ManualTimer> _timers = [];
        private DateTimeOffset _now = Now;

        public override DateTimeOffset GetUtcNow() => _now;

        public override ITimer CreateTimer(TimerCallback callback, object? state, TimeSpan dueTime, TimeSpan period)
        {
            var timer = new ManualTimer(this, callback, state);
            timer.Change(dueTime, period);
            _timers.Add(timer);
            return timer;
        }

        public void Advance(TimeSpan by)
        {
            _now += by;
            foreach (var timer in _timers.Where(t => t.Due <= _now).ToList())
            {
                timer.Fire();
            }
        }

        private sealed class ManualTimer(ManualTime time, TimerCallback callback, object? state) : ITimer
        {
            public DateTimeOffset Due { get; private set; } = DateTimeOffset.MaxValue;

            public bool Change(TimeSpan dueTime, TimeSpan period)
            {
                Due = dueTime == Timeout.InfiniteTimeSpan ? DateTimeOffset.MaxValue : time._now + dueTime;
                return true;
            }

            public void Fire()
            {
                Due = DateTimeOffset.MaxValue;
                callback(state);
            }

            public void Dispose() => Due = DateTimeOffset.MaxValue;

            public ValueTask DisposeAsync()
            {
                Dispose();
                return ValueTask.CompletedTask;
            }
        }
    }
}
