using System.Collections.ObjectModel;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using NewsBoard.Core.Hotline;
using NewsBoard.Core.Shell;

namespace NewsBoard.Core.Tests;

/// <summary>The Runs view model against the frozen contract's run.list, run.show, run.cancel and service.log replies.</summary>
public sealed class RunsTests
{
    private static readonly DateTimeOffset Now = new(2026, 12, 1, 9, 0, 0, TimeSpan.Zero);

    // run.list has no stalled flag: the status board's (status.json running[0].stalled = true for r_a7k2) keeps a
    // stalled run out of the live colour and says so.
    [Fact]
    public async Task ARunTheStatusBoardCallsStalledReadsStalledNotRunning()
    {
        var ct = TestContext.Current.CancellationToken;
        var fixture = new BuiltInFixture();
        using var shell = new ShellViewModel(fixture, TimeProvider.System);
        await shell.RefreshAsync(ct);
        Assert.Contains("r_a7k2", shell.Desk.StalledRuns);

        var runs = new RunsViewModel(fixture, shell.Guard, TimeProvider.System, () => shell.Zone, [], [], [], [], () => shell.Desk.StalledRuns);
        await runs.RefreshAsync(ct);

        var edition = runs.Runs.Single(r => r.Id == "r_a7k2");
        Assert.Equal("Stalled", edition.Result);
        Assert.False(edition.IsRunning);
    }

    [Fact]
    public async Task TheListIsNewestFirstInFinishedStringsAndPagesOlder()
    {
        var (vm, hotline, _) = Make();
        hotline.Replies["run.list"] = Reply("run.list.json", "recent");
        await vm.RefreshAsync(TestContext.Current.CancellationToken);

        Assert.Equal(
            new RunRow[]
            {
                new RunRow("r_f4v8", "Frontpage r_f4v8", "08:40", "19 min", "171,000", "Waiting for approval", ""),
                new RunRow("r_h5n3", "Huddle r_h5n3", "07:58", "1 h 2 min", "0", "Waiting for approval", ""),
                new RunRow("r_a7k2", "Edition r_a7k2", "06:00", "2 h 59 min", "2,061,000", "Running", ""),
                new RunRow("r_s2p7", "Salvage r_s2p7", "29 Nov 20:02", "29 min", "508,000", "Succeeded", ""),
            },
            vm.Runs);
        Assert.Equal("-,-,live,-", string.Join(",", vm.Runs.Select(r => r.IsRunning ? "live" : "-")));
        Assert.Equal("Times in UTC", vm.ZoneLine);
        Assert.True(vm.HasOlder);
        Assert.Equal("""{"limit":100}""", hotline.Sent[^1].Args);

        hotline.Replies["run.list"] = Reply("run.list.json", "active_edition_only");
        await vm.LoadOlderAsync(TestContext.Current.CancellationToken);
        Assert.Equal(5, vm.Runs.Count);
        Assert.False(vm.HasOlder);
        using var args = JsonDocument.Parse(hotline.Sent[^1].Args);
        Assert.Equal("2026-11-29T20:02:11.000000Z|1679091c", args.RootElement.GetProperty("cursor").GetString());
    }

