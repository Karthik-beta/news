using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using NewsBoard.Core.Hotline;
using NewsBoard.Core.Shell;

namespace NewsBoard.Core.Tests;

#pragma warning disable CA2000 // The guard in each test is disposed by its using declaration; the analyzer cannot see through the helper.

/// <summary>The Start a run and Labelling view models against the frozen Hotline fixtures (contracts/hotline/fixtures).</summary>
public sealed class StartLabellingTests
{
    private static readonly DateTimeOffset Now = new(2026, 12, 1, 10, 0, 0, TimeSpan.Zero);

    private const string Form =
        """{"text":"2 questions: which deserved a page first?","questions":[{"a":{"story_id":81234,"title":"US consumer prices rose 2.4% in October","total":8.4},"b":{"story_id":81301,"title":"ECB holds rates at 2.0%","total":7.9}},{"a":{"story_id":81188,"title":"Weekly arXiv machine-learning digest","total":4.1},"b":{"story_id":81290,"title":"NASA Artemis schedule update","total":5.2}}]}""";

    [Fact]
    public void EveryPresetsEvalItemsAndEvalLabelReplyReadsIntoTheScreenTypes()
    {
        var presets = Reply("run.presets", "the_eleven_presets").Data.Deserialize(StartLabellingJson.Default.PresetsData);
        Assert.Equal(11, presets!.Items.Count);
        Assert.Equal(120, presets.Items[0].Args[0].DefaultValue.GetInt32());

        Assert.Equal(4, OkReplies("eval.items").Count(d => d.Deserialize(StartLabellingJson.Default.EvalItemsData) is not null));
        Assert.Equal(2, OkReplies("eval.label").Count(d => d.Deserialize(StartLabellingJson.Default.EvalLabelData) is not null));
    }

    [Fact]
    public async Task PresetsShowWhatTheyDoWithHeavyDueAndNextMarkers()
    {
        var hotline = new FakeHotline(c => Task.FromResult(c switch
        {
            "run.presets" => Reply("run.presets", "the_eleven_presets"),
            "status" => Reply("status", "busy_with_a_stalled_run_and_an_open_gate"),
            _ => throw new InvalidOperationException(c),
        }));
        using var guard = Guard(new ManualTime());
        var vm = new StartRunViewModel(hotline, new ManualTime(), guard, () => TimeZoneInfo.Utc);

        await vm.LoadAsync(TestContext.Current.CancellationToken);

        Assert.Equal("Times in UTC", vm.ZoneLine);
        Assert.Equal(11, vm.Rows.Count);
        var edition = Row(vm, "edition");
        Assert.Same(edition, vm.Selected);
        Assert.Equal("Heavy, Next 2 Dec 06:00", edition.Markers);
        Assert.Equal("Due", Row(vm, "frontpage").Markers);
        Assert.Equal("Due", Row(vm, "rollcall").Markers);
        Assert.Equal("Waits for your answers", Row(vm, "huddle").Markers);
        Assert.StartsWith("Writes pages. Publishes. Waits for you at Plan approval. Steps: Preflight, ", edition.Description, StringComparison.Ordinal);
        Assert.Equal("Start Edition", edition.StartName);
        Assert.Equal("Target (optional),Categories (optional),Review plan (optional)", string.Join(",", edition.Fields.Select(f => f.Label)));
        Assert.Equal("120", edition.Fields[0].Text);
        Assert.True(edition.Fields[2].IsCheck);
        Assert.Equal("Frontpage takes no arguments.", Row(vm, "frontpage").FieldsNote);
    }

    [Fact]
    public async Task AVisitThatChangesNothingKeepsTheRowsAndWhatWasTyped()
    {
        var hotline = Presets();
        using var guard = Guard(new ManualTime());
        var vm = new StartRunViewModel(hotline, new ManualTime(), guard, () => TimeZoneInfo.Utc);
        await vm.LoadAsync(TestContext.Current.CancellationToken);
        var rows = vm.Rows;
        vm.Selected!.Fields[0].Text = "40";

        await vm.LoadAsync(TestContext.Current.CancellationToken);

        Assert.Same(rows, vm.Rows);
        Assert.Equal("40", vm.Selected!.Fields[0].Text);
    }

