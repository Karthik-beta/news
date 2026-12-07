using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using NewsBoard.Core.Desk;
using NewsBoard.Core.Hotline;
using NewsBoard.Core.Shell;

namespace NewsBoard.Core.Tests;

#pragma warning disable CA2000 // The guard lives as long as the view model it is given to.

/// <summary>
/// The Desk against the contract fixtures' afternoon (contracts/hotline/fixtures, through <see cref="BuiltInFixture"/>):
/// attention order, the gate hash, approve-and-next, refusals and the high-tier guard.
/// </summary>
public sealed class DeskTests
{
    // gate.approve.json: the fixture gate's subject_sha, which Board must recompute from summary and preview.
    private const string FixtureSha = "de786c5e9f49c26edac9ad697c11dc0e9965a58aa4619974c7cf6f74d6d7b941";

    // status.json, a_frontpage_gate_with_the_four_views: the gate's preview names the draft's hash and four views.
    private const string PreviewCase = "a_frontpage_gate_with_the_four_views";
    private const string PreviewSha = "5d2a9f0c7e41b8a63c1f0e9d4b7a2c85f3e6d1a09b8c7e4f2a5d3c6b1e0f9a74";

    [Fact]
    public async Task TheInboxIsInAttentionOrder()
    {
        var desk = Desk(new Scripted(), Always());
        await desk.RefreshAsync(TestContext.Current.CancellationToken);

        string[] expected =
            [
                "heading:needs", "gate:r_f4v8:publish:1", "form:r_h5n3", "failed:r_z3t6", "credential:bls-api-key",
                "credential:bea-api-key", "credential:openalex-api-key", "heading:running", "running:r_a7k2", "heading:lineup",
                "queued:r_q8d1", "queued:r_k9c4", "heading:recent", "recent:r_s2p7",
            ];
        Assert.Equal(expected, desk.Rows.Select(r => r.Key));
        Assert.Equal("6 waiting, oldest gate first", desk.Rows[0].Line);
        Assert.All(desk.Rows.Where(r => r.Kind is InboxKind.Gate or InboxKind.Form or InboxKind.Failure or InboxKind.Credential), r => Assert.True(r.NeedsYou));
        Assert.DoesNotContain(desk.Rows, r => r.NeedsYou && r.Kind is InboxKind.Running or InboxKind.Queued or InboxKind.Recent or InboxKind.Heading);

        var gate = desk.Rows[1];
        Assert.Equal("Frontpage r_f4v8", gate.Title);
        Assert.Equal("20 min", gate.When);
        var running = desk.Rows.Single(r => r.Kind == InboxKind.Running);
        Assert.StartsWith("Stalled in Write pages, no sign of life for ", running.Line, StringComparison.Ordinal);
        Assert.Equal("", running.Live);
        Assert.Equal(41.0 / 120, running.Progress, 6);
    }

    [Fact]
    public async Task ARunThatIsNotStalledSaysRunningInTheLiveColour()
    {
        var hotline = new Scripted();
        hotline.Change("status", data => data["running"]![0]!["stalled"] = false);
        var desk = Desk(hotline, Always());
        await desk.RefreshAsync(TestContext.Current.CancellationToken);

        var running = desk.Rows.Single(r => r.Kind == InboxKind.Running);
        Assert.Equal("Running. ", running.Live);
        Assert.Equal("Write pages, 41 of 120", running.Line);
        Assert.Contains("Running. Write pages, 41 of 120", running.Spoken, StringComparison.Ordinal);
    }

    [Fact]
    public async Task TheFirstLoadShowsTheOldestGateBoundToTheFixtureHash()
    {
        var desk = Desk(new Scripted(), Always());
        await desk.RefreshAsync(TestContext.Current.CancellationToken);

        Assert.True(desk.IsGateDetail);
        Assert.Same(desk.Rows[1], desk.Selected);
        Assert.True(desk.Selected!.IsSelected);
        Assert.Contains(FixtureSha, desk.HashLine, StringComparison.Ordinal);
        Assert.Equal("Frontpage r_f4v8, gate publish", desk.DetailHeading);
        Assert.Contains("subject_hash: abf9378b2c4a42536f776673618244177a8b466f678e5bd5edb080af96dcb01f", desk.SubjectText, StringComparison.Ordinal);
        Assert.Contains("2026/11/ecb-rate-decision-november-2026", desk.SubjectText, StringComparison.Ordinal);
        Assert.Equal("1 gate open.", desk.GateCountLine);
        Assert.True(desk.CanDecide);
    }