    [Fact]
    public async Task TheFirstLoadOpensTheNewestFailedRunWithItsReasonAndFigures()
    {
        var (vm, hotline, _) = Make();
        hotline.Replies["run.list"] = Reply("run.list.json", "recent_with_a_failure");
        hotline.Replies["run.show"] = Reply("run.show.json", "failed_flash");
        hotline.Replies["service.log"] = Reply("service.log.json", "nothing_new");
        await vm.RefreshAsync(TestContext.Current.CancellationToken);
        await vm.OpenFirstAsync(TestContext.Current.CancellationToken);

        Assert.Equal(new RunRow("r_z3t6", "Flash r_z3t6", "30 Nov 21:00", "14 min", "0", "", "Failed"), vm.Runs[3]);
        Assert.Equal(("run.show", """{"run":"r_z3t6"}"""), hotline.Sent.Single(s => s.Command == "run.show"));
        Assert.True(vm.HasFailure);
        Assert.Equal("source sec-edgar returned 429 for 3 attempts", vm.FailureReason);
        Assert.Equal("Took 14 min, 0 AI tokens", vm.Figures);
        Assert.False(vm.CanCancel);

        // Once a run is open, it stays the one shown.
        await vm.OpenFirstAsync(TestContext.Current.CancellationToken);
        Assert.Single(hotline.Sent, s => s.Command == "run.show");

        // Without a failure, the newest run.
        var (plain, plainHotline, _) = Make();
        plainHotline.Replies["run.list"] = Reply("run.list.json", "recent");
        plainHotline.Replies["run.show"] = Reply("run.show.json", "waiting_at_a_gate_with_a_preview");
        plainHotline.Replies["service.log"] = Reply("service.log.json", "nothing_new");
        await plain.RefreshAsync(TestContext.Current.CancellationToken);
        await plain.OpenFirstAsync(TestContext.Current.CancellationToken);
        Assert.Equal(("run.show", """{"run":"r_f4v8"}"""), plainHotline.Sent.Single(s => s.Command == "run.show"));
    }

    [Fact]
    public async Task AListTheServiceRefusesSaysWhyInWords()
    {
        var (vm, hotline, _) = Make();
        hotline.Replies["run.list"] = Reply("run.list.json", "service_not_up");
        await vm.RefreshAsync(TestContext.Current.CancellationToken);

        Assert.Empty(vm.Runs);
        Assert.Equal("The Bureau service is starting or waiting for the database; try again shortly.", vm.ListAnswer);
    }

    [Fact]
    public async Task OpeningARunShowsItsStepsAndItsOwnLogLinesAndHoldsCancel()
    {
        var (vm, hotline, time) = Make();
        hotline.Replies["run.show"] = Reply("run.show.json", "stalled_edition");
        hotline.Replies["service.log"] = Reply("service.log.json", "newest_lines");
        time.EndHold();
        Assert.True(vm.Guard.IsArmed);

        await vm.OpenAsync("r_a7k2", TestContext.Current.CancellationToken);

        Assert.True(vm.IsOpen);
        Assert.Equal("Edition r_a7k2", vm.Heading);
        Assert.Equal("Edition r_a7k2: step 7 of 11, Write pages, 41 of 120 done. Stalled: nothing reported for 41 minutes.", vm.Meta);
        Assert.Equal(
            new StepRow[]
            {
                new StepRow("Preflight", "Done", "", "4 s"),
                new StepRow("Discover due sources", "Done, 16 of 16", "", "7 min"),
                new StepRow("Write pages", "Running, 41 of 120, 2 failed", "", "1 h 48 min"),
                new StepRow("Render, check and repair", "Not started", "", ""),
            },
            vm.Steps);
        Assert.Equal(
            new LogRow[]
            {
                new LogRow("08:31", "", "r_a7k2 write: batch 41 of 120 done"),
                new LogRow("09:12", "Warning", "r_a7k2 has not reported for 41 minutes"),
            },
            vm.Log);
        Assert.True(vm.CanCancel);
        Assert.False(vm.HasWrap);
        Assert.False(vm.HasFailure);
        Assert.Equal("No Wrap yet: the service writes it when the run ends.", vm.WrapFacts);
        Assert.False(vm.Guard.IsArmed);
        Assert.Equal(("run.show", """{"run":"r_a7k2"}"""), hotline.Sent[0]);
    }

    [Fact]
    public async Task ARunWithoutATokenCountLeavesTheColumnEmpty()
    {
        var (vm, hotline, _) = Make();
        hotline.Replies["run.list"] = Edit(Reply("run.list.json", "recent"), reply =>
        {
            foreach (var item in reply["envelope"]!["data"]!["items"]!.AsArray())
            {
                item!.AsObject().Remove("tokens");
            }
        });
        await vm.RefreshAsync(TestContext.Current.CancellationToken);

        Assert.All(vm.Runs, r => Assert.Equal("", r.Tokens));
    }

