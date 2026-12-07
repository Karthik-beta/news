using System.Buffers;
using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;
using NewsBoard.Core.Hotline;
using NewsBoard.Core.Shell;

namespace NewsBoard.Core.Desk;

/// <summary>
/// The Desk (design/board.md, "The Desk"): the Today band (date, time strip, spend), the inbox in attention order and
/// the detail of the selected row, with approve-and-next on gates. Every string the view shows is finished here;
/// every number and time goes through <see cref="NewsFormat"/>, in the status board's zone, as of its <c>as_of</c>.
/// </summary>
public sealed partial class DeskViewModel : ObservableObject
{
    // Commands this screen sends (contracts/hotline/commands).
    private const string StatusCommand = "status";
    private const string RunListCommand = "run.list";
    private const string PresetsCommand = "run.presets";
    private const string CredentialListCommand = "credential.list";
    private const string UsageCommand = "usage.history";
    private const string ApproveCommand = "gate.approve";
    private const string ChangesCommand = "gate.changes";
    private const string RejectCommand = "gate.reject";

    private const string ApproveAndNext = "Approve and go to next";
    private const string ApproveAndEnd = "Approve and end the run";

    private static readonly TimeSpan RecentWindow = TimeSpan.FromDays(7);

    // Recent is the last 7 days and at most 20 rows (design/board.md, "Where each group comes from").
    private static readonly ReadOnlyMemory<byte> RunListArgs = "{\"limit\":20}"u8.ToArray();
    private static readonly ReadOnlyMemory<byte> UsageArgs = "{\"days\":1}"u8.ToArray();

    private readonly IHotline _hotline;
    private readonly HTierGuard _guard;
    private readonly PreviewLoader _preview;
    private Dictionary<string, PresetInfo> _presets = new(StringComparer.Ordinal);
    private StatusBoard? _status;
    private TimeZoneInfo _zone = TimeZoneInfo.Local;
    private string? _nextKey;
    private string? _problem;
    private Task? _refresh;
    private bool _busy;
    private PreviewState _previewState = PreviewState.None;

    /// <summary>
    /// A Desk that reads through <paramref name="hotline"/>; its gate controls obey <paramref name="guard"/>; a Frontpage
    /// gate's four screenshots are taken by <paramref name="shooter"/> (none: a build with no browser).
    /// </summary>
    public DeskViewModel(IHotline hotline, HTierGuard guard, IPreviewShooter? shooter = null)
    {
        _hotline = hotline;
        _guard = guard;
        _preview = new PreviewLoader(shooter ?? new NoPreviewShooter(), ShowPreview);
        _guard.PropertyChanged += (_, e) =>
        {
            if (e.PropertyName == nameof(HTierGuard.IsArmed))
            {
                NotifyDecide();
            }
        };
        Rows = new InboxRows();
        Strip = TimeStripModel.Empty;
        DateLine = "";
        UpdateLine = "";
        NextLine = "";
        NextRunLabel = "";
        InboxNote = "Waiting for the service.";
        TokensFigure = "";
        SpendLine = "";
        ReserveLine = "";
        CostLine = "";
        CostNote = "";
        SpendSummary = "";
        DetailHeading = "";
        DetailMeta = "";
        DetailBody = "";
        DetailReason = "";
        SubjectText = "";
        ApproveLabel = ApproveAndNext;
        HashLine = "";
        GateCountLine = "";
        Note = "";
        DecisionAnswer = "";
        AnswerLine = "";
        PreviewMessage = "";
        PreviewShots = [];
    }

    /// <summary>The inbox: group headings and rows, in attention order.</summary>
    public InboxRows Rows { get; }

    /// <summary>Set by the window: opens another screen (a credential warning opens Credentials).</summary>
    public Action<Screen>? Navigate { get; set; }

    /// <summary><c>Tuesday 1 December 2026, 08:40 IST</c>, as of the status board.</summary>
    [ObservableProperty]
    public partial string DateLine { get; private set; }

    /// <summary>"Board 1.0.14.0 is ready to install: Settings, Updates.", set by the shell after a check; empty when nothing is newer.</summary>
    [ObservableProperty]
    public partial string UpdateLine { get; internal set; }

    /// <summary>The status board's next-action sentence, verbatim.</summary>
    [ObservableProperty]
    public partial string NextLine { get; private set; }

    /// <summary>The button that selects the run the next action names: <c>Open Edition r_a7k2</c>.</summary>
    [ObservableProperty]
    public partial string NextRunLabel { get; private set; }

    [ObservableProperty]
    public partial bool HasNextRun { get; private set; }

    /// <summary>What the inbox says before the first status board arrives, or why it did not.</summary>
    [ObservableProperty]
    public partial string InboxNote { get; private set; }

    /// <summary>Short ids of the running runs the last status board says have stalled; Runs shows them as stalled, not live.</summary>
    public IReadOnlySet<string> StalledRuns { get; private set; } = new HashSet<string>(StringComparer.Ordinal);