    [Fact]
    public async Task StartSendsTheShownPresetWithFieldsAtTheirDefaultsLeftOut()
    {
        var time = new ManualTime();
        var hotline = Presets(("run.start", "frontpage_starts"));
        using var guard = Guard(time);
        var vm = new StartRunViewModel(hotline, time, guard, () => TimeZoneInfo.Utc);
        await vm.LoadAsync(TestContext.Current.CancellationToken);
        vm.Select(Row(vm, "frontpage"));

        await vm.StartAsync();
        Assert.DoesNotContain(hotline.Sent, s => s.Command == "run.start"); // Held for a second after the selection.

        time.Fire();
        await vm.StartAsync();

        AssertArgs("run.start", "frontpage_starts", hotline.Sent.Single(s => s.Command == "run.start").Args);
        Assert.Equal("Frontpage r_f4v8 started.", vm.Answer);
    }

    [Fact]
    public async Task AFieldOutOfRangeIsAFormErrorAndNothingIsSent()
    {
        var time = new ManualTime();
        var hotline = Presets(("run.start", "frontpage_starts"));
        using var guard = Guard(time);
        var vm = new StartRunViewModel(hotline, time, guard, () => TimeZoneInfo.Utc);
        await vm.LoadAsync(TestContext.Current.CancellationToken);
        time.Fire();

        vm.Selected!.Fields[0].Text = "5000";
        await vm.StartAsync();

        Assert.Equal("Enter a whole number from 1 to 1,000.", vm.Selected.Fields[0].Problem);
        Assert.True(vm.Selected.Fields[0].HasProblem);
        Assert.Equal("Check the fields marked below.", vm.Refusal);
        Assert.DoesNotContain(hotline.Sent, s => s.Command == "run.start");

        vm.Selected.Fields[0].Text = "40";
        vm.Selected.Fields[1].Text = "economy, science";
        vm.Selected.Fields[2].Checked = true;
        await vm.StartAsync();
        Assert.Equal(
            "{\"preset\":\"edition\",\"args\":{\"target\":40,\"categories\":[\"economy\",\"science\"],\"review_plan\":true}}",
            hotline.Sent.Single(s => s.Command == "run.start").Args);
    }

    [Fact]
    public async Task ABusyHeavySlotOffersAQueueAndQueueSendsTheSameStart()
    {
        var time = new ManualTime();
        var answers = new Queue<string>(["slot_busy_offers_a_queue", "audit_queued_behind_the_slot"]);
        var hotline = Presets(("run.start", null));
        hotline.Answer = (c, _) => c == "run.start" ? Task.FromResult(Reply("run.start", answers.Dequeue())) : null;
        using var guard = Guard(time);
        var vm = new StartRunViewModel(hotline, time, guard, () => TimeZoneInfo.Utc);
        await vm.LoadAsync(TestContext.Current.CancellationToken);
        vm.Select(Row(vm, "audit"));
        vm.Selected!.Fields[0].Text = "writer";
        vm.Selected.Fields[1].Text = "writer-v2";
        time.Fire();

        await vm.StartAsync();
        Assert.StartsWith("Edition r_a7k2 is writing pages", vm.Refusal, StringComparison.Ordinal);
        Assert.Equal("Queue Audit", vm.QueueName);

        // Queue sends the fields as shown at the click, not as they were when the offer came.
        vm.Selected.Fields[1].Text = "writer-v3";
        time.Fire();
        await vm.QueueAsync();

        var starts = hotline.Sent.Where(s => s.Command == "run.start").Select(s => s.Args).ToList();
        Assert.Equal("{\"preset\":\"audit\",\"args\":{\"suite\":\"writer\",\"prompt_version\":\"writer-v3\"},\"if_busy\":\"queue\"}", starts[1]);
        Assert.Equal("Audit r_q8d1 queued, position 1.", vm.Answer);
        Assert.False(vm.HasQueueOffer);
    }

