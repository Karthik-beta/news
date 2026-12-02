using System.Text;
using System.Text.Json;
using NewsBoard.Core.Hotline;
using NewsBoard.Core.Shell;

namespace NewsBoard.Core.Tests;

#pragma warning disable CA2000 // The guard in each test is disposed by its using declaration; the analyzer cannot see through the helper.

/// <summary>The Home versions and Docker view models against the frozen Hotline fixtures (contracts/hotline/fixtures).</summary>
public sealed class HomeDockerTests
{
    private static readonly DateTimeOffset Now = new(2026, 12, 1, 10, 0, 0, TimeSpan.Zero);
    private static readonly int[] Curations = [14, 13, 12];
    private static readonly int[] OtherCurations = [20, 19];
    private static readonly string[] OtherRefusals = ["api_origin_not_set", "write_api_changed_underneath", "service_not_up"];

    [Fact]
    public void EveryDockerAndRollbackReplyReadsIntoItsType()
    {
        Assert.Equal(2, CountOk("docker.status", r => Assert.NotNull(r.Data.Deserialize(HomeDockerJson.Default.DockerStatusData))));
        Assert.Equal(1, CountOk("docker.start", r => Assert.Equal("news-otel", r.Data.Deserialize(HomeDockerJson.Default.ContainerData)!.Name)));
        Assert.Equal(1, CountOk("docker.stop", r => Assert.Equal("exited", r.Data.Deserialize(HomeDockerJson.Default.ContainerData)!.State)));
        Assert.Equal(2, CountOk("home.rollback", r => Assert.NotNull(r.Data.Deserialize(HomeDockerJson.Default.RollbackData))));
        Assert.Equal(2, CountOk("home.list", r => Assert.Equal(r.Data.GetProperty("items").GetArrayLength(), r.Data.Deserialize(HomeDockerJson.Default.HomeListData)!.Items.Count)));
    }

    [Fact]
    public async Task ContainersShowStateHealthAndOnlyManagedOnesCanBeChanged()
    {
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new DockerViewModel(new FakeHotline(_ => Reply("docker.status", "engine_up")), new FixedTime(Now), guard, () => TimeZoneInfo.Utc);

        await vm.LoadAsync(TestContext.Current.CancellationToken);

        Assert.Equal("Docker is reachable.", vm.EngineLine);
        Assert.Equal("Times in UTC", vm.ZoneLine);
        Assert.Equal("news-postgres,news-otel,news-dynamodb,shorts-clickhouse-1", string.Join(",", vm.Rows.Select(r => r.Container)));

        var postgres = vm.Rows[0];
        Assert.Equal("PostgreSQL,Running,Healthy", postgres.Role + "," + postgres.State + "," + postgres.Health);
        Assert.True(postgres.IsRunning && postgres.IsHealthy);
        Assert.NotEqual("", postgres.Started);
        Assert.Equal("Stop news-postgres", postgres.ActionName);
        Assert.Equal("Stop news-postgres?", postgres.ConfirmTitle);
        Assert.True(postgres.Stops);
        Assert.True(postgres.CanAct(true, false));
        Assert.False(postgres.CanAct(false, false));
        Assert.False(postgres.CanAct(true, true));

        var otel = vm.Rows[1];
        Assert.Equal("Stopped,No health check,", otel.State + "," + otel.Health + "," + otel.Started);
        Assert.False(otel.IsRunning || otel.IsHealthy);
        Assert.Equal("Start news-otel", otel.ActionName);
        Assert.False(otel.Stops);
        Assert.True(otel.CanAct(true, false));

        var dynamo = vm.Rows[2];
        Assert.Equal("Missing", dynamo.State);
        Assert.False(dynamo.CanAct(true, false));
        Assert.StartsWith("The container does not exist", dynamo.Note, StringComparison.Ordinal);

        var shared = vm.Rows[3];
        Assert.Equal("ClickHouse (shared),Unhealthy", shared.Role + "," + shared.Health);
        Assert.True(shared.IsRunning);
        Assert.False(shared.IsHealthy);
        Assert.False(shared.CanAct(true, false));
        Assert.StartsWith("Shared with other projects", shared.Note, StringComparison.Ordinal);
    }