    /// <summary>A status board has been read.</summary>
    [ObservableProperty]
    public partial bool IsLoaded { get; private set; }

    /// <summary>The time strip, drawn by the view from fractions of its width.</summary>
    [ObservableProperty]
    public partial TimeStripModel Strip { get; private set; }

    /// <summary>Bureau tokens today: <c>1,840,000</c>.</summary>
    [ObservableProperty]
    public partial string TokensFigure { get; private set; }

    /// <summary><c>of 3,000,000 cap, 61.3% used</c>, or that no cap is set.</summary>
    [ObservableProperty]
    public partial string SpendLine { get; private set; }

    /// <summary>The gate reserve and when the day resets.</summary>
    [ObservableProperty]
    public partial string ReserveLine { get; private set; }

    /// <summary><c>Est. cost $14.20</c> from <c>usage.history</c>.</summary>
    [ObservableProperty]
    public partial string CostLine { get; private set; }

    /// <summary>The service's label for every cost figure, verbatim.</summary>
    [ObservableProperty]
    public partial string CostNote { get; private set; }

    /// <summary>How full the meter is, 0 to 1.</summary>
    [ObservableProperty]
    public partial double MeterFraction { get; private set; }

    /// <summary>Where the gate reserve starts on the meter, 0 to 1.</summary>
    [ObservableProperty]
    public partial double ReserveFraction { get; private set; }

    [ObservableProperty]
    public partial bool HasReserve { get; private set; }

    /// <summary>A cap is set and the figure known: the meter shows (an empty meter would read as 0%).</summary>
    [ObservableProperty]
    public partial bool HasMeter { get; private set; }

    /// <summary>The band in one line, for a short window: <c>AI tokens today 1,840,000, no daily cap</c>.</summary>
    [ObservableProperty]
    public partial string SpendSummary { get; private set; }

    /// <summary>The selected row, or null.</summary>
    [ObservableProperty]
    public partial InboxRow? Selected { get; private set; }

    [ObservableProperty]
    public partial bool HasDetail { get; private set; }

    /// <summary>The detail is a gate: the decision block shows.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanDecide))]
    [NotifyPropertyChangedFor(nameof(CanApprove))]
    [NotifyPropertyChangedFor(nameof(ShowRawSubject))]
    public partial bool IsGateDetail { get; private set; }

    /// <summary>The detail is a credential warning: "Open its row in Credentials" shows.</summary>
    [ObservableProperty]
    public partial bool IsCredentialDetail { get; private set; }

    [ObservableProperty]
    public partial string DetailHeading { get; private set; }

    [ObservableProperty]
    public partial string DetailMeta { get; private set; }

    /// <summary>Text to read: a gate's summary, a run's headline.</summary>
    [ObservableProperty]
    public partial string DetailBody { get; private set; }

    /// <summary>A failure, stall or refused subject, in bold ink under a 2 epx ink rule.</summary>
    [ObservableProperty]
    public partial string DetailReason { get; private set; }

    [ObservableProperty]
    public partial bool HasReason { get; private set; }

    /// <summary>Every key and value the gate's hash covers.</summary>
    [ObservableProperty]
    public partial string SubjectText { get; private set; }

    /// <summary>The gate is a plan, read in words: its fields sit behind "Show every field" (<see cref="ShowRaw"/>).</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ShowRawSubject))]
    public partial bool IsPlanDetail { get; private set; }

    /// <summary>"Show every field the answer covers" is ticked.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ShowRawSubject))]
    public partial bool ShowRaw { get; set; }

    /// <summary>The field-by-field subject shows: always for a gate that is not a plan, on request for a plan.</summary>
    public bool ShowRawSubject => IsGateDetail && (!IsPlanDetail || ShowRaw);

    /// <summary>The plan has nothing to write: Approve only ends the run, so it is not the primary button.</summary>
    [ObservableProperty]
    public partial bool NothingToWrite { get; private set; }

    /// <summary>"Approve and go to next", or "Approve and end the run" for a plan with nothing to write.</summary>
    [ObservableProperty]
    public partial string ApproveLabel { get; private set; }

    /// <summary><c>Answer bound to …</c>: the hash the answer carries, recomputed from the shown fields.</summary>
    [ObservableProperty]
    public partial string HashLine { get; private set; }

    /// <summary><c>3 gates open. Approving moves to the next one.</c></summary>
    [ObservableProperty]
    public partial string GateCountLine { get; private set; }

    /// <summary>The note sent with an answer; Request changes needs one.</summary>
    [ObservableProperty]
    public partial string Note { get; set; }

    /// <summary>The service's answer under the decision buttons.</summary>
    [ObservableProperty]
    public partial string DecisionAnswer { get; private set; }

    /// <summary>The answer is a refusal: bold ink, with Copy.</summary>
    [ObservableProperty]
    public partial bool DecisionIsRefusal { get; private set; }