    [Fact]
    public async Task StartDuringAnInFlightReloadSendsTheShownPresetOnceAndHoldsTheButtons()
    {
        var time = new ManualTime();
        var reload = new TaskCompletionSource<HotlineReply>();
        var start = new TaskCompletionSource<HotlineReply>();
        var loads = 0;
        var hotline = Presets();
        hotline.Answer = (c, _) => c switch
        {
            "run.presets" when ++loads > 1 => reload.Task,
            "run.start" => start.Task,
            _ => null,
        };
        using var guard = Guard(time);
        var vm = new StartRunViewModel(hotline, time, guard, () => TimeZoneInfo.Utc);
        await vm.LoadAsync(TestContext.Current.CancellationToken);
        vm.Select(Row(vm, "frontpage"));
        time.Fire();

        var loading = vm.LoadAsync(TestContext.Current.CancellationToken);
        var starting = vm.StartAsync();

        // Disarmed and disabled before the first await; a second click and a new selection change nothing sent.
        Assert.False(guard.IsArmed);
        Assert.False(vm.CanAct);
        time.Fire();
        Assert.False(vm.CanAct);
        await vm.StartAsync();
        vm.Select(Row(vm, "edition"));

        reload.SetResult(Reply("run.presets", "the_eleven_presets"));
        start.SetResult(Reply("run.start", "frontpage_starts"));
        await loading;
        await starting;

        AssertArgs("run.start", "frontpage_starts", hotline.Sent.Single(s => s.Command == "run.start").Args);
        Assert.Equal("Frontpage r_f4v8 started.", vm.Answer);
        Assert.Equal("edition", vm.Selected!.Id);
        Assert.False(guard.IsArmed); // The reload replaced what is shown: held again.
    }

    [Fact]
    public async Task AnOpenFormIsAnsweredWithItsRoundAndTheHashOfWhatIsShown()
    {
        var time = new ManualTime();
        var hotline = Presets(("form.submit", "calibration_answered"));
        var answered = false;
        hotline.Answer = (c, _) =>
        {
            answered |= c == "form.submit";
            return c switch
            {
                "status" => Task.FromResult(answered ? Reply("status", "idle") : StatusWithAForm()),
                "run.show" => Task.FromResult(Raw(RunShow(Form))),
                _ => null,
            };
        };
        using var guard = Guard(time);
        var vm = new StartRunViewModel(hotline, time, guard, () => TimeZoneInfo.Utc);
        await vm.LoadAsync(TestContext.Current.CancellationToken);
        Assert.Equal("Waits for your answers", Row(vm, "huddle").Markers);

        vm.Select(Row(vm, "huddle"));
        Assert.Equal("{\"run\":\"r_h5n3\"}", hotline.Sent.Single(s => s.Command == "run.show").Args);
        Assert.Equal("Huddle r_h5n3 waits for your answers", vm.FormTitle);
        Assert.Equal("Send answers for Huddle r_h5n3", vm.SendName);
        Assert.Equal("US consumer prices rose 2.4% in October,ECB holds rates at 2.0%", vm.FormQuestions[0].TitleA + "," + vm.FormQuestions[0].TitleB);

        vm.FormQuestions[0].PickA = true;
        vm.FormQuestions[0].Skip = false;
        vm.SearchConsole = "Impressions up 12% week on week.";
        time.Fire();
        await vm.SendFormAsync();

        Assert.True(GateHash.TryFormSha(Encoding.UTF8.GetBytes(Form), out var sha, out _));
        Assert.Equal(
            "{\"run\":\"r_h5n3\",\"form\":\"huddle.calibration\",\"round\":1,\"form_sha\":\"" + sha
            + "\",\"answer\":{\"labels\":[{\"a\":81234,\"b\":81301,\"winner\":\"a\"}],\"search_console\":\"Impressions up 12% week on week.\"}}",
            hotline.Sent.Single(s => s.Command == "form.submit").Args);
        Assert.Equal("Form huddle.calibration of r_h5n3 submitted; the run is running.", vm.Answer);
        Assert.False(vm.HasForm);

        // The status is read again after the answer, so the marker goes with the form.
        Assert.Equal(2, hotline.Sent.Count(s => s.Command == "status"));
        Assert.Equal("", Row(vm, "huddle").Markers);
    }