    [Fact]
    public async Task APlanWithNothingToWriteIsReadInWordsAndKeepsEveryFieldItsAnswerCovers()
    {
        var hotline = new Scripted();
        hotline.Reply("status", "a_catchup_plan_with_nothing_to_write");
        var desk = Desk(hotline, Always());
        await desk.RefreshAsync(TestContext.Current.CancellationToken);

        Assert.True(desk.IsPlanDetail);
        Assert.True(desk.NothingToWrite);
        Assert.Equal("Approve and end the run", desk.ApproveLabel);
        Assert.True(desk.CanDecide);
        Assert.StartsWith("Nothing to write. No story could be planned: 9 stories were skipped", desk.DetailBody, StringComparison.Ordinal);
        Assert.Contains("\nChunks: 0.", desk.DetailBody, StringComparison.Ordinal);
        Assert.Contains("\nEstimated tokens: not known yet.", desk.DetailBody, StringComparison.Ordinal);
        Assert.Contains("\n4 stories skipped: no data points yet (cb-fed has no rate series source yet). For example policy:fed:2026-10-28.", desk.DetailBody, StringComparison.Ordinal);
        Assert.EndsWith("Approving ends the run without writing anything.", desk.DetailBody, StringComparison.Ordinal);
        Assert.DoesNotContain("subject_hash", desk.DetailBody, StringComparison.Ordinal);
        Assert.DoesNotContain("whole_subject", desk.DetailBody, StringComparison.Ordinal);

        // The hash still covers every field, and each is one tick away: raw only on request, `text` included.
        Assert.False(desk.ShowRawSubject);
        desk.ShowRaw = true;
        Assert.True(desk.ShowRawSubject);
        Assert.Contains("text: Catchup: 0 pages in 0 chunks of 3.", desk.SubjectText, StringComparison.Ordinal);
        Assert.Contains("estimated_tokens: null", desk.SubjectText, StringComparison.Ordinal);
        Assert.Contains("whole_subject: false", desk.SubjectText, StringComparison.Ordinal);
        Assert.StartsWith("Answer bound to 82705f049688d16813a940237b2ae309486e9d650c92bde913042cf8510ae04c", desk.HashLine, StringComparison.Ordinal);
    }

    [Fact]
    public async Task AGateThatIsNotAPlanStillListsItsFieldsAndApprovesAndGoesToNext()
    {
        var desk = Desk(new Scripted(), Always());
        await desk.RefreshAsync(TestContext.Current.CancellationToken);

        Assert.False(desk.IsPlanDetail);
        Assert.False(desk.NothingToWrite);
        Assert.True(desk.ShowRawSubject);
        Assert.Equal("Approve and go to next", desk.ApproveLabel);
    }

    [Fact]
    public void APlanSaysItsPagesChunksTokensAndSkippedStories()
    {
        using var summary = JsonDocument.Parse(
            "{\"text\":\"t\",\"items\":12,\"chunks\":4,\"estimated_tokens\":1500000,"
            + "\"skipped\":[{\"reason\":\"no data points yet (FRED key not set)\",\"count\":1,\"example\":\"macro:us.cpi:2026-10\"}]}");
        var words = PlanWords.Describe(summary.RootElement, out var nothing);
        Assert.False(nothing);
        Assert.Equal(
            "12 pages to write.\nChunks: 4.\nEstimated tokens: 1,500,000.\n1 story skipped: no data points yet (FRED key not set). For example macro:us.cpi:2026-10.",
            words);

        // An Edition plan has no chunks or estimate: only what it has is said. A summary that is no plan is not worded.
        using var edition = JsonDocument.Parse("{\"text\":\"t\",\"items\":1}");
        Assert.Equal("1 page to write.", PlanWords.Describe(edition.RootElement, out _));
        using var other = JsonDocument.Parse("{\"text\":\"t\",\"stories\":5}");
        Assert.Null(PlanWords.Describe(other.RootElement, out _));
    }

    [Fact]
    public async Task TheBandReadsTheStatusBoardAndTheDaysCost()
    {
        var desk = Desk(new Scripted(), Always());
        await desk.RefreshAsync(TestContext.Current.CancellationToken);

        Assert.StartsWith("Tuesday 1 December 2026, 22:12 ", desk.DateLine, StringComparison.Ordinal);
        Assert.Equal("1,840,000", desk.TokensFigure);
        Assert.Equal("No daily cap is set", desk.SpendLine);
        Assert.Equal("Est. cost $14.20", desk.CostLine);
        Assert.Equal("Estimated from token counts at list prices; not a bill.", desk.CostNote);
        Assert.Equal("Open Edition r_a7k2", desk.NextRunLabel);
        StripMarkKind[] kinds = [StripMarkKind.Failed, StripMarkKind.Running, StripMarkKind.Gate, StripMarkKind.Scheduled];
        Assert.Equal(kinds, desk.Strip.Marks.Select(m => m.Kind));
        Assert.All(desk.Strip.Marks, m => Assert.InRange(m.From, 0.0, m.To));
        Assert.Equal(12.0 / 36, desk.Strip.Now, 6);
        Assert.NotEmpty(desk.Strip.Hours);
        Assert.All(desk.Strip.Hours, h => Assert.InRange(h.At, 0.0, 1.0));
    }