    [Fact]
    public async Task TheAiCallsTabShowsTheNewestHundredAndSaysHowManyThereAre()
    {
        var (vm, hotline, _) = Make();
        hotline.Replies["service.log"] = Reply("service.log.json", "nothing_new");
        hotline.Replies["run.show"] = Reply("run.show.json", "stalled_edition");
        await vm.OpenAsync("r_a7k2", TestContext.Current.CancellationToken);

        Assert.Equal(100, vm.AiCalls.Count);
        Assert.Equal("Showing newest 100 of 380 AI calls.", vm.AiCallsNote);
        Assert.Equal(new AiCallRow("08:31", "A3", "opus", "4,400 in", "950 out", "Success", ""), vm.AiCalls[0]);

        // A run that made fewer than the cap says how many, and a call that did not succeed is bold words, not colour.
        hotline.Replies["run.show"] = Reply("run.show.json", "waiting_at_a_gate_with_a_preview");
        await vm.OpenAsync("r_f4v8", TestContext.Current.CancellationToken);
        Assert.Equal("2 AI calls.", vm.AiCallsNote);
        Assert.Equal(
            new AiCallRow[]
            {
                new AiCallRow("08:47", "A1", "sonnet", "4,800 in", "1,020 out", "Success", ""),
                new AiCallRow("08:46", "A1", "sonnet", "4,600 in", "990 out", "", "Error max turns"),
            },
            vm.AiCalls);

        hotline.Replies["run.show"] = Reply("run.show.json", "a_gate_answered_with_changes");
        await vm.OpenAsync("r_h5n3", TestContext.Current.CancellationToken);
        Assert.Equal("1 AI call.", vm.AiCallsNote);
    }

    [Fact]
    public async Task AServiceThatSendsNoAiCallsSaysSoAndAClosedRunClearsThem()
    {
        var (vm, hotline, _) = Make();
        hotline.Replies["service.log"] = Reply("service.log.json", "nothing_new");
        hotline.Replies["run.show"] = Edit(Reply("run.show.json", "stalled_edition"), reply => reply["envelope"]!["data"]!.AsObject().Remove("ai_calls"));
        await vm.OpenAsync("r_a7k2", TestContext.Current.CancellationToken);
        Assert.Empty(vm.AiCalls);
        Assert.Equal("AI calls are not available from this service.", vm.AiCallsNote);

        hotline.Replies["run.show"] = Edit(Reply("run.show.json", "stalled_edition"), reply => reply["envelope"]!["data"]!["ai_calls"] = JsonNode.Parse("""{"total":0,"items":[]}"""));
        await vm.OpenAsync("r_a7k2", TestContext.Current.CancellationToken);
        Assert.Equal("The run has made no AI calls.", vm.AiCallsNote);

        hotline.Replies["run.show"] = Reply("run.show.json", "stalled_edition");
        await vm.OpenAsync("r_a7k2", TestContext.Current.CancellationToken);
        Assert.Equal(100, vm.AiCalls.Count);
        hotline.Replies["run.show"] = Reply("run.show.json", "no_such_run");
        await vm.OpenAsync("r_zzzz", TestContext.Current.CancellationToken);
        Assert.Empty(vm.AiCalls);
        Assert.Equal("", vm.AiCallsNote);
    }