    [Fact]
    public async Task AChangedFormIsRefusedInWordsAndTheCurrentFormIsShownAgain()
    {
        var time = new ManualTime();
        var shows = 0;
        var hotline = Presets(("form.submit", "form_changed"));
        hotline.Answer = (c, _) => c switch
        {
            "status" => Task.FromResult(StatusWithAForm()),
            "run.show" => Task.FromResult(Raw(RunShow(++shows == 1 ? Form : Form.Replace("ECB", "Fed", StringComparison.Ordinal)))),
            _ => null,
        };
        using var guard = Guard(time);
        var vm = new StartRunViewModel(hotline, time, guard, () => TimeZoneInfo.Utc);
        await vm.LoadAsync(TestContext.Current.CancellationToken);
        vm.Select(Row(vm, "huddle"));
        time.Fire();

        await vm.SendFormAsync();

        Assert.Equal("The questions have changed since Board showed them. Open the run again to see the current form.", vm.Refusal);
        Assert.Equal(2, hotline.Sent.Count(s => s.Command == "run.show"));
        Assert.Equal("Fed holds rates at 2.0%", vm.FormQuestions[0].TitleB);
        Assert.False(guard.IsArmed);
    }

    [Fact]
    public async Task JudgeItemsShowOneAtATimeAndPLabelsTheShownItem()
    {
        var time = new ManualTime();
        var hotline = new FakeHotline(c => Task.FromResult(c == "eval.items" ? Reply("eval.items", "judge_items") : Reply("eval.label", "judge_pass")));
        using var guard = Guard(time);
        var vm = new LabellingViewModel(hotline, guard);

        await vm.LoadAsync(TestContext.Current.CancellationToken);

        Assert.Equal("{\"kind\":\"judge\",\"judge\":\"wrong_direction\",\"limit\":20}", hotline.Sent[0].Args);
        Assert.True(vm.IsJudge);
        Assert.Equal("Does the copy say a figure rose when the data shows it fell, or the reverse?", vm.Question);
        Assert.Equal("34 of 50 labelled, 12 waiting", vm.Progress);
        Assert.Equal("a12:7731", vm.ItemId);
        Assert.Equal("Annual inflation in America fell to 2.4% in October.", vm.ItemText);
        Assert.Equal("CPI-U, 12-month change: 2.4% (October 2026)\nCPI-U, 12-month change: 2.7% (September 2026)", vm.Facts);
        Assert.Equal("Pass a12:7731", vm.PassName);

        await vm.PressAsync('p');
        Assert.Single(hotline.Sent); // Held for a second after the item appeared.

        time.Fire();
        await vm.PressAsync('s'); // S is for pairs.
        await vm.PressAsync('p');

        AssertArgs("eval.label", "judge_pass", hotline.Sent[1].Args);
        Assert.Equal("Labelled a12:7731 (wrong_direction): 35 of 50.", vm.Answer);
        Assert.Equal("35 of 50 labelled, 11 waiting", vm.Progress);
        Assert.Equal("a12:7732", vm.ItemId);
        Assert.False(guard.IsArmed);

        await vm.PressAsync('p');
        Assert.Equal(2, hotline.Sent.Count); // A second press lands on the held next item, not unseen.
    }

    [Fact]
    public async Task PairsAreLabelledSameOrDifferentAndSkippingEveryItemSaysSo()
    {
        var time = new ManualTime();
        var hotline = new FakeHotline(c => Task.FromResult(c == "eval.items" ? Reply("eval.items", "pair_items") : Reply("eval.label", "pair_same")));
        using var guard = Guard(time);
        var vm = new LabellingViewModel(hotline, guard);

        await vm.ChooseAsync(LabellingViewModel.Sets[5]);
        Assert.Equal("{\"kind\":\"pair\",\"limit\":20}", hotline.Sent[0].Args);
        Assert.True(vm.IsPair);
        Assert.Equal("Do both describe the same story?", vm.Question);
        Assert.Equal("18 of 60 labelled, 40 waiting", vm.Progress);
        Assert.Equal("US consumer prices rose 2.4% in October", vm.PairA);
        Assert.Equal("US CPI: October 2026", vm.PairB);

        time.Fire();
        await vm.PressAsync('S');
        AssertArgs("eval.label", "pair_same", hotline.Sent[1].Args);

        time.Fire();
        await vm.PressAsync('k');
        Assert.Equal("eval.items,eval.label,eval.items,eval.items", string.Join(",", hotline.Sent.Select(s => s.Command)));
        Assert.False(vm.HasItem);
        Assert.Equal("Only skipped items are left in Story pairs. They come back when you open the set again.", vm.EmptyText);
    }