    [Fact]
    public async Task ACapFillsTheMeterAndMarksTheReserve()
    {
        var hotline = new Scripted();
        hotline.Change("status", data =>
        {
            var usage = data["problems"]!["usage"]!;
            usage["cap_today"] = 4_000_000;
            usage["reserve_today"] = 400_000;
        });
        var desk = Desk(hotline, Always());
        await desk.RefreshAsync(TestContext.Current.CancellationToken);

        Assert.Equal("of 4,000,000 cap, 46.0% used", desk.SpendLine);
        Assert.Equal(0.46, desk.MeterFraction, 6);
        Assert.True(desk.HasReserve);
        Assert.Equal(0.9, desk.ReserveFraction, 6);
        Assert.StartsWith("The last 400,000 are kept for gates. Resets at 00:00 ", desk.ReserveLine, StringComparison.Ordinal);
    }

    [Fact]
    public async Task AFailureALaterSuccessSupersededMovesToRecent()
    {
        var hotline = new Scripted();
        hotline.Change("status", data =>
            data["problems"]!["failed_runs"]![0]!["superseded_by"] = new JsonObject { ["run"] = "r_z9z9", ["finished_at"] = "2026-12-01T08:00:00.000000Z" });
        var desk = Desk(hotline, Always());
        await desk.RefreshAsync(TestContext.Current.CancellationToken);

        Assert.DoesNotContain(desk.Rows, r => r.Key == "failed:r_z3t6");
        var row = desk.Rows.Single(r => r.Key == "recent:r_z3t6");
        Assert.False(row.NeedsYou);
        Assert.EndsWith("Fixed by r_z9z9", row.Line, StringComparison.Ordinal);
    }

    [Fact]
    public async Task JAndKMoveOverItemsAndSkipHeadings()
    {
        var desk = Desk(new Scripted(), Always());
        await desk.RefreshAsync(TestContext.Current.CancellationToken);

        desk.SelectNext();
        Assert.Equal("form:r_h5n3", desk.Selected!.Key);
        Assert.False(desk.IsGateDetail);
        Assert.False(desk.CanDecide);

        desk.SelectNext();
        Assert.Equal("failed:r_z3t6", desk.Selected!.Key);
        Assert.False(desk.IsGateDetail);
        Assert.False(desk.CanDecide);
        Assert.Equal("Failed: source sec-edgar returned 429 for 3 attempts", desk.Selected.Line);
        Assert.Equal("source sec-edgar returned 429 for 3 attempts", desk.DetailReason);

        desk.SelectPrevious();
        desk.SelectPrevious();
        Assert.Equal("gate:r_f4v8:publish:1", desk.Selected!.Key);

        desk.SelectRow(desk.Rows[0]);
        Assert.Equal("gate:r_f4v8:publish:1", desk.Selected!.Key);

        for (var i = 0; i < 20; i++)
        {
            desk.SelectNext();
        }

        Assert.Equal("recent:r_s2p7", desk.Selected!.Key);
        Assert.Single(desk.Rows, r => r.IsSelected);
    }

    [Fact]
    public async Task ApproveSendsTheRecomputedHashAndPutsTheAnswerOnTheAnswerLine()
    {
        var hotline = new Scripted();
        var desk = Desk(hotline, Always());
        await desk.RefreshAsync(TestContext.Current.CancellationToken);

        await desk.ApproveAsync();

        var sent = hotline.Sent.Single(s => s.Command == "gate.approve");
        Assert.Equal("{\"run\":\"r_f4v8\",\"gate\":\"publish\",\"round\":1,\"subject_sha\":\"" + FixtureSha + "\"}", sent.Args);
        Assert.Equal("Gate publish of r_f4v8 approved; the run is running.", desk.AnswerLine);
        Assert.False(desk.AnswerIsRefusal);
        Assert.Equal("", desk.DecisionAnswer);
    }