    /// <summary>The answer line at the foot of the sheet, for answers whose control has gone.</summary>
    [ObservableProperty]
    public partial string AnswerLine { get; private set; }

    [ObservableProperty]
    public partial bool AnswerIsRefusal { get; private set; }

    /// <summary>Approve, Request changes and Reject may act: a gate is shown, its subject hashed, the guard armed, nothing in flight.</summary>
    public bool CanDecide => IsGateDetail && _guard.IsArmed && !_busy && Selected?.Source is GateSnapshot { Refusal: null };

    /// <summary>
    /// Approve may act: <see cref="CanDecide"/>, and, on a gate whose preview names screenshots, all four have loaded
    /// with the server's <c>X-News-Preview</c> equal to the gate's draft hash. Request changes and Reject do not wait for them.
    /// </summary>
    public bool CanApprove => CanDecide && _previewState is PreviewState.None or PreviewState.Ready;

    /// <summary>The selected gate's preview names screenshots: the "home page with this draft" section shows.</summary>
    [ObservableProperty]
    public partial bool HasPreview { get; private set; }

    /// <summary>The four screenshots loaded and match the draft: <see cref="PreviewShots"/> show.</summary>
    [ObservableProperty]
    public partial bool PreviewReady { get; private set; }

    /// <summary>Why the screenshots are not shown, or that they are being taken, in words.</summary>
    [ObservableProperty]
    public partial string PreviewMessage { get; private set; }

    /// <summary>The message is a refusal (bold ink), not "taking the screenshots".</summary>
    [ObservableProperty]
    public partial bool PreviewIsProblem { get; private set; }

    /// <summary>"Try again" shows: the screenshots failed or the server held another draft, and the draft can be put back.</summary>
    [ObservableProperty]
    public partial bool PreviewCanRetry { get; private set; }

    /// <summary>The four screenshots, once <see cref="PreviewReady"/>; the view draws them.</summary>
    [ObservableProperty]
    public partial IReadOnlyList<PreviewShot> PreviewShots { get; private set; }

    /// <summary>Not being taken now: the screenshots show, or the reason they do not is in <see cref="PreviewMessage"/>.</summary>
    public bool PreviewSettled => _previewState != PreviewState.Loading;

    /// <summary>Stops taking a gate's screenshots, closing the browser: the window calls it as it closes.</summary>
    public void StopPreview() => _preview.Stop();

    /// <summary>"Try again": takes the screenshots again (after <c>news home preview</c> put the draft back on the server).</summary>
    public void TryPreviewAgain()
    {
        if (PreviewCanRetry)
        {
            _preview.Retry();
        }
    }

    /// <summary>The dialog's question for Reject.</summary>
    public string RejectQuestion => Selected?.Source is GateSnapshot g ? "Reject " + Preset(g.Preset).Name + " " + g.Run + " at gate " + g.Gate + "?" : "";

    /// <summary>The selected gate as the controls show it: what a dialog captures and re-checks before it sends.</summary>
    public GateTarget? Target => Selected?.Source is GateSnapshot g ? new GateTarget(Selected.Key, g.Sha) : null;

    /// <summary>
    /// Reads the status board and what the Desk adds to it. Never throws for a service problem. A refresh already in
    /// flight is joined, not doubled.
    /// </summary>
    public Task RefreshAsync(CancellationToken cancellationToken = default)
    {
        if (_refresh is { IsCompleted: false } running)
        {
            return running;
        }

        _refresh = ReadAllAsync(cancellationToken);
        return _refresh;
    }

    private async Task ReadAllAsync(CancellationToken cancellationToken)
    {
        _problem = null;
        {
            if (_presets.Count == 0)
            {
                _presets = await ReadAsync(PresetsCommand, Commands.NoArgs, DeskData.Presets, cancellationToken) ?? _presets;
            }

            var status = await ReadAsync(StatusCommand, Commands.NoArgs, DeskData.Status, cancellationToken);
            if (status is null)
            {
                var why = "The Desk could not read the status board. " + _problem;
                if (IsLoaded)
                {
                    Answer(why, refusal: true);
                }
                else
                {
                    InboxNote = why;
                }

                return;
            }

            var recent = await ReadAsync(RunListCommand, RunListArgs, DeskData.Recent, cancellationToken) ?? [];
            var credentials = await ReadAsync(CredentialListCommand, Commands.NoArgs, DeskData.Credentials, cancellationToken) ?? [];
            var cost = await ReadAsync(UsageCommand, UsageArgs, DeskData.Cost, cancellationToken);
            Apply(status, recent, credentials, cost);
        }
    }

    // After an answer: wait out a poll already in flight (it may predate the answer), then read again.
    private async Task RefreshAfterAnswerAsync()
    {
        if (_refresh is { IsCompleted: false } running)
        {
            await running;
        }

        await RefreshAsync();
    }