    [Fact]
    public async Task ALabelDuringAnInFlightLoadIsNotSent()
    {
        var time = new ManualTime();
        var pairs = new TaskCompletionSource<HotlineReply>();
        var loads = 0;
        var hotline = new FakeHotline(c => c != "eval.items" ? Task.FromResult(Reply("eval.label", "judge_pass"))
            : ++loads == 1 ? Task.FromResult(Reply("eval.items", "judge_items"))
            : pairs.Task);
        using var guard = Guard(time);
        var vm = new LabellingViewModel(hotline, guard);
        await vm.LoadAsync(TestContext.Current.CancellationToken);
        time.Fire();
        Assert.True(vm.CanAct);

        var choosing = vm.ChooseAsync(LabellingViewModel.Sets[5]);
        time.Fire();
        await vm.PressAsync('p');
        await vm.PressAsync('s');

        Assert.False(vm.CanAct);
        Assert.Equal("", vm.ItemId);
        Assert.DoesNotContain(hotline.Sent, s => s.Command == "eval.label");

        pairs.SetResult(Reply("eval.items", "pair_items"));
        await choosing;
        Assert.Equal("g3:2210", vm.ItemId);
        Assert.False(guard.IsArmed);
    }

    [Fact]
    public async Task TheSetCannotChangeWhileALabelIsInFlight()
    {
        var time = new ManualTime();
        var label = new TaskCompletionSource<HotlineReply>();
        var hotline = new FakeHotline(c => c == "eval.items" ? Task.FromResult(Reply("eval.items", "judge_items")) : label.Task);
        using var guard = Guard(time);
        var vm = new LabellingViewModel(hotline, guard);
        await vm.LoadAsync(TestContext.Current.CancellationToken);
        time.Fire();

        var labelling = vm.PressAsync('p');
        Assert.False(vm.CanChoose);
        await vm.ChooseAsync(LabellingViewModel.Sets[5]);
        Assert.Equal(LabellingViewModel.Sets[0], vm.Current);

        label.SetResult(Reply("eval.label", "judge_pass"));
        await labelling;

        Assert.True(vm.CanChoose);
        Assert.Equal("eval.items,eval.label", string.Join(",", hotline.Sent.Select(s => s.Command)));
        Assert.Equal("a12:7732", vm.ItemId);
    }

    [Fact]
    public async Task AJudgeWithNothingWaitingIsRefusedInTheServicesWords()
    {
        using var guard = Guard(new ManualTime());
        var hotline = new FakeHotline(_ => Task.FromResult(Reply("eval.items", "judge_not_found")));
        var vm = new LabellingViewModel(hotline, guard);

        await vm.ChooseAsync(LabellingViewModel.Sets[4]);

        Assert.Equal("{\"kind\":\"judge\",\"judge\":\"tone\",\"limit\":20}", hotline.Sent[0].Args);
        Assert.Equal("no judge output is waiting for tone", vm.Refusal);
        Assert.False(vm.HasItem);
    }