    [Fact]
    public async Task ANoteGoesWithTheAnswerAndRequestChangesNeedsOne()
    {
        var hotline = new Scripted();
        var desk = Desk(hotline, Always());
        await desk.RefreshAsync(TestContext.Current.CancellationToken);

        Assert.False(await desk.RequestChangesAsync());
        Assert.DoesNotContain(hotline.Sent, s => s.Command == "gate.changes");
        Assert.True(desk.DecisionIsRefusal);

        desk.Note = "  Move the ECB story above the CPI one. ";
        Assert.True(await desk.RequestChangesAsync());
        var sent = hotline.Sent.Single(s => s.Command == "gate.changes");
        Assert.EndsWith(",\"note\":\"Move the ECB story above the CPI one.\"}", sent.Args, StringComparison.Ordinal);
        Assert.Equal("Gate publish of r_f4v8 changes; the run is running.", desk.DecisionAnswer);
        Assert.False(desk.DecisionIsRefusal);
    }

    [Fact]
    public async Task ARefusalStaysUnderTheControlsInWords()
    {
        var hotline = new Scripted();
        hotline.Reply("gate.approve", "subject_changed");
        var desk = Desk(hotline, Always());
        await desk.RefreshAsync(TestContext.Current.CancellationToken);

        await desk.ApproveAsync();

        Assert.True(desk.DecisionIsRefusal);
        Assert.StartsWith("What you approved has changed since Board showed it.", desk.DecisionAnswer, StringComparison.Ordinal);
        Assert.Equal("", desk.AnswerLine);
    }

    [Fact]
    public async Task AKeyPressedWhileTheRefreshAfterAnAnswerRunsSendsNothing()
    {
        var hotline = new Scripted();
        var desk = Desk(hotline, Always());
        await desk.RefreshAsync(TestContext.Current.CancellationToken);
        var hold = new TaskCompletionSource();
        hotline.Hold = hold;

        var first = desk.ApproveAsync();
        Assert.False(desk.CanDecide);
        await desk.ApproveAsync();
        desk.Note = "again";
        Assert.False(await desk.RequestChangesAsync());
        hotline.Hold = null;
        hold.SetResult();
        await first;

        Assert.Single(hotline.Sent, s => s.Command.StartsWith("gate.", StringComparison.Ordinal));
    }

    [Fact]
    public async Task AnAnswerSentDuringAPollWaitsForItAndStaysBusy()
    {
        var hotline = new Scripted();
        var desk = Desk(hotline, Always());
        await desk.RefreshAsync(TestContext.Current.CancellationToken);
        var hold = new TaskCompletionSource();
        hotline.Hold = hold;

        var poll = desk.RefreshAsync(TestContext.Current.CancellationToken);
        var first = desk.ApproveAsync();
        await desk.ApproveAsync();
        hotline.Hold = null;
        hold.SetResult();
        await poll;
        await first;

        Assert.Single(hotline.Sent, s => s.Command == "gate.approve");
        Assert.Equal(3, hotline.Sent.Count(s => s.Command == "status"));
    }

    [Fact]
    public async Task RejectSendsOnlyForTheGateTheDialogNamed()
    {
        var hotline = new Scripted();
        var desk = Desk(hotline, Always());
        await desk.RefreshAsync(TestContext.Current.CancellationToken);
        var asked = desk.Target!;

        // While the dialog is open, a poll brings a new version of the subject.
        hotline.Change("status", data => data["waiting"]![0]!["gate"]!["preview"]!["version"] = 15);
        await desk.RefreshAsync(TestContext.Current.CancellationToken);
        await desk.RejectAsync(asked);

        Assert.DoesNotContain(hotline.Sent, s => s.Command == "gate.reject");
        Assert.True(desk.DecisionIsRefusal);
        Assert.StartsWith("The gate changed while you were deciding.", desk.DecisionAnswer, StringComparison.Ordinal);

        await desk.RejectAsync(desk.Target!);
        Assert.Single(hotline.Sent, s => s.Command == "gate.reject");
    }

    [Fact]
    public async Task NothingIsSentWhileTheGuardHolds()
    {
        var hotline = new Scripted();
        var desk = Desk(hotline, Never());
        await desk.RefreshAsync(TestContext.Current.CancellationToken);

        Assert.True(desk.IsGateDetail);
        Assert.False(desk.CanDecide);
        await desk.ApproveAsync();
        desk.Note = "x";
        Assert.False(await desk.RequestChangesAsync());
        await desk.RejectAsync(desk.Target!);
        Assert.DoesNotContain(hotline.Sent, s => s.Command.StartsWith("gate.", StringComparison.Ordinal));
    }