    [Fact]
    public async Task AStoppedEngineIsSaidInWordsAndAServiceThatIsNotUpIsRefused()
    {
        using var guard = new HTierGuard(TimeProvider.System);
        var stopped = new DockerViewModel(new FakeHotline(_ => Reply("docker.status", "engine_stopped")), new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
        await stopped.LoadAsync(TestContext.Current.CancellationToken);
        Assert.Equal("Docker is not reachable: Kiri is stopped", stopped.EngineLine);
        Assert.Empty(stopped.Rows);
        Assert.Equal("", stopped.EmptyText);

        var down = new DockerViewModel(new FakeHotline(_ => Reply("docker.status", "service_not_up")), new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
        await down.LoadAsync(TestContext.Current.CancellationToken);
        Assert.Equal("The Bureau service is starting or waiting for the database; try again shortly.", down.Refusal);

        var missing = new DockerViewModel(new FakeHotline(_ => Reply("docker.status", "not_ready")), new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
        await missing.LoadAsync(TestContext.Current.CancellationToken);
        Assert.Equal("Docker is not installed", missing.Refusal);
    }

    [Fact]
    public async Task StartAndStopSendTheShownContainersNameThenReload()
    {
        var hotline = new FakeHotline(c => c switch
        {
            "docker.status" => Reply("docker.status", "engine_up"),
            "docker.start" => Reply("docker.start", "started"),
            "docker.stop" => Reply("docker.stop", "stopped"),
            _ => throw new InvalidOperationException(c),
        });
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new DockerViewModel(hotline, new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
        await vm.LoadAsync(TestContext.Current.CancellationToken);

        await vm.Rows[1].ActAsync();
        Assert.Equal("{\"container\":\"news-otel\"}", hotline.Sent.Single(s => s.Command == "docker.start").Args);
        Assert.Equal("news-otel started.", vm.Answer);
        Assert.Equal("docker.status,docker.start,docker.status", string.Join(",", hotline.Sent.Select(s => s.Command)));
        Assert.False(vm.IsBusy);

        await vm.Rows[0].ActAsync();
        Assert.Equal("{\"container\":\"news-postgres\"}", hotline.Sent.Single(s => s.Command == "docker.stop").Args);
        Assert.Equal("news-otel stopped.", vm.Answer);
    }

    [Fact]
    public async Task ARefusedChangeShowsTheServicesWordsAndNoAnswer()
    {
        var hotline = new FakeHotline(c => c == "docker.status" ? Reply("docker.status", "engine_up") : Reply("docker.stop", "no_such_container"));
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new DockerViewModel(hotline, new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
        await vm.LoadAsync(TestContext.Current.CancellationToken);

        await vm.Rows[0].ActAsync();

        Assert.Equal("no container news-dynamodb", vm.Refusal);
        Assert.Equal("", vm.Answer);
        Assert.False(vm.IsBusy);
    }

    [Fact]
    public async Task ARowThatBoardDoesNotManageSendsNothing()
    {
        var hotline = new FakeHotline(_ => Reply("docker.status", "engine_up"));
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new DockerViewModel(hotline, new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
        await vm.LoadAsync(TestContext.Current.CancellationToken);

        await vm.Rows[3].ActAsync();
        await vm.Rows[2].ActAsync();

        Assert.Equal("docker.status", string.Join(",", hotline.Sent.Select(s => s.Command)));
    }

    [Fact]
    public async Task AnActionDuringAnInFlightLoadIsDisarmedAtOnceAndNamesTheRowThatWasShown()
    {
        var hotline = new FakeHotline(c => c switch
        {
            "docker.status" => Reply("docker.status", "engine_up"),
            "docker.start" => Reply("docker.start", "started"),
            _ => throw new InvalidOperationException(c),
        });
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new DockerViewModel(hotline, new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
        await vm.LoadAsync(TestContext.Current.CancellationToken);
        var shown = vm.Rows[1];

        // A reload is in flight and will replace every row with an empty list.
        var late = hotline.HoldNext("docker.status");
        var load = vm.LoadAsync(TestContext.Current.CancellationToken);
        Assert.False(load.IsCompleted);

        var change = shown.ActAsync();

        // Disarmed before the request went anywhere (the fake answers at once, so the busy flag is already clear).
        Assert.False(guard.IsArmed);
        Assert.Equal("{\"container\":\"news-otel\"}", hotline.Sent.Single(s => s.Command == "docker.start").Args);

        late.SetResult(Reply("docker.status", "engine_stopped"));
        await load;
        await change;

        Assert.Empty(vm.Rows);
        Assert.False(guard.IsArmed);
        Assert.False(vm.IsBusy);
        Assert.Single(hotline.Sent, s => s.Command == "docker.start");
    }

    [Fact]
    public async Task OnlyOneChangeIsInFlightAtATime()
    {
        var hotline = new FakeHotline(c => c switch
        {
            "docker.status" => Reply("docker.status", "engine_up"),
            "docker.start" => Reply("docker.start", "started"),
            "docker.stop" => Reply("docker.stop", "stopped"),
            _ => throw new InvalidOperationException(c),
        });
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new DockerViewModel(hotline, new FixedTime(Now), guard, () => TimeZoneInfo.Utc);
        await vm.LoadAsync(TestContext.Current.CancellationToken);

        var gate = hotline.HoldNext("docker.start");
        var first = vm.Rows[1].ActAsync();
        Assert.True(vm.IsBusy);
        Assert.False(vm.Rows[0].CanAct(true, vm.IsBusy));

        await vm.Rows[0].ActAsync();
        Assert.DoesNotContain(hotline.Sent, s => s.Command == "docker.stop");

        gate.SetResult(Reply("docker.start", "started"));
        await first;
        Assert.False(vm.IsBusy);
    }

    [Fact]
    public async Task HomeVersionsSaysTheServiceCannotListThemWhenItLacksTheCommands()
    {
        var hotline = new FakeHotline(_ => throw new InvalidOperationException("nothing is asked of a service without home.list"));
        using var guard = new HTierGuard(TimeProvider.System);
        var features = new ServiceFeatures();
        features.Update(["home.rollback", "status"]);
        var vm = new HomeVersionsViewModel(hotline, guard, new FixedTime(Now), () => TimeZoneInfo.Utc, features);

        await vm.LoadAsync(TestContext.Current.CancellationToken);

        Assert.Empty(vm.Rows);
        Assert.True(vm.HasUnavailable);
        Assert.Contains("not available from this service", vm.Unavailable, StringComparison.Ordinal);
        Assert.Empty(hotline.Sent);
    }

    [Fact]
    public async Task HomeVersionsListsTheCurationsWithTheirDateRunAndLiveMarker()
    {
        var hotline = new FakeHotline(_ => Reply("home.list", "three_newest"));
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new HomeVersionsViewModel(hotline, guard, new FixedTime(Now), () => TimeZoneInfo.Utc, new ServiceFeatures());

        await vm.LoadAsync(TestContext.Current.CancellationToken);

        Assert.Equal("""{"limit":100}""", hotline.Sent.Single().Args);
        Assert.Equal("Curation v13,Curation v12,Curation v11", string.Join(",", vm.Rows.Select(r => r.Title)));
        Assert.Equal("Live,,", string.Join(",", vm.Rows.Select(r => r.State)));
        Assert.Equal("28 Nov 06:31,25 Nov 06:44,22 Nov 09:20", string.Join(",", vm.Rows.Select(r => r.Published)));
        Assert.Equal("Frontpage r_c3m1,A run that is no longer kept,Saved outside a run", string.Join(",", vm.Rows.Select(r => r.MadeBy)));
        Assert.Equal("opus,opus,Not recorded", string.Join(",", vm.Rows.Select(r => r.Curator)));
        Assert.Equal("13 curation versions; v13 is live. Showing the newest 3.", vm.Summary);

        // The note and the disabled button go away once there are rows.
        Assert.False(vm.HasUnavailable);
        Assert.Equal("", vm.Unavailable);
        Assert.Equal("", vm.EmptyText);

        // Roll back is as built: never the live row, only while armed and idle.
        Assert.False(vm.Rows[0].CanAct(true, false));
        Assert.True(vm.Rows[1].CanAct(true, false));
        Assert.False(vm.Rows[1].CanAct(false, false));
    }

    [Fact]
    public async Task NoRollBackIsOfferedWhileTheListIsBeingReadAndAChangedCommandListReloadsIt()
    {
        var hotline = new FakeHotline(_ => Reply("home.list", "three_newest"));
        using var guard = new HTierGuard(TimeProvider.System);
        var features = new ServiceFeatures();
        var vm = new HomeVersionsViewModel(hotline, guard, new FixedTime(Now), () => TimeZoneInfo.Utc, features);
        await vm.LoadAsync(TestContext.Current.CancellationToken);
        Assert.False(vm.IsBusy);

        // A reload with the reply still out: the old rows cannot be rolled back to.
        var gate = hotline.HoldNext("home.list");
        var reload = vm.LoadAsync(TestContext.Current.CancellationToken);
        Assert.True(vm.IsBusy);
        Assert.False(vm.Rows[1].CanAct(true, vm.IsBusy));
        gate.SetResult(Reply("home.list", "three_newest"));
        await reload;
        Assert.False(vm.IsBusy);

        // The first ping says the service has no home.list: the list is dropped for the note, without a request.
        var sent = hotline.Sent.Count;
        features.Update(["status"]);
        Assert.Empty(vm.Rows);
        Assert.True(vm.HasUnavailable);
        Assert.Equal(sent, hotline.Sent.Count);

        // A ping that changes nothing does not reload; one that restores both commands does.
        features.Update(["status"]);
        Assert.Equal(sent, hotline.Sent.Count);
        features.Update(["home.list", "home.rollback"]);
        Assert.Equal(sent + 1, hotline.Sent.Count);
        Assert.False(vm.HasUnavailable);
    }

    [Fact]
    public async Task HomeVersionsSaysSoWhenNothingWasPublishedAndWhyWhenTheServiceRefuses()
    {
        using var guard = new HTierGuard(TimeProvider.System);
        var none = new HomeVersionsViewModel(new FakeHotline(_ => Reply("home.list", "none_published")), guard, new FixedTime(Now), () => TimeZoneInfo.Utc, new ServiceFeatures());
        await none.LoadAsync(TestContext.Current.CancellationToken);
        Assert.Empty(none.Rows);
        Assert.Equal("No curation has been published yet.", none.EmptyText);
        Assert.Equal("", none.Summary);
        Assert.False(none.HasUnavailable);

        var down = new HomeVersionsViewModel(new FakeHotline(_ => Reply("home.list", "service_not_up")), guard, new FixedTime(Now), () => TimeZoneInfo.Utc, new ServiceFeatures());
        await down.LoadAsync(TestContext.Current.CancellationToken);
        Assert.Empty(down.Rows);
        Assert.Equal("The Bureau service is starting or waiting for the database; try again shortly.", down.Refusal);
        Assert.False(down.HasUnavailable);
    }

    [Fact]
    public async Task ARolledBackListedCurationBecomesLiveAndKeepsItsDetails()
    {
        var hotline = new FakeHotline(c => c == "home.list" ? Reply("home.list", "three_newest") : Reply("home.rollback", "rolled_back"));
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new HomeVersionsViewModel(hotline, guard, new FixedTime(Now), () => TimeZoneInfo.Utc, new ServiceFeatures());
        await vm.LoadAsync(TestContext.Current.CancellationToken);

        await vm.Rows[1].ActAsync();

        Assert.Equal("""{"version":12}""", hotline.Sent[^1].Args);
        Assert.Equal(",Live,", string.Join(",", vm.Rows.Select(r => r.State)));
        Assert.Equal("25 Nov 06:44", vm.Rows[1].Published);
        Assert.Equal("A run that is no longer kept", vm.Rows[1].MadeBy);
        Assert.True(vm.Rows[0].CanAct(true, false));
    }

    [Fact]
    public async Task RollingBackSendsTheShownVersionAndMarksTheNewLiveOne()
    {
        var hotline = new FakeHotline(_ => Reply("home.rollback", "rolled_back"));
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new HomeVersionsViewModel(hotline, guard, new FixedTime(Now), () => TimeZoneInfo.Utc, new ServiceFeatures());
        vm.Show(Curations, 13);
        Assert.Equal("Live", vm.Rows[1].State);
        Assert.False(vm.Rows[1].CanAct(true, false));
        var row = vm.Rows[2];
        Assert.Equal("Roll back to curation v12", row.ActionName);
        Assert.Equal("Roll back to curation v12?", row.ConfirmTitle);
        Assert.True(row.CanAct(true, false));

        await row.ActAsync();

        Assert.Equal("{\"version\":12}", hotline.Sent.Single().Args);
        Assert.Equal("Curation v12 is live again.", vm.Answer);
        Assert.Equal("Live", vm.Rows[2].State);
        Assert.Equal("", vm.Rows[1].State);
        Assert.False(vm.IsBusy);
    }

    [Fact]
    public async Task TheLiveVersionIsNeverSentAndARefusalIsShownInWords()
    {
        var hotline = new FakeHotline(_ => Reply("home.rollback", "no_such_version"));
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new HomeVersionsViewModel(hotline, guard, new FixedTime(Now), () => TimeZoneInfo.Utc, new ServiceFeatures());
        vm.Show(Curations, 13);

        await vm.Rows[1].ActAsync();
        Assert.Empty(hotline.Sent);

        await vm.Rows[0].ActAsync();
        Assert.Equal("no curation version 99", vm.Refusal);
        Assert.Equal("", vm.Answer);
        Assert.Equal("Curation v14,Curation v13,Curation v12", string.Join(",", vm.Rows.Select(r => r.Title)));

        foreach (var name in OtherRefusals)
        {
            var again = new HomeVersionsViewModel(new FakeHotline(_ => Reply("home.rollback", name)), guard, new FixedTime(Now), () => TimeZoneInfo.Utc, new ServiceFeatures());
            again.Show(Curations, 13);
            await again.Rows[0].ActAsync();
            Assert.NotEqual("", again.Refusal);
        }
    }

    [Fact]
    public async Task ARollbackDuringAnInFlightRefreshIsDisarmedAtOnceAndNamesTheRowThatWasShown()
    {
        var hotline = new FakeHotline(_ => Reply("home.rollback", "rolled_back"));
        using var guard = new HTierGuard(TimeProvider.System);
        var vm = new HomeVersionsViewModel(hotline, guard, new FixedTime(Now), () => TimeZoneInfo.Utc, new ServiceFeatures());
        vm.Show(Curations, 13);
        var shown = vm.Rows[2];

        var gate = hotline.HoldNext("home.rollback");
        var change = shown.ActAsync();

        Assert.False(guard.IsArmed);
        Assert.True(vm.IsBusy);
        Assert.False(vm.Rows[0].CanAct(true, vm.IsBusy));

        // The list is replaced while the request is out; a second click on the old row sends nothing.
        vm.Show(OtherCurations, 20);
        await shown.ActAsync();
        Assert.Single(hotline.Sent);
        Assert.Equal("{\"version\":12}", hotline.Sent[0].Args);

        gate.SetResult(Reply("home.rollback", "rolled_back"));
        await change;
        Assert.False(vm.IsBusy);
    }

    [Fact]
    public void TheShellHoldsBothScreensOnOneGuard()
    {
        using var shell = new ShellViewModel(new FakeHotline(_ => throw new InvalidOperationException()), TimeProvider.System);
        Assert.Same(shell.Guard, shell.Docker.Guard);
        Assert.Same(shell.Guard, shell.HomeVersions.Guard);
    }

    private static int CountOk(string file, Action<HotlineReply> check)
    {
        using var fixture = Fixture(file);
        var ok = 0;
        foreach (var c in fixture.RootElement.GetProperty("cases").EnumerateArray())
        {
            var reply = Reply(file, c.GetProperty("name").GetString()!);
            if (reply.Error is null)
            {
                ok++;
                check(reply);
            }
        }

        return ok;
    }

    private static JsonDocument Fixture(string name) =>
        JsonDocument.Parse(File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "hotline", name + ".json")));

    private static HotlineReply Reply(string file, string name)
    {
        using var fixture = Fixture(file);
        var c = fixture.RootElement.GetProperty("cases").EnumerateArray().Single(x => x.GetProperty("name").GetString() == name);
        return HotlineReply.Parse(Encoding.UTF8.GetBytes(c.GetProperty("reply").GetRawText()), c.GetProperty("request").GetProperty("id").GetString()!);
    }

    /// <summary>Answers each command from a function, records what was sent, and can hold one call until released.</summary>
    private sealed class FakeHotline(Func<string, HotlineReply> answer) : IHotline
    {
        private string? _holdCommand;
        private TaskCompletionSource<HotlineReply>? _hold;

        public List<(string Command, string Args)> Sent { get; } = [];

        /// <summary>The next call of <paramref name="command"/> waits for the returned source.</summary>
        public TaskCompletionSource<HotlineReply> HoldNext(string command)
        {
            _holdCommand = command;
            _hold = new TaskCompletionSource<HotlineReply>(TaskCreationOptions.RunContinuationsAsynchronously);
            return _hold;
        }

        public Task<HotlineReply> RequestAsync(string command, ReadOnlyMemory<byte> args, CancellationToken cancellationToken = default)
        {
            Sent.Add((command, Encoding.UTF8.GetString(args.Span)));
            if (command == _holdCommand && _hold is { } held)
            {
                _holdCommand = null;
                _hold = null;
                return held.Task;
            }

            return Task.FromResult(answer(command));
        }
    }

    private sealed class FixedTime(DateTimeOffset now) : TimeProvider
    {
        public override DateTimeOffset GetUtcNow() => now;
    }
}