    [Fact]
    public async Task AnEndedRunShowsItsWrapAndAFailureItsReason()
    {
        var (vm, hotline, _) = Make();
        hotline.Replies["service.log"] = Reply("service.log.json", "nothing_new");
        var wrap = JsonNode.Parse(Reply("run.cancel.json", "cancelled_while_queued").GetProperty("envelope").GetProperty("data").GetProperty("wrap").GetRawText())!;

        hotline.Replies["run.show"] = WithRun(Reply("run.show.json", "stalled_edition"), "cancelled", wrap);
        await vm.OpenAsync("r_a7k2", TestContext.Current.CancellationToken);
        Assert.False(vm.CanCancel);
        Assert.True(vm.HasWrap);
        Assert.False(vm.HasFailure);
        Assert.Equal("Audit r_q8d1 was cancelled before it started.", vm.WrapText);
        Assert.Equal("Reason: cancelled by Board while queued", vm.WrapFacts);
        Assert.Equal("The service's recent log has no lines about this run.", vm.LogAnswer);

        wrap["status"] = "failed";
        wrap["reason"] = "Write pages: 3 batches failed after retries";
        wrap["tokens"] = JsonNode.Parse("""{"input":1204331,"output":52100,"cache_creation":0,"cache_read":980000}""");
        wrap["counts"] = JsonNode.Parse("""{"published":12,"queued_next":3}""");
        hotline.Replies["run.show"] = WithRun(Reply("run.show.json", "stalled_edition"), "failed", wrap);
        await vm.OpenAsync("r_a7k2", TestContext.Current.CancellationToken);
        Assert.True(vm.HasFailure);
        Assert.Equal("Write pages: 3 batches failed after retries", vm.FailureReason);
        Assert.Equal("Tokens: 1,204,331 input, 52,100 output, 980,000 cache read, 0 cache creation\nCounts: published 12, queued next 3", vm.WrapFacts);
    }

    [Fact]
    public async Task ARunTheServiceCannotFindClosesTheDetail()
    {
        var (vm, hotline, _) = Make();
        hotline.Replies["run.show"] = Reply("run.show.json", "no_such_run");
        await vm.OpenAsync("r_zzzz", TestContext.Current.CancellationToken);

        Assert.False(vm.IsOpen);
        Assert.Equal("", vm.Heading);
        Assert.Equal("no run r_zzzz", vm.Meta);
        Assert.Empty(vm.Steps);
    }

    [Fact]
    public async Task AReplyAboutAnotherRunIsRefusedInWords()
    {
        var (vm, hotline, _) = Make();
        hotline.Replies["run.show"] = Reply("run.show.json", "stalled_edition");
        hotline.Replies["service.log"] = Reply("service.log.json", "nothing_new");
        await vm.OpenAsync("r_f4v8", TestContext.Current.CancellationToken);

        Assert.False(vm.IsOpen);
        Assert.Equal("", vm.ShownRun);
        Assert.Equal("", vm.Heading);
        Assert.False(vm.CanCancel);
        Assert.Empty(vm.Steps);
        Assert.Equal("The service answered about r_a7k2 when Board asked for r_f4v8, so nothing is shown. Choose the run again or Refresh.", vm.Meta);
        Assert.DoesNotContain(hotline.Sent, s => s.Command == "service.log");

        // The run's uuid is the same run.
        hotline.Replies["run.show"] = Reply("run.show.json", "waiting_at_a_gate_with_a_preview");
        await vm.OpenAsync("c20ad4d7-6fe9-4b2d-8a0e-7f1b3d5c9e42", TestContext.Current.CancellationToken);
        Assert.Equal("Frontpage r_f4v8", vm.Heading);

        // The self-test's built-in answers are about the run asked for too.
        var builtIn = new BuiltInFixture();
        foreach (var run in (string[])["r_f4v8", "r_a7k2", "r_h5n3"])
        {
            var reply = await builtIn.RequestAsync("run.show", Encoding.UTF8.GetBytes("{\"run\":\"" + run + "\"}"), TestContext.Current.CancellationToken);
            Assert.Equal(run, reply.Data.GetProperty("run").GetProperty("short_id").GetString());
        }
    }