    [Fact]
    public async Task AChangedSubjectBehindTheSelectionDisarmsButARefreshOfTheSameOneDoesNot()
    {
        var hotline = new Scripted();
        var time = new CountingTime(fire: true);
        var desk = Desk(hotline, time);
        await desk.RefreshAsync(TestContext.Current.CancellationToken);
        var disarms = time.Timers;
        var selected = desk.Selected;

        await desk.RefreshAsync(TestContext.Current.CancellationToken);
        Assert.Same(selected, desk.Selected);
        Assert.Equal(disarms, time.Timers);

        hotline.Change("status", data => data["waiting"]![0]!["gate"]!["preview"]!["version"] = 15);
        await desk.RefreshAsync(TestContext.Current.CancellationToken);
        Assert.NotSame(selected, desk.Selected);
        Assert.Equal("gate:r_f4v8:publish:1", desk.Selected!.Key);
        Assert.True(time.Timers > disarms);
        Assert.DoesNotContain(FixtureSha, desk.HashLine, StringComparison.Ordinal);
    }

    [Fact]
    public void AMalformedSubjectCannotBeApproved()
    {
        using var gate = JsonDocument.Parse(
            "{\"short_id\":\"r_f4v8\",\"preset\":\"frontpage\",\"gate\":\"publish\",\"round\":1,\"since\":\"2026-12-01T08:52:30Z\","
            + "\"summary\":{\"text\":\"t\",\"a\":1,\"a\":2},\"preview\":null}");
        var snapshot = GateSnapshot.Read(gate.RootElement);
        Assert.Equal("", snapshot.Sha);
        Assert.NotNull(snapshot.Refusal);
        Assert.Null(snapshot.Preview);
    }

    [Fact]
    public void SyncKeepsRowsThatDidNotChangeAndUpdatesTheirTime()
    {
        var rows = new InboxRows();
        var a = new InboxRow(InboxKind.Running, "running:r_a", "A", "line", "1 min", false);
        var b = new InboxRow(InboxKind.Queued, "queued:r_b", "B", "line", "", false);
        rows.Sync([a, b]);

        rows.Sync([new InboxRow(InboxKind.Running, "running:r_a", "A", "line", "2 min", false), new InboxRow(InboxKind.Queued, "queued:r_b", "B", "other", "", false)]);

        Assert.Same(a, rows[0]);
        Assert.Equal("2 min", a.When);
        Assert.NotSame(b, rows[1]);
        rows.Sync([]);
        Assert.Empty(rows);
    }

    [Fact]
    public async Task WithoutTheStatusBoardTheInboxSaysWhy()
    {
        var hotline = new Scripted();
        hotline.Reply("status", "service_not_up");
        var desk = Desk(hotline, Always());
        await desk.RefreshAsync(TestContext.Current.CancellationToken);

        Assert.False(desk.IsLoaded);
        Assert.Empty(desk.Rows);
        Assert.StartsWith("The Desk could not read the status board. The Bureau service is starting", desk.InboxNote, StringComparison.Ordinal);
    }

    [Fact]
    public async Task TheFourScreenshotsShowWhenTheServersHeaderIsTheDraftsHash()
    {
        var hotline = new Scripted();
        hotline.Reply("status", PreviewCase);
        var shooter = new Shooter { Header = PreviewSha };
        var desk = Desk(hotline, Always(), shooter);
        await desk.RefreshAsync(TestContext.Current.CancellationToken);
        await Settled(desk);

        Assert.True(desk.HasPreview);
        Assert.True(desk.PreviewReady);
        Assert.False(desk.PreviewIsProblem);
        Assert.Equal("", desk.PreviewMessage);
        string[] expected = ["Light, phone, 390 by 844", "Light, desktop, 1,440 by 900", "Dark, phone, 390 by 844", "Dark, desktop, 1,440 by 900"];
        Assert.Equal(expected, desk.PreviewShots.Select(s => s.Label));
        Assert.Equal(1, shooter.Calls);
        Assert.True(desk.CanApprove);
    }