    /// <summary>Selects <paramref name="row"/> (headings are not selectable). A different subject disarms the gate controls.</summary>
    public void SelectRow(InboxRow? row)
    {
        if (row is { IsHeading: true } || ReferenceEquals(row, Selected))
        {
            return;
        }

        var previous = Selected;
        if (previous is not null)
        {
            previous.IsSelected = false;
        }

        Selected = row;
        if (row is not null)
        {
            row.IsSelected = true;
        }

        if (row?.Key != previous?.Key)
        {
            Note = "";
        }

        if (!Equals(row?.Source, previous?.Source))
        {
            _guard.Disarm();
            DecisionAnswer = "";
            DecisionIsRefusal = false;
        }

        ShowDetail(row);
    }

    /// <summary>J or ↓: the next item, skipping headings.</summary>
    public void SelectNext() => Move(1);

    /// <summary>K or ↑: the previous item.</summary>
    public void SelectPrevious() => Move(-1);

    /// <summary>Selects the row with <paramref name="key"/> (a click on the time strip).</summary>
    public void SelectKey(string key)
    {
        var row = Rows.FirstOrDefault(r => r.Key == key);
        if (row is not null)
        {
            SelectRow(row);
        }
    }

    /// <summary>The Next line's button: selects the run the next action names.</summary>
    public void OpenNext()
    {
        if (_nextKey is not null)
        {
            SelectKey(_nextKey);
        }
    }

    /// <summary>"Start a run": opens that screen.</summary>
    public void OpenStartRun() => Navigate?.Invoke(Screen.StartRun);

    /// <summary>A credential warning's "Open its row in Credentials".</summary>
    public void OpenCredentials() => Navigate?.Invoke(Screen.Credentials);

    /// <summary>A: approves the shown gate with the hash of what is shown, then moves to the next gate.</summary>
    public Task ApproveAsync() => DecideAsync(ApproveCommand);

    /// <summary>C: requests changes. False, with the reason as the answer, when the note is empty.</summary>
    public async Task<bool> RequestChangesAsync()
    {
        if (!CanDecide)
        {
            return false;
        }

        if (string.IsNullOrWhiteSpace(Note))
        {
            DecisionAnswer = "Write a note first: say what to change.";
            DecisionIsRefusal = true;
            return false;
        }

        await DecideAsync(ChangesCommand);
        return true;
    }

    /// <summary>Rejects the shown gate. The view asks first (a dialog whose default button is the safe one).</summary>
    /// <param name="target">The gate the dialog named (<see cref="Target"/> when it opened). Nothing is sent unless it
    /// is still the selected gate with the same subject.</param>
    public Task RejectAsync(GateTarget target) => DecideAsync(RejectCommand, target);

    internal static string WaitingKey(WaitingRun wait) =>
        wait.Gate is { } g ? "gate:" + wait.ShortId + ":" + g.Gate + ":" + NewsFormat.Whole(g.Round) : wait.Kind + ":" + wait.ShortId;

    /// <summary>The inbox in attention order (design/board.md, "The Desk", item 2).</summary>
    internal static List<InboxRow> BuildRows(StatusBoard status, List<RecentRun> recent, List<CredentialInfo> credentials, Func<string, PresetInfo> preset, TimeZoneInfo zone)
    {
        var asOf = status.AsOf;
        var rows = new List<InboxRow>();

        var needs = new List<InboxRow>();
        foreach (var kind in (string[])["gate", "form", "paused"])
        {
            needs.AddRange(status.Waiting.Where(w => w.Kind == kind).OrderBy(w => w.Since).Select(w => WaitingRow(w, preset, asOf)));
        }

        needs.AddRange(status.Failed.Where(f => f.FixedBy is null).OrderByDescending(f => f.FinishedAt).Select(f => new InboxRow(
            InboxKind.Failure, "failed:" + f.ShortId, preset(f.Preset).Name + " " + f.ShortId, FailureWords(f), NewsFormat.Time(f.FinishedAt, asOf, zone), true, source: f, run: f.ShortId)));
        needs.AddRange(credentials.Where(c => !c.IsSet).Select(c => new InboxRow(
            InboxKind.Credential, "credential:" + c.Name, c.Label, "Not set. Used by " + c.UsedBy, "", true, source: c)));
        rows.Add(Heading("needs", "Needs you", NeedsYouLine(needs)));
        rows.AddRange(needs);

        var running = status.Running.OrderByDescending(r => r.Stalled).Select(r => RunningRow(r, asOf, zone)).ToList();
        if (running.Count > 0)
        {
            rows.Add(Heading("running", "Running", NewsFormat.Whole(running.Count) + " running, stalled first"));
            rows.AddRange(running);
        }

        var lineup = status.Queued.OrderBy(q => q.Position).Select(q => new InboxRow(
            InboxKind.Queued, "queued:" + q.ShortId, preset(q.Preset).Name + " " + q.ShortId, HeldWords(q, asOf, zone), NewsFormat.Time(q.QueuedAt, asOf, zone), false, source: q, run: q.ShortId)).ToList();
        if (lineup.Count > 0)
        {
            rows.Add(Heading("lineup", "Lineup", NewsFormat.Whole(lineup.Count) + " queued, in start order"));
            rows.AddRange(lineup);
        }

        var done = RecentRows(status, recent, preset, zone);
        if (done.Count > 0)
        {
            rows.Add(Heading("recent", "Recent", NewsFormat.Whole(done.Count) + " in the last 7 days, newest first"));
            rows.AddRange(done);
        }

        return rows;
    }