    [Fact]
    public async Task CancelIsSentOnceAndItsAnswerOrRefusalShowsInWords()
    {
        var (vm, hotline, _) = Make();
        hotline.Replies["run.list"] = Reply("run.list.json", "recent");
        hotline.Replies["run.show"] = Reply("run.show.json", "stalled_edition");
        hotline.Replies["service.log"] = Reply("service.log.json", "newest_lines");
        hotline.Replies["run.cancel"] = Reply("run.cancel.json", "running_run_is_stopping");
        await vm.OpenAsync("r_a7k2", TestContext.Current.CancellationToken);

        await vm.CancelAsync("r_a7k2", TestContext.Current.CancellationToken);
        Assert.Equal("r_a7k2 is stopping; it ends cancelled when its work has stopped.", vm.Answer);
        Assert.Equal("", vm.AnswerStrong);
        Assert.Single(hotline.Sent, s => s.Command == "run.cancel");
        Assert.Contains(("run.cancel", """{"run":"r_a7k2"}"""), hotline.Sent);
        Assert.Equal(4, vm.Runs.Count);

        hotline.Replies["run.show"] = Reply("run.show.json", "waiting_at_a_gate_with_a_preview");
        hotline.Replies["run.cancel"] = Reply("run.cancel.json", "wrong_state");
        await vm.OpenAsync("r_f4v8", TestContext.Current.CancellationToken);
        await vm.CancelAsync("r_f4v8", TestContext.Current.CancellationToken);
        Assert.Equal("", vm.Answer);
        Assert.Equal("r_f4v8 is waiting_approval; run.cancel does not apply", vm.AnswerStrong);
    }

    [Fact]
    public async Task CancelWhileTheNextRunIsLoadingSendsNothing()
    {
        var (vm, hotline, time) = Make();
        hotline.Replies["run.show"] = Reply("run.show.json", "stalled_edition");
        hotline.Replies["service.log"] = Reply("service.log.json", "newest_lines");
        hotline.Replies["run.cancel"] = Reply("run.cancel.json", "running_run_is_stopping");
        await vm.OpenAsync("r_a7k2", TestContext.Current.CancellationToken);
        time.EndHold();
        Assert.True(vm.CanCancel);
        Assert.True(vm.Guard.IsArmed);

        // Karthik selects the next run; its run.show has not answered, so the detail on screen is still r_a7k2's.
        hotline.Replies["run.show"] = Reply("run.show.json", "waiting_at_a_gate_with_a_preview");
        var hold = new TaskCompletionSource();
        hotline.Hold = hold;
        var opening = vm.OpenAsync("r_f4v8", TestContext.Current.CancellationToken);
        Assert.False(vm.CanCancel);
        Assert.False(vm.Guard.IsArmed);
        Assert.Equal("r_a7k2", vm.ShownRun);

        await vm.CancelAsync("r_f4v8", TestContext.Current.CancellationToken);
        await vm.CancelAsync(vm.ShownRun, TestContext.Current.CancellationToken);
        Assert.DoesNotContain(hotline.Sent, s => s.Command == "run.cancel");
        Assert.Equal("The run on screen changed, so nothing was sent.", vm.AnswerStrong);

        hold.SetResult();
        await opening;
        Assert.Equal("r_f4v8", vm.ShownRun);
        Assert.Equal("Frontpage r_f4v8", vm.Heading);
        Assert.True(vm.CanCancel);
    }

    [Fact]
    public async Task ALogThatCannotBeReadLeavesTheDetailAndCancel()
    {
        var (vm, hotline, _) = Make();
        hotline.Replies["run.show"] = Reply("run.show.json", "stalled_edition");
        hotline.Broken.Add("service.log");
        await vm.OpenAsync("r_a7k2", TestContext.Current.CancellationToken);

        Assert.True(vm.IsOpen);
        Assert.Equal("Edition r_a7k2", vm.Heading);
        Assert.True(vm.CanCancel);
        Assert.Equal(4, vm.Steps.Count);
        Assert.Empty(vm.Log);
        Assert.Equal("The pipe broke.", vm.LogAnswer);
    }