    [Fact]
    public async Task AnotherDraftOnTheServerShowsNoScreenshotsAndApproveStaysOff()
    {
        var hotline = new Scripted();
        hotline.Reply("status", PreviewCase);
        var shooter = new Shooter { Header = new string('a', 64) };
        var desk = Desk(hotline, Always(), shooter);
        await desk.RefreshAsync(TestContext.Current.CancellationToken);
        await Settled(desk);

        // Another draft is not a load failure: it is not tried again by itself.
        Assert.Equal(1, shooter.Calls);
        Assert.True(desk.PreviewCanRetry);
        Assert.Contains("Run `news home preview 23`", desk.PreviewMessage, StringComparison.Ordinal);
        Assert.True(desk.HasPreview);
        Assert.False(desk.PreviewReady);
        Assert.True(desk.PreviewIsProblem);
        Assert.Empty(desk.PreviewShots);
        Assert.StartsWith("The preview server holds a different draft from the one this gate asks about", desk.PreviewMessage, StringComparison.Ordinal);
        Assert.EndsWith(" Approve stays off.", desk.PreviewMessage, StringComparison.Ordinal);

        // Request changes and Reject stay available; Approve does not, by button or by key, and nothing is sent.
        Assert.True(desk.CanDecide);
        Assert.False(desk.CanApprove);
        await desk.ApproveAsync();
        Assert.DoesNotContain(hotline.Sent, s => s.Command == "gate.approve");
    }

    [Fact]
    public async Task NoHeaderFromTheServerShowsNoScreenshots()
    {
        var hotline = new Scripted();
        hotline.Reply("status", PreviewCase);
        var desk = Desk(hotline, Always(), new Shooter { Header = null });
        await desk.RefreshAsync(TestContext.Current.CancellationToken);
        await Settled(desk);

        Assert.False(desk.PreviewReady);
        Assert.StartsWith("The preview server did not say which draft it holds (it sent no X-News-Preview)", desk.PreviewMessage, StringComparison.Ordinal);
        Assert.False(desk.CanApprove);
    }

    [Fact]
    public async Task AFailureToTakeThemIsSaidInWordsAndApproveStaysOff()
    {
        var hotline = new Scripted();
        hotline.Reply("status", PreviewCase);
        var shooter = new Shooter { Throws = new IOException("Microsoft Edge is not installed.") };
        var desk = Desk(hotline, Always(), shooter);
        await desk.RefreshAsync(TestContext.Current.CancellationToken);
        await Settled(desk);

        Assert.Equal(
            "Board could not take the screenshots: Microsoft Edge is not installed. Run `news home preview 23` to put this draft back on the preview server, then press Try again. Approve stays off.",
            desk.PreviewMessage);
        Assert.True(desk.PreviewIsProblem);
        Assert.True(desk.PreviewCanRetry);
        Assert.False(desk.CanApprove);
        // A load failure is tried once more by itself.
        Assert.Equal(2, shooter.Calls);
    }

    [Fact]
    public async Task ApproveWaitsForTheScreenshotsToLoad()
    {
        var hotline = new Scripted();
        hotline.Reply("status", PreviewCase);
        var hold = new TaskCompletionSource();
        var shooter = new Shooter { Header = PreviewSha, Hold = hold };
        var desk = Desk(hotline, Always(), shooter);
        await desk.RefreshAsync(TestContext.Current.CancellationToken);

        Assert.True(desk.HasPreview);
        Assert.False(desk.PreviewSettled);
        Assert.StartsWith("Taking four screenshots of the home page with this draft.", desk.PreviewMessage, StringComparison.Ordinal);
        Assert.False(desk.PreviewIsProblem);
        Assert.True(desk.CanDecide);
        Assert.False(desk.CanApprove);
        await desk.ApproveAsync();
        Assert.DoesNotContain(hotline.Sent, s => s.Command == "gate.approve");

        hold.SetResult();
        await Settled(desk);
        Assert.True(desk.CanApprove);
        await desk.ApproveAsync();
        Assert.Contains(hotline.Sent, s => s.Command == "gate.approve");
    }

    [Fact]
    public async Task ARefreshThatBringsTheSameGateDoesNotTakeThemAgainAndAnotherRowStopsTheTaking()
    {
        var hotline = new Scripted();
        hotline.Change("status", data => GateOf(data)["preview"] = PreviewNode());
        var hold = new TaskCompletionSource();
        var shooter = new Shooter { Header = PreviewSha, Hold = hold };
        var desk = Desk(hotline, Always(), shooter);
        await desk.RefreshAsync(TestContext.Current.CancellationToken);
        await desk.RefreshAsync(TestContext.Current.CancellationToken);
        Assert.Equal(1, shooter.Calls);
        Assert.False(shooter.Token.IsCancellationRequested);

        // Another row: the browser is told to stop and the section goes.
        desk.SelectNext();
        Assert.True(shooter.Token.IsCancellationRequested);
        Assert.False(desk.HasPreview);
        Assert.Empty(desk.PreviewShots);
        hold.SetResult();
        await Task.Delay(50, TestContext.Current.CancellationToken);
        Assert.False(desk.HasPreview);
    }