    private static string NeedsYouLine(List<InboxRow> needs) =>
        needs.Count == 0 ? "Nothing needs you now"
        : NewsFormat.Whole(needs.Count) + " waiting" + (needs.Exists(r => r.Kind == InboxKind.Gate) ? ", oldest gate first" : "");

    private static InboxRow Heading(string key, string title, string line) => new(InboxKind.Heading, "heading:" + key, title, line, "", false);

    private static InboxRow WaitingRow(WaitingRun w, Func<string, PresetInfo> preset, DateTimeOffset asOf)
    {
        var (kind, line) = w.Kind switch
        {
            "gate" => (InboxKind.Gate, "Gate " + (w.Gate?.Gate ?? "") + ". " + w.SummaryText),
            "form" => (InboxKind.Form, "Form. " + w.SummaryText),
            _ => (InboxKind.Paused, "Paused" + (w.PausedReason is { } r ? " (" + Words(r) + ")" : "") + ". " + w.SummaryText),
        };
        return new InboxRow(kind, WaitingKey(w), preset(w.Preset).Name + " " + w.ShortId, line, NewsFormat.Duration(asOf - w.Since), true, source: (object?)w.Gate ?? w, run: w.ShortId);
    }

    private static InboxRow RunningRow(ActiveRun r, DateTimeOffset asOf, TimeZoneInfo zone)
    {
        var line = r.Stalled
            ? "Stalled" + (r.StepTitle is { } at ? " in " + at : "") + (r.LastSeenAt is { } seen ? ", no sign of life for " + NewsFormat.Duration(asOf - seen) : "")
            : (r.StepTitle ?? "Starting") + (r.Done is { } d && r.Total is { } t ? ", " + NewsFormat.Whole(d) + " of " + NewsFormat.Whole(t) : "");
        var progress = r.Done is { } done && r.Total is { } total && total > 0 ? Math.Clamp((double)done / total, 0, 1) : 0;
        var when = r.StartedAt is { } started ? "started " + NewsFormat.Time(started, asOf, zone) : "";
        // A stalled run is not live: its row says "Stalled" in ink (design/board.md, live states).
        return new InboxRow(InboxKind.Running, "running:" + r.ShortId, r.Name + " " + r.ShortId, line, when, false, progress, r, r.ShortId, r.Stalled ? "" : "Running. ");
    }

    private static List<InboxRow> RecentRows(StatusBoard status, List<RecentRun> recent, Func<string, PresetInfo> preset, TimeZoneInfo zone)
    {
        var asOf = status.AsOf;
        var open = status.Failed.Where(f => f.FixedBy is null).Select(f => f.ShortId).ToHashSet(StringComparer.Ordinal);
        var listed = recent.Select(r => r.ShortId).ToHashSet(StringComparer.Ordinal);
        var items = new List<(DateTimeOffset At, InboxRow Row)>();
        foreach (var r in recent)
        {
            if (r.FinishedAt is { } end && asOf - end <= RecentWindow && !open.Contains(r.ShortId))
            {
                items.Add((end, new InboxRow(InboxKind.Recent, "recent:" + r.ShortId, preset(r.Preset).Name + " " + r.ShortId, r.Headline, NewsFormat.Time(end, asOf, zone), false, source: r, run: r.ShortId)));
            }
        }

        // A failure a later success superseded: in Recent, bold ink, no crimson rule.
        foreach (var f in status.Failed.Where(f => f.FixedBy is not null && asOf - f.FinishedAt <= RecentWindow && !listed.Contains(f.ShortId)))
        {
            items.Add((f.FinishedAt, new InboxRow(InboxKind.Failure, "recent:" + f.ShortId, preset(f.Preset).Name + " " + f.ShortId, FailureWords(f) + ". Fixed by " + f.FixedBy, NewsFormat.Time(f.FinishedAt, asOf, zone), false, source: f, run: f.ShortId)));
        }

        return [.. items.OrderByDescending(i => i.At).Take(20).Select(i => i.Row)];
    }

    private static string FailureWords(FailedRun f) => (f.Status == "skipped" ? "Skipped: " : "Failed: ") + (f.Reason ?? "no reason was recorded");