    private static (RunsViewModel Vm, FakeHotline Hotline, HeldTime Time) Make()
    {
        // Without a UI context the guard arms on the timer's own call, as in ShellTests.
        var context = SynchronizationContext.Current;
        SynchronizationContext.SetSynchronizationContext(null);
        var time = new HeldTime();
#pragma warning disable CA2000 // The guard's only timer never fires on its own.
        var guard = new HTierGuard(time);
#pragma warning restore CA2000
        SynchronizationContext.SetSynchronizationContext(context);
        var hotline = new FakeHotline();
        var vm = new RunsViewModel(hotline, guard, time, () => TimeZoneInfo.Utc, new ObservableCollection<RunRow>(), new ObservableCollection<StepRow>(), new ObservableCollection<LogRow>(), new ObservableCollection<AiCallRow>());
        return (vm, hotline, time);
    }

    private static JsonElement Reply(string file, string name)
    {
        using var fixture = JsonDocument.Parse(File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "hotline", file)));
        return fixture.RootElement.GetProperty("cases").EnumerateArray()
            .Single(c => c.GetProperty("name").GetString() == name)
            .GetProperty("reply").Clone();
    }

    // A reply with a change applied to its JSON.
    private static JsonElement Edit(JsonElement reply, Action<JsonNode> change)
    {
        var node = JsonNode.Parse(reply.GetRawText())!;
        change(node);
        using var document = JsonDocument.Parse(node.ToJsonString());
        return document.RootElement.Clone();
    }

    // A run.show reply with the run's status and Wrap replaced.
    private static JsonElement WithRun(JsonElement reply, string status, JsonNode wrap)
    {
        var node = JsonNode.Parse(reply.GetRawText())!;
        var data = node["envelope"]!["data"]!;
        data["run"]!["status"] = status;
        data["wrap"] = wrap.DeepClone();
        using var document = JsonDocument.Parse(node.ToJsonString());
        return document.RootElement.Clone();
    }

    /// <summary>Answers each command with the reply the test set, and records what was sent.</summary>
    private sealed class FakeHotline : IHotline
    {
        public Dictionary<string, JsonElement> Replies { get; } = [];

        public List<(string Command, string Args)> Sent { get; } = [];

        /// <summary>Commands whose pipe breaks.</summary>
        public HashSet<string> Broken { get; } = [];

        /// <summary>When set, the next run.show waits for it.</summary>
        public TaskCompletionSource? Hold { get; set; }

        public async Task<HotlineReply> RequestAsync(string command, ReadOnlyMemory<byte> args, CancellationToken cancellationToken = default)
        {
            Sent.Add((command, Encoding.UTF8.GetString(args.Span)));
            if (command == "run.show" && Hold is { } hold)
            {
                Hold = null;
                await hold.Task;
            }

            if (Broken.Contains(command))
            {
                throw new IOException("The pipe broke.");
            }

            var reply = Replies[command];
            return HotlineReply.Parse(Encoding.UTF8.GetBytes(reply.GetRawText()), reply.GetProperty("id").GetString()!);
        }
    }

    /// <summary>A fixed clock whose one-second hold ends only when the test says so.</summary>
    private sealed class HeldTime : TimeProvider
    {
        private TimerCallback? _callback;
        private object? _state;

        public override DateTimeOffset GetUtcNow() => Now;

        public override ITimer CreateTimer(TimerCallback callback, object? state, TimeSpan dueTime, TimeSpan period)
        {
            _callback = callback;
            _state = state;
            return new Idle();
        }

        public void EndHold() => _callback?.Invoke(_state);

        private sealed class Idle : ITimer
        {
            public bool Change(TimeSpan dueTime, TimeSpan period) => true;

            public void Dispose()
            {
            }

            public ValueTask DisposeAsync() => ValueTask.CompletedTask;
        }
    }
}