    [Fact]
    public async Task APreviewThatIsNotThePageOnThisComputerOrHasNoHashIsNeverPhotographed()
    {
        foreach (var preview in new[] { PreviewNode(url: "http://example.com/"), PreviewNode(url: "https://127.0.0.1:4390/"), PreviewNode(sha: null), PreviewNode(sha: "ABC") })
        {
            var hotline = new Scripted();
            hotline.Change("status", data => GateOf(data)["preview"] = preview.DeepClone());
            var shooter = new Shooter { Header = PreviewSha };
            var desk = Desk(hotline, Always(), shooter);
            await desk.RefreshAsync(TestContext.Current.CancellationToken);

            Assert.Equal(0, shooter.Calls);
            Assert.True(desk.PreviewIsProblem);
            Assert.False(desk.PreviewCanRetry);
            Assert.False(desk.CanApprove);
            Assert.EndsWith(" Approve stays off.", desk.PreviewMessage, StringComparison.Ordinal);
        }
    }

    [Fact]
    public async Task TryAgainTakesThemAgainOnceTheDraftIsBackOnTheServer()
    {
        var hotline = new Scripted();
        hotline.Reply("status", PreviewCase);
        var shooter = new Shooter { Header = new string('a', 64) };
        var desk = Desk(hotline, Always(), shooter);
        await desk.RefreshAsync(TestContext.Current.CancellationToken);
        await Settled(desk);
        Assert.False(desk.CanApprove);

        // `news home preview 23` put the draft back: the server now says the gate's hash.
        shooter.Header = PreviewSha;
        desk.TryPreviewAgain();
        await Settled(desk);

        Assert.Equal(2, shooter.Calls);
        Assert.True(desk.PreviewReady);
        Assert.False(desk.PreviewCanRetry);
        Assert.True(desk.CanApprove);

        // Nothing to try again once they show.
        desk.TryPreviewAgain();
        Assert.Equal(2, shooter.Calls);
    }

    [Fact]
    public async Task ALoadThatFailsOnceIsTriedAgainByItself()
    {
        var hotline = new Scripted();
        hotline.Reply("status", PreviewCase);
        var shooter = new Shooter { Header = PreviewSha, Throws = new IOException("the preview server did not answer."), ThrowFor = 1 };
        var desk = Desk(hotline, Always(), shooter);
        await desk.RefreshAsync(TestContext.Current.CancellationToken);
        await Settled(desk);

        Assert.Equal(2, shooter.Calls);
        Assert.True(desk.PreviewReady);
        Assert.True(desk.CanApprove);
    }

    [Fact]
    public async Task AGateWithoutViewsIsNotHeldBack()
    {
        var shooter = new Shooter();
        var desk = Desk(new Scripted(), Always(), shooter);
        await desk.RefreshAsync(TestContext.Current.CancellationToken);

        Assert.True(desk.IsGateDetail);
        Assert.False(desk.HasPreview);
        Assert.True(desk.PreviewSettled);
        Assert.True(desk.CanApprove);
        Assert.Equal(0, shooter.Calls);
    }

    private static async Task Settled(DeskViewModel desk)
    {
        for (var i = 0; i < 500 && !desk.PreviewSettled; i++)
        {
            await Task.Delay(10, TestContext.Current.CancellationToken);
        }

        Assert.True(desk.PreviewSettled);
    }

    // The first gate in the status reply (the fixture afternoon's Frontpage gate).
    private static JsonNode GateOf(JsonNode status) =>
        status["waiting"]!.AsArray().First(w => w!["kind"]!.GetValue<string>() == "gate")!["gate"]!;

    // A preview as the CLI's `news home preview` gives it, in the gate: {draft_id, url, sha256, views}.
    private static JsonObject PreviewNode(string? sha = PreviewSha, string url = "http://127.0.0.1:4390/")
    {
        var views = new JsonArray();
        foreach (var (theme, size, width, height) in new[] { ("light", "phone", 390, 844), ("light", "desktop", 1440, 900), ("dark", "phone", 390, 844), ("dark", "desktop", 1440, 900) })
        {
            views.Add(new JsonObject { ["theme"] = theme, ["size"] = size, ["width"] = width, ["height"] = height, ["url"] = url });
        }

        var node = new JsonObject { ["draft_id"] = 23, ["url"] = url, ["views"] = views };
        if (sha is not null)
        {
            node["sha256"] = sha;
        }

        return node;
    }

    private static DeskViewModel Desk(IHotline hotline, TimeProvider time, IPreviewShooter? shooter = null)
    {
        // Without a UI context the guard arms on its timer's own call.
        var context = SynchronizationContext.Current;
        SynchronizationContext.SetSynchronizationContext(null);
        var guard = new HTierGuard(time);
        SynchronizationContext.SetSynchronizationContext(context);
        return new DeskViewModel(hotline, guard, shooter);
    }