    private static string HeldWords(QueuedRun q, DateTimeOffset asOf, TimeZoneInfo zone) =>
        q.HeldBy switch
        {
            "slot" => "Waits for the heavy slot",
            "quiet_hours" => "Held by quiet hours",
            "quota" => "Held by the token cap",
            _ => "Held: " + Words(q.HeldBy),
        } + (q.StartBy is { } by ? ", start by " + NewsFormat.Time(by, asOf, zone) : "");

    // Contract enum values in words: "usage_limit" becomes "usage limit".
    private static string Words(string value) => value.Replace('_', ' ');

    private static string Capitalised(string value) => value.Length == 0 ? value : char.ToUpperInvariant(value[0]) + value[1..];

    private PresetInfo Preset(string id) =>
        _presets.TryGetValue(id, out var preset) ? preset : new PresetInfo(Capitalised(Words(id)), false);

    private async Task<T?> ReadAsync<T>(string command, ReadOnlyMemory<byte> args, Func<JsonElement, T> read, CancellationToken cancellationToken)
        where T : class
    {
        try
        {
            var reply = await _hotline.RequestAsync(command, args, cancellationToken);
            if (reply.Error is { } error)
            {
                _problem ??= error.Text ?? error.Message;
                return null;
            }

            return read(reply.Data);
        }
        catch (Exception e) when (e is IOException or TimeoutException or InvalidDataException or JsonException or KeyNotFoundException
            or InvalidOperationException or FormatException or ArgumentException or UnauthorizedAccessException)
        {
            _problem ??= e.Message;
            return null;
        }
    }

    private void Apply(StatusBoard status, List<RecentRun> recent, List<CredentialInfo> credentials, CostDays? cost)
    {
        _status = status;
        _zone = NewsFormat.Zone(status.TimeZone);
        DateLine = NewsFormat.DateLine(status.AsOf, _zone);
        Strip = TimeStripModel.Build(status, recent, Preset, _zone);
        ApplySpend(status.Spend, cost, status.AsOf);
        Rows.Sync(BuildRows(status, recent, credentials, Preset, _zone));
        StalledRuns = status.Running.Where(r => r.Stalled).Select(r => r.ShortId).ToHashSet(StringComparer.Ordinal);
        IsLoaded = true;

        NextLine = status.NextReason;
        var next = status.NextRun is { } run ? Rows.FirstOrDefault(r => r.Run == run) : null;
        _nextKey = next?.Key;
        HasNextRun = next is not null;
        NextRunLabel = next is null ? "" : "Open " + next.Title;

        // The selection follows its key; the first time, or when its row has gone, the first item is selected.
        var key = Selected?.Key;
        var row = (key is null ? null : Rows.FirstOrDefault(r => r.Key == key)) ?? Rows.FirstOrDefault(r => r.IsItem);
        if (ReferenceEquals(row, Selected))
        {
            ShowDetail(row);
        }
        else
        {
            SelectRow(row);
        }
    }

    private void ApplySpend(SpendToday spend, CostDays? cost, DateTimeOffset asOf)
    {
        MeterFraction = 0;
        ReserveFraction = 0;
        HasReserve = false;
        HasMeter = false;
        if (!spend.Known || spend.Tokens is not { } tokens)
        {
            TokensFigure = "Not known";
            SpendLine = "Token use could not be read.";
            ReserveLine = "";
            SpendSummary = "AI tokens today: not known";
        }
        else
        {
            TokensFigure = NewsFormat.Whole(tokens);
            if (spend.Cap is { } cap && cap > 0)
            {
                SpendLine = "of " + NewsFormat.Whole(cap) + " cap, " + NewsFormat.Percent((decimal)tokens * 100 / cap, 1) + " used";
                SpendSummary = "AI tokens today " + TokensFigure + " " + SpendLine;
                HasMeter = true;
                MeterFraction = Math.Min(1, (double)tokens / cap);
                if (spend.Reserve is { } reserve && reserve > 0 && reserve < cap)
                {
                    HasReserve = true;
                    ReserveFraction = (double)(cap - reserve) / cap;
                }
            }
            else
            {
                SpendLine = "No daily cap is set";
                SpendSummary = "AI tokens today " + TokensFigure + ", no daily cap";
            }

            ReserveLine = (spend.Reserve is { } kept && kept > 0 ? "The last " + NewsFormat.Whole(kept) + " are kept for gates. " : "")
                + "Resets at 00:00 " + NewsFormat.ZoneLabel(_zone) + ".";
        }

        if (cost is null)
        {
            CostLine = "";
            CostNote = "";
        }
        else
        {
            CostLine = cost.ByDay.TryGetValue(NewsFormat.IsoDay(asOf, _zone), out var usd) ? "Est. cost " + NewsFormat.Dollars(usd) : "No AI calls recorded today";
            CostNote = cost.Note;
        }
    }

    private void NotifyDecide()
    {
        OnPropertyChanged(nameof(CanDecide));
        OnPropertyChanged(nameof(CanApprove));
    }