    // Without a synchronization context the guard arms inside ManualTime.Fire, so a test sees the hold end at once.
    private static HTierGuard Guard(TimeProvider time)
    {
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

    private static List<JsonElement> OkReplies(string file)
    {
        using var fixture = Fixture(file);
        return fixture.RootElement.GetProperty("cases").EnumerateArray()
            .Select(c => Reply(file, c.GetProperty("name").GetString()!))
            .Where(r => r.Ok)
            .Select(r => r.Data)
            .ToList();
    }

    private static PresetRow Row(StartRunViewModel vm, string id) => vm.Rows.Single(r => r.Id == id);

    // The presets and the busy status from the fixtures, then the named case for each other command.
    private static FakeHotline Presets(params (string Command, string? Case)[] cases) => new(c =>
    {
        if (c == "run.presets")
        {
            return Task.FromResult(Reply("run.presets", "the_eleven_presets"));
        }

        if (c == "status")
        {
            return Task.FromResult(Reply("status", "busy_with_a_stalled_run_and_an_open_gate"));
        }

        var name = cases.Single(x => x.Command == c).Case ?? throw new InvalidOperationException(c);
        return Task.FromResult(Reply(c, name));
    });

    private static HotlineReply StatusWithAForm()
    {
        using var fixture = Fixture("status");
        var reply = JsonNode.Parse(fixture.RootElement.GetProperty("cases").EnumerateArray()
            .Single(x => x.GetProperty("name").GetString() == "idle").GetProperty("reply").GetRawText())!;
        reply["envelope"]!["data"]!["waiting"] = JsonNode.Parse(
            """[{"kind":"form","run_id":"e4da3b7f-bbce-4345-9d77-2c5a8f1e6b64","short_id":"r_h5n3","preset":"huddle","since":"2026-12-01T08:00:00.000000Z","summary":{"text":"2 pairwise questions"},"gate":null,"paused_reason":null,"resume_at":null,"actions":["form.submit"]}]""");
        return HotlineReply.Parse(Encoding.UTF8.GetBytes(reply.ToJsonString()), reply["id"]!.GetValue<string>());
    }

    private static string RunShow(string form) =>
        "{\"v\":1,\"id\":\"b-1\",\"envelope\":{\"ok\":true,\"data\":{\"run\":{\"short_id\":\"r_h5n3\",\"preset\":\"huddle\"},\"steps\":["
        + "{\"seq\":1,\"id\":\"debrief\",\"kind\":\"code\",\"status\":\"done\",\"summary\":{\"text\":\"ok\"}},"
        + "{\"seq\":2,\"id\":\"calibration\",\"kind\":\"form\",\"status\":\"running\",\"summary\":{\"text\":\"2 pairwise questions\",\"round\":1,\"form\":"
        + form + "}}]},\"warnings\":[],\"truncated\":false}}";

    // What Board sent equals the fixture's request for that case, key order aside.
    private static void AssertArgs(string file, string name, string sent)
    {
        using var fixture = Fixture(file);
        var c = fixture.RootElement.GetProperty("cases").EnumerateArray().Single(x => x.GetProperty("name").GetString() == name);
        using var actual = JsonDocument.Parse(sent);
        Assert.True(JsonElement.DeepEquals(c.GetProperty("request").GetProperty("args"), actual.RootElement), sent);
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

    /// <summary>Answers each command and records what was sent; <see cref="Answer"/>, when set, is asked first.</summary>
    private sealed class FakeHotline(Func<string, Task<HotlineReply>> fallback) : IHotline
    {
        public Func<string, string, Task<HotlineReply>?>? Answer { get; set; }

        public List<(string Command, string Args)> Sent { get; } = [];

        public Task<HotlineReply> RequestAsync(string command, ReadOnlyMemory<byte> args, CancellationToken cancellationToken = default)
        {
            var text = Encoding.UTF8.GetString(args.Span);
            Sent.Add((command, text));
            return Answer?.Invoke(command, text) ?? fallback(command);
        }
    }

    /// <summary>A clock whose timers fire only when the test says, so the guard's one-second hold is observable.</summary>
    private sealed class ManualTime : TimeProvider
    {
        private readonly List<(TimerCallback Callback, object? State)> _timers = [];

        public override DateTimeOffset GetUtcNow() => Now;

        public override ITimer CreateTimer(TimerCallback callback, object? state, TimeSpan dueTime, TimeSpan period)
        {
            _timers.Add((callback, state));
            return new NoTimer();
        }

        public void Fire()
        {
            var due = _timers.ToList();
            _timers.Clear();
            foreach (var (callback, state) in due)
            {
                callback(state);
            }
        }

        private sealed class NoTimer : ITimer
        {
            public bool Change(TimeSpan dueTime, TimeSpan period) => true;

            public void Dispose() => GC.SuppressFinalize(this);

            public ValueTask DisposeAsync()
            {
                Dispose();
                return ValueTask.CompletedTask;
            }
        }
    }
}