    private static CountingTime Always() => new(fire: true);

    private static CountingTime Never() => new(fire: false);

    /// <summary>The built-in fixture's replies, with changes, other cases by name, and a record of what was sent.</summary>
    private sealed class Scripted : IHotline
    {
        private readonly BuiltInFixture _fixture = new();
        private readonly Dictionary<string, Action<JsonNode>> _changes = new(StringComparer.Ordinal);
        private readonly Dictionary<string, string> _cases = new(StringComparer.Ordinal);

        public List<(string Command, string Args)> Sent { get; } = [];

        /// <summary>While set, a status read waits for it (a slow refresh).</summary>
        public TaskCompletionSource? Hold { get; set; }

        public void Change(string command, Action<JsonNode> change) => _changes[command] = change;

        public void Reply(string command, string caseName) => _cases[command] = caseName;

        public async Task<HotlineReply> RequestAsync(string command, ReadOnlyMemory<byte> args, CancellationToken cancellationToken = default)
        {
            Sent.Add((command, Encoding.UTF8.GetString(args.Span)));
            if (command == "status" && Hold is { } hold)
            {
                await hold.Task;
            }
            var reply = _cases.TryGetValue(command, out var name) || command.StartsWith("gate.", StringComparison.Ordinal)
                ? FromFile(command, name)
                : await _fixture.RequestAsync(command, args, cancellationToken);
            if (!_changes.TryGetValue(command, out var change))
            {
                return reply;
            }

            var data = JsonNode.Parse(reply.Data.GetRawText())!;
            change(data);
            var body = new JsonObject
            {
                ["v"] = 1,
                ["id"] = "t",
                ["envelope"] = new JsonObject { ["ok"] = true, ["data"] = data, ["warnings"] = new JsonArray(), ["truncated"] = false },
            };
            return HotlineReply.Parse(Encoding.UTF8.GetBytes(body.ToJsonString()), "t");
        }

        // A named case from contracts/hotline/fixtures/<command>.json, or its first success case.
        private static HotlineReply FromFile(string command, string? name)
        {
            using var file = JsonDocument.Parse(File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "hotline", command + ".json")));
            var cases = file.RootElement.GetProperty("cases").EnumerateArray();
            var chosen = name is null
                ? cases.First(c => c.GetProperty("reply").GetProperty("envelope").GetProperty("ok").GetBoolean())
                : cases.Single(c => c.GetProperty("name").GetString() == name);
            var reply = chosen.GetProperty("reply");
            return HotlineReply.Parse(Encoding.UTF8.GetBytes(reply.GetRawText()), reply.GetProperty("id").GetString()!);
        }
    }

    /// <summary>A browser that is not one: every capture says <see cref="Header"/>; it can be held, made to fail, and counts its calls.</summary>
    private sealed class Shooter : IPreviewShooter
    {
        private static readonly byte[] Png = [1, 2, 3];

        public int Calls { get; private set; }

        public string? Header { get; set; }

        public Exception? Throws { get; set; }

        /// <summary>How many calls <see cref="Throws"/> fails (the first ones).</summary>
        public int ThrowFor { get; set; } = int.MaxValue;

        public TaskCompletionSource? Hold { get; set; }

        public CancellationToken Token { get; private set; }

        public async Task<IReadOnlyList<PreviewCapture>> ShootAsync(IReadOnlyList<PreviewView> views, CancellationToken cancellationToken)
        {
            Calls++;
            Token = cancellationToken;
            if (Hold is { } hold)
            {
                await hold.Task.WaitAsync(cancellationToken);
            }

            if (Throws is { } failure && Calls <= ThrowFor)
            {
                throw failure;
            }

            return [.. views.Select(_ => new PreviewCapture(Header, Png))];
        }
    }

    /// <summary>A clock whose timers fire at once (the guard arms immediately) or never; it counts the timers made.</summary>
    private sealed class CountingTime(bool fire) : TimeProvider
    {
        public int Timers { get; private set; }

        public override ITimer CreateTimer(TimerCallback callback, object? state, TimeSpan dueTime, TimeSpan period)
        {
            Timers++;
            if (fire)
            {
                callback(state);
            }

            return new Quiet();
        }

        private sealed class Quiet : ITimer
        {
            public bool Change(TimeSpan dueTime, TimeSpan period) => true;

            public void Dispose()
            {
            }

            public ValueTask DisposeAsync() => ValueTask.CompletedTask;
        }
    }
}