    private void ShowPreview(PreviewOutcome outcome)
    {
        var arrived = outcome.State == PreviewState.Ready && _previewState != PreviewState.Ready;
        _previewState = outcome.State;
        HasPreview = outcome.State != PreviewState.None;
        PreviewReady = outcome.State == PreviewState.Ready;
        PreviewIsProblem = outcome.State == PreviewState.Refused;
        PreviewCanRetry = outcome.CanRetry;
        PreviewMessage = outcome.Message;
        PreviewShots = outcome.Shots;
        OnPropertyChanged(nameof(PreviewSettled));
        if (arrived)
        {
            // The pictures have just appeared: hold Approve for the usual second, so a key aimed at the old screen cannot land.
            _guard.Disarm();
        }

        NotifyDecide();
    }

    private void Move(int by)
    {
        var index = Selected is null ? -1 : Rows.IndexOf(Selected);
        for (var i = index + by; i >= 0 && i < Rows.Count; i += by)
        {
            if (Rows[i].IsItem)
            {
                SelectRow(Rows[i]);
                return;
            }
        }
    }

    private void ShowDetail(InboxRow? row)
    {
        var asOf = _status?.AsOf ?? DateTimeOffset.UnixEpoch;
        var detail = row?.Source switch
        {
            GateSnapshot g => GateDetail(g, asOf),
            WaitingRun w => WaitingDetail(w, asOf),
            FailedRun f => FailedDetail(f, asOf),
            ActiveRun a => RunDetail(a, asOf),
            QueuedRun q => new DetailText(Preset(q.Preset).Name + " " + q.ShortId, "Queued " + NewsFormat.Time(q.QueuedAt, asOf, _zone) + ", position " + NewsFormat.Whole(q.Position), HeldWords(q, asOf, _zone), ""),
            RecentRun r => new DetailText(Preset(r.Preset).Name + " " + r.ShortId, Capitalised(Words(r.Status)) + (r.FinishedAt is { } end ? ", finished " + NewsFormat.Time(end, asOf, _zone) : ""), r.Headline, ""),
            CredentialInfo c => new DetailText(c.Label + " is not set", "Used by " + c.UsedBy, "Until it is set, what uses it cannot run.", ""),
            _ => new DetailText("", "", "", ""),
        };

        var gate = row?.Source as GateSnapshot;
        HasDetail = row is not null;
        IsGateDetail = gate is not null;
        IsCredentialDetail = row?.Source is CredentialInfo;
        DetailHeading = detail.Heading;
        DetailMeta = detail.Meta;
        DetailBody = detail.Body;
        DetailReason = detail.Reason;
        HasReason = detail.Reason.Length > 0;
        SubjectText = gate?.SubjectText ?? "";
        IsPlanDetail = gate is { PlanText.Length: > 0 };
        NothingToWrite = gate is { PlanText.Length: > 0, NothingToWrite: true };
        ApproveLabel = NothingToWrite ? ApproveAndEnd : ApproveAndNext;
        HashLine = gate is { Refusal: null } ? "Answer bound to " + gate.Sha + ", recomputed from the fields it covers." : "";
        var gates = Rows.Count(r => r.Kind == InboxKind.Gate);
        GateCountLine = gate is null ? "" : NewsFormat.Whole(gates) + (gates == 1 ? " gate open." : " gates open. Approving moves to the next one.");
        NotifyDecide();
        OnPropertyChanged(nameof(RejectQuestion));
        _preview.Apply(gate);
    }

    private DetailText WaitingDetail(WaitingRun w, DateTimeOffset asOf)
    {
        var state = w.Kind == "form" ? "A form waits for your answer" : "Paused" + (w.PausedReason is { } r ? " (" + Words(r) + ")" : "");
        return new DetailText(Preset(w.Preset).Name + " " + w.ShortId, state + ", since " + NewsFormat.Time(w.Since, asOf, _zone), w.SummaryText, "");
    }

    private DetailText FailedDetail(FailedRun f, DateTimeOffset asOf)
    {
        var name = Preset(f.Preset).Name;
        var state = (f.Status == "skipped" ? "Skipped " : "Failed ") + NewsFormat.Time(f.FinishedAt, asOf, _zone);
        var after = f.FixedBy is { } by
            ? ". Superseded by " + by + (f.FixedAt is { } at ? ", which finished " + NewsFormat.Time(at, asOf, _zone) : "")
            : ". It leaves Needs you when a later " + name + " run succeeds";
        return new DetailText(name + " " + f.ShortId, state + after, "", f.Reason ?? "No reason was recorded.");
    }

    private DetailText GateDetail(GateSnapshot g, DateTimeOffset asOf) =>
        new(
            Preset(g.Preset).Name + " " + g.Run + ", gate " + g.Gate,
            "Round " + NewsFormat.Whole(g.Round) + ", waiting " + NewsFormat.Duration(asOf - g.Since) + ", opened " + NewsFormat.Time(g.Since, asOf, _zone),
            g.PlanText.Length > 0 ? g.PlanText : g.SummaryText,
            g.Refusal ?? "");

    private DetailText RunDetail(ActiveRun a, DateTimeOffset asOf)
    {
        var meta = "Running" + (a.StartedAt is { } s ? ", started " + NewsFormat.Time(s, asOf, _zone) : "") + (a.StepTitle is { } t ? ", at " + t : "")
            + (a.Done is { } d && a.Total is { } total ? ", " + NewsFormat.Whole(d) + " of " + NewsFormat.Whole(total) : "");
        var reason = a.Stalled ? "Stalled: no sign of life" + (a.LastSeenAt is { } seen ? " for " + NewsFormat.Duration(asOf - seen) : "") + "." : "";
        return new DetailText(a.Name + " " + a.ShortId, meta, "", reason);
    }

    // One answer, sent once. From the send until the refresh after it and the move to the next gate have finished,
    // the controls stay busy and the guard held, so a key pressed meanwhile cannot answer the decided gate again.
    private async Task DecideAsync(string command, GateTarget? target = null)
    {
        if (!CanDecide || (command == ApproveCommand && !CanApprove) || Selected?.Source is not GateSnapshot gate)
        {
            return;
        }

        if (target is not null && target != Target)
        {
            // A dialog asked about another gate, or another version of this one: send nothing.
            DecisionAnswer = "The gate changed while you were deciding. Nothing was sent; look again.";
            DecisionIsRefusal = true;
            return;
        }

        _busy = true;
        NotifyDecide();
        try
        {
            var reply = await _hotline.RequestAsync(command, AnswerArgs(gate, Note));
            _guard.Disarm();
            if (reply.Error is { } error)
            {
                ShowAnswer(gate, error.Text ?? error.Message, refusal: true);
                return;
            }

            var text = DeskData.Text(reply.Data, "text");
            if (command == ApproveCommand)
            {
                // The button moves on to the next gate, so the answer goes to the answer line.
                Answer(text, refusal: false);
                Note = "";
                await RefreshAfterAnswerAsync();
                MoveToNextGate(gate);
            }
            else
            {
                ShowAnswer(gate, text, refusal: false);
                await RefreshAfterAnswerAsync();
            }
        }
        catch (Exception e) when (e is IOException or TimeoutException or InvalidDataException or JsonException or KeyNotFoundException
            or InvalidOperationException or UnauthorizedAccessException)
        {
            // Nothing is retried: an H-tier command is never sent twice.
            ShowAnswer(gate, "Board could not send the answer: " + e.Message, refusal: true);
        }
        finally
        {
            _busy = false;
            _guard.Disarm();
            NotifyDecide();
        }
    }

    // An answer stays under the controls only while they still show the gate it answers; otherwise the answer line.
    private void ShowAnswer(GateSnapshot gate, string text, bool refusal)
    {
        if (Equals(Selected?.Source, gate))
        {
            DecisionAnswer = text;
            DecisionIsRefusal = refusal;
        }
        else
        {
            Answer(text, refusal);
        }
    }

    private void MoveToNextGate(GateSnapshot done)
    {
        var gates = Rows.Where(r => r.Kind == InboxKind.Gate).ToList();
        var at = gates.FindIndex(r => IsSameGate(r, done));
        var target = at >= 0 && at + 1 < gates.Count ? gates[at + 1] : gates.Find(r => !IsSameGate(r, done));
        if (target is not null)
        {
            SelectRow(target);
        }

        static bool IsSameGate(InboxRow row, GateSnapshot gate) => row.Source is GateSnapshot g && g.Run == gate.Run && g.Gate == gate.Gate;
    }

    private void Answer(string text, bool refusal)
    {
        AnswerLine = text;
        AnswerIsRefusal = refusal;
    }

    // The answer's args. Optional fields are left out, never sent as null (the fake Bureau matches fixtures exactly).
    private static byte[] AnswerArgs(GateSnapshot gate, string note)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var writer = new Utf8JsonWriter(buffer))
        {
            writer.WriteStartObject();
            writer.WriteString("run", gate.Run);
            writer.WriteString("gate", gate.Gate);
            writer.WriteNumber("round", gate.Round);
            writer.WriteString("subject_sha", gate.Sha);
            if (!string.IsNullOrWhiteSpace(note))
            {
                writer.WriteString("note", note.Trim());
            }

            writer.WriteEndObject();
        }

        return buffer.WrittenSpan.ToArray();
    }

    private sealed record DetailText(string Heading, string Meta, string Body, string Reason);
}

/// <summary>A gate as the controls showed it: its row and the hash of its subject. A dialog re-checks it before sending.</summary>
/// <param name="Key">The inbox row's key (run, gate and round).</param>
/// <param name="Sha">The subject hash shown.</param>
public sealed record GateTarget(string Key, string Sha);
