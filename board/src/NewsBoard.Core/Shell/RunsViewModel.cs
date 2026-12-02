using System.Buffers;
using System.Collections.ObjectModel;
using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;
using NewsBoard.Core.Hotline;

namespace NewsBoard.Core.Shell;

// The row types are XAML x:DataType targets: the XAML compiler writes setters for their properties in
// XamlTypeInfo.g.cs, so each positional parameter is redeclared { get; set; } in place of a record's init-only
// property (CS8852).

/// <summary>One row of the runs table, as finished strings (design/board.md W13).</summary>
/// <param name="Id">The short run id the detail and Cancel are asked with.</param>
/// <param name="Run">"Edition r_a7k2".</param>
/// <param name="Started">The start time in the service's zone; empty while queued.</param>
/// <param name="Took">Start to finish, or start to now while it runs.</param>
/// <param name="Tokens">The run's AI tokens as the daily cap counts them; empty when the service does not say.</param>
/// <param name="Result">The status in words; empty when it failed.</param>
/// <param name="ResultStrong">The status in words when it failed (bold ink, never crimson); empty otherwise.</param>
public sealed record RunRow(string Id, string Run, string Started, string Took, string Tokens, string Result, string ResultStrong)
{
    /// <summary>The short run id.</summary>
    public string Id { get; set; } = Id;

    /// <summary>"Edition r_a7k2".</summary>
    public string Run { get; set; } = Run;

    /// <summary>The start time; empty while queued.</summary>
    public string Started { get; set; } = Started;

    /// <summary>How long it took, or has taken so far.</summary>
    public string Took { get; set; } = Took;

    /// <summary>AI tokens counted for the run, or empty.</summary>
    public string Tokens { get; set; } = Tokens;

    /// <summary>The status in words; empty when it failed.</summary>
    public string Result { get; set; } = Result;

    /// <summary>The status in words when it failed; empty otherwise.</summary>
    public string ResultStrong { get; set; } = ResultStrong;

    /// <summary>The run is running: its result words show in <c>color.live</c> (design/board.md, live states).</summary>
    public bool IsRunning => Result == RunningWords;

    internal const string RunningWords = "Running";

    /// <summary>What a screen reader says for the row.</summary>
    public override string ToString() => Run + ", " + Result + ResultStrong + (Started.Length > 0 ? ", started " + Started + ", took " + Took : "");
}

/// <summary>One step of the open run.</summary>
/// <param name="Name">The step's title.</param>
/// <param name="Status">Status and progress in words; empty when it failed.</param>
/// <param name="StatusStrong">Status and progress when it failed; empty otherwise.</param>
/// <param name="Took">Start to finish, or start to now while it runs.</param>
public sealed record StepRow(string Name, string Status, string StatusStrong, string Took)
{
    /// <summary>The step's title.</summary>
    public string Name { get; set; } = Name;

    /// <summary>Status and progress in words; empty when it failed.</summary>
    public string Status { get; set; } = Status;

    /// <summary>Status and progress when it failed; empty otherwise.</summary>
    public string StatusStrong { get; set; } = StatusStrong;

    /// <summary>How long it took, or has taken so far.</summary>
    public string Took { get; set; } = Took;

    /// <summary>What a screen reader says for the row.</summary>
    public override string ToString() => Name + ", " + Status + StatusStrong + (Took.Length > 0 ? ", " + Took : "");
}

/// <summary>One AI call of the open run, from <c>run.show</c>'s <c>ai_calls</c>.</summary>
/// <param name="Time">When, in the service's zone.</param>
/// <param name="Step">The AI step, A1 to A12.</param>
/// <param name="Model">The model as recorded.</param>
/// <param name="TokensIn">"4,400 in".</param>
/// <param name="TokensOut">"950 out".</param>
/// <param name="Outcome">How the call ended, in words; empty when it failed.</param>
/// <param name="OutcomeStrong">How the call ended when it did not succeed (bold ink, never crimson); empty otherwise.</param>
public sealed record AiCallRow(string Time, string Step, string Model, string TokensIn, string TokensOut, string Outcome, string OutcomeStrong)
{
    /// <summary>When, in the service's zone.</summary>
    public string Time { get; set; } = Time;

    /// <summary>The AI step.</summary>
    public string Step { get; set; } = Step;

    /// <summary>The model as recorded.</summary>
    public string Model { get; set; } = Model;

    /// <summary>Input tokens, "4,400 in".</summary>
    public string TokensIn { get; set; } = TokensIn;

    /// <summary>Output tokens, "950 out".</summary>
    public string TokensOut { get; set; } = TokensOut;

    /// <summary>How the call ended, in words; empty when it did not succeed.</summary>
    public string Outcome { get; set; } = Outcome;

    /// <summary>How the call ended when it did not succeed; empty otherwise.</summary>
    public string OutcomeStrong { get; set; } = OutcomeStrong;

    /// <summary>What a screen reader says for the row.</summary>
    public override string ToString() => Time + ", " + Step + ", " + Model + ", " + TokensIn + ", " + TokensOut + ", " + Outcome + OutcomeStrong;
}

/// <summary>One service log line about the open run.</summary>
/// <param name="Time">When, in the service's zone.</param>
/// <param name="Level">"Warning" or "Error"; empty for information.</param>
/// <param name="Message">The line as the service logged it.</param>
public sealed record LogRow(string Time, string Level, string Message)
{
    /// <summary>When, in the service's zone.</summary>
    public string Time { get; set; } = Time;

    /// <summary>"Warning" or "Error"; empty for information.</summary>
    public string Level { get; set; } = Level;

    /// <summary>The line as the service logged it.</summary>
    public string Message { get; set; } = Message;

    /// <summary>What a screen reader says for the row.</summary>
    public override string ToString() => Time + ", " + (Level.Length > 0 ? Level + ", " : "") + Message;
}

/// <summary>
/// Runs (design/board.md, "Information architecture"): every run newest first from <c>run.list</c>, and one run's
/// steps, AI calls and Wrap from <c>run.show</c>, its log from <c>service.log</c>, and Cancel (<c>run.cancel</c>, H tier).
/// The collections are passed in so the app can hand over its <c>GeneratedWinRTExposedType</c> types (AOT).
/// </summary>
public sealed partial class RunsViewModel : ObservableObject
{
    private const string RunList = "run.list";
    private const string RunShow = "run.show";
    private const string RunCancel = "run.cancel";
    private const string ServiceLog = "service.log";
    private const int PageSize = 100;

    // shortcut: the log is the newest 500 lines of the service's in-memory ring, filtered to the open run. Switch to
    // a per-run log read when the Hotline has one.
    private const int LogLimit = 500;

    private readonly IHotline _hotline;
    private readonly TimeProvider _time;
    private readonly Func<TimeZoneInfo> _zone;

    // The status board's stalled runs (the Desk's last read): run.list has no stalled flag, and a stalled run is not live.
    private readonly Func<IReadOnlySet<string>> _stalled;
    private string? _cursor;

    // Bumped by every OpenAsync, so a slower reply for a run no longer open cannot overwrite the detail.
    private int _generation;

    /// <summary>A Runs screen that reads through <paramref name="hotline"/>; times in <paramref name="zone"/>; a running run in <paramref name="stalled"/> reads "Stalled".</summary>
    public RunsViewModel(
        IHotline hotline,
        HTierGuard guard,
        TimeProvider time,
        Func<TimeZoneInfo> zone,
        ObservableCollection<RunRow> runs,
        ObservableCollection<StepRow> steps,
        ObservableCollection<LogRow> log,
        ObservableCollection<AiCallRow> aiCalls,
        Func<IReadOnlySet<string>>? stalled = null)
    {
        _hotline = hotline;
        _stalled = stalled ?? (() => new HashSet<string>(StringComparer.Ordinal));
        _time = time;
        _zone = zone;
        Guard = guard;
        Runs = runs;
        Steps = steps;
        Log = log;
        AiCalls = aiCalls;
        ZoneLine = "";
        ListAnswer = "";
        OpenRun = "";
        ShownRun = "";
        Heading = "";
        Meta = "Choose a run to see its steps, log and Wrap.";
        Figures = "";
        FailureReason = "";
        WrapText = "";
        WrapFacts = "";
        LogAnswer = "";
        AiCallsNote = "";
        Answer = "";
        AnswerStrong = "";
    }

    /// <summary>The shell's high-tier guard; Cancel binds <c>IsEnabled</c> to it.</summary>
    public HTierGuard Guard { get; }

    /// <summary>Every run loaded so far, newest first.</summary>
    public ObservableCollection<RunRow> Runs { get; }

    /// <summary>The open run's steps.</summary>
    public ObservableCollection<StepRow> Steps { get; }

    /// <summary>The open run's log lines, oldest first.</summary>
    public ObservableCollection<LogRow> Log { get; }

    /// <summary>The open run's newest AI calls, newest first (the service sends at most 100).</summary>
    public ObservableCollection<AiCallRow> AiCalls { get; }

    /// <summary>"Times in IST", named once for the screen.</summary>
    [ObservableProperty]
    public partial string ZoneLine { get; private set; }

    /// <summary>Why the list could not be read, in words; empty when it was.</summary>
    [ObservableProperty]
    public partial string ListAnswer { get; private set; }

    /// <summary>Whether <c>run.list</c> has an older page.</summary>
    [ObservableProperty]
    public partial bool HasOlder { get; private set; }

    /// <summary>The short id of the open run; empty when none is open.</summary>
    [ObservableProperty]
    public partial string OpenRun { get; private set; }

    /// <summary>
    /// The short id of the run whose detail is on screen, set with <see cref="Heading"/>; empty when none is. The
    /// Cancel dialog names and sends this run, never <see cref="OpenRun"/>, which changes before its reply arrives.
    /// </summary>
    [ObservableProperty]
    public partial string ShownRun { get; private set; }

    /// <summary>Whether a run's detail is showing.</summary>
    [ObservableProperty]
    public partial bool IsOpen { get; private set; }

    /// <summary>"Edition r_a7k2".</summary>
    [ObservableProperty]
    public partial string Heading { get; private set; }

    /// <summary>The service's code-rendered sentence about the run, a hint when none is open, or why it could not be read.</summary>
    [ObservableProperty]
    public partial string Meta { get; private set; }

    /// <summary>"Took 2 h 59 min, 2,061,000 AI tokens": the list's figures, which a narrow list leaves out.</summary>
    [ObservableProperty]
    public partial string Figures { get; private set; }

    /// <summary>Whether the run failed with a reason.</summary>
    [ObservableProperty]
    public partial bool HasFailure { get; private set; }

    /// <summary>The Wrap's reason for a failed run.</summary>
    [ObservableProperty]
    public partial string FailureReason { get; private set; }

    /// <summary>Whether the run has not ended, so Cancel applies.</summary>
    [ObservableProperty]
    public partial bool CanCancel { get; private set; }

    /// <summary>Whether the run has its Wrap (it has ended).</summary>
    [ObservableProperty]
    public partial bool HasWrap { get; private set; }

    /// <summary>The Wrap's own text.</summary>
    [ObservableProperty]
    public partial string WrapText { get; private set; }

    /// <summary>The Wrap's reason, tokens, counts, approvals and unpublished pages, one per line; or why there is none yet.</summary>
    [ObservableProperty]
    public partial string WrapFacts { get; private set; }

    /// <summary>How many AI calls the run made and whether the list is cut ("Showing newest 100 of 380 AI calls."), or why there are none.</summary>
    [ObservableProperty]
    public partial string AiCallsNote { get; private set; }

    /// <summary>Why the log is empty or could not be read.</summary>
    [ObservableProperty]
    public partial string LogAnswer { get; private set; }

    /// <summary>The service's answer to Cancel.</summary>
    [ObservableProperty]
    public partial string Answer { get; private set; }

    /// <summary>A refused Cancel, in words (bold ink, never crimson).</summary>
    [ObservableProperty]
    public partial string AnswerStrong { get; private set; }

    /// <summary>Reads the newest page of runs, then the open run again.</summary>
    public async Task RefreshAsync(CancellationToken cancellationToken = default)
    {
        ListAnswer = "";
        try
        {
            var reply = await _hotline.RequestAsync(RunList, Args(w => w.WriteNumber("limit", PageSize)), cancellationToken);
            if (reply.Error is { } error)
            {
                ListAnswer = Words(error);
                return;
            }

            Runs.Clear();
            AddPage(reply.Data);
        }
        catch (Exception e) when (IsServiceProblem(e))
        {
            ListAnswer = e.Message;
            return;
        }

        if (OpenRun.Length > 0)
        {
            await OpenAsync(OpenRun, cancellationToken);
        }
    }

    /// <summary>
    /// Opens a run when none is open: the newest failed run in the list, else the newest run (design/board.md V2).
    /// The page calls it after its first refresh, so the detail never starts empty while runs exist.
    /// </summary>
    public Task OpenFirstAsync(CancellationToken cancellationToken = default) =>
        OpenRun.Length > 0 || Runs.Count == 0
            ? Task.CompletedTask
            : OpenAsync((Runs.FirstOrDefault(r => r.ResultStrong.Length > 0) ?? Runs[0]).Id, cancellationToken);

    /// <summary>Adds the next older page of runs.</summary>
    public async Task LoadOlderAsync(CancellationToken cancellationToken = default)
    {
        if (_cursor is not { } cursor)
        {
            return;
        }

        try
        {
            var args = Args(w =>
            {
                w.WriteNumber("limit", PageSize);
                w.WriteString("cursor", cursor);
            });
            var reply = await _hotline.RequestAsync(RunList, args, cancellationToken);
            if (reply.Error is { } error)
            {
                ListAnswer = Words(error);
                return;
            }

            AddPage(reply.Data);
        }
        catch (Exception e) when (IsServiceProblem(e))
        {
            ListAnswer = e.Message;
        }
    }

    /// <summary>Shows one run: its steps, Wrap and log. Disarms the guard, since Cancel now acts on another snapshot.</summary>
    public async Task OpenAsync(string run, CancellationToken cancellationToken = default)
    {
        var generation = ++_generation;
        if (run != OpenRun)
        {
            // Until run.show answers, the detail on screen is the previous run's: Cancel must not act on it (ADR 0019 6.4).
            Guard.Disarm();
            CanCancel = false;
            Answer = "";
            AnswerStrong = "";
        }

        OpenRun = run;
        string runId;
        try
        {
            var reply = await _hotline.RequestAsync(RunShow, Args(w => w.WriteString("run", run)), cancellationToken);
            if (generation != _generation)
            {
                return;
            }

            if (reply.Error is { } error)
            {
                Close(Words(error));
                return;
            }

            // A reply about another run must never show under this one (Cancel would name the wrong run).
            var answered = reply.Data.GetProperty("run");
            if (Text(answered, "short_id") != run && Text(answered, "run_id") != run)
            {
                Close("The service answered about " + Text(answered, "short_id") + " when Board asked for " + run + ", so nothing is shown. Choose the run again or Refresh.");
                return;
            }

            runId = ShowDetail(reply.Data);
            Guard.Disarm();
        }
        catch (Exception e) when (IsServiceProblem(e))
        {
            if (generation == _generation)
            {
                Close(e.Message);
            }

            return;
        }

        // The log is read on its own: a log that cannot be read leaves a good detail, and Cancel, in place.
        try
        {
            var log = await _hotline.RequestAsync(ServiceLog, Args(w => w.WriteNumber("limit", LogLimit)), cancellationToken);
            if (generation == _generation)
            {
                ShowLog(log, runId);
            }
        }
        catch (Exception e) when (IsServiceProblem(e))
        {
            if (generation == _generation)
            {
                Log.Clear();
                LogAnswer = e.Message;
            }
        }
    }

    /// <summary>
    /// Sends <c>run.cancel</c> for <paramref name="run"/> once (the dialog has asked), then reads the list again. Sends
    /// nothing unless <paramref name="run"/> is the run shown and Cancel still applies to it.
    /// </summary>
    public async Task CancelAsync(string run, CancellationToken cancellationToken = default)
    {
        Answer = "";
        AnswerStrong = "";
        if (!CanCancel || run != ShownRun)
        {
            AnswerStrong = "The run on screen changed, so nothing was sent.";
            return;
        }

        try
        {
            var reply = await _hotline.RequestAsync(RunCancel, Args(w => w.WriteString("run", run)), cancellationToken);
            if (reply.Error is { } error)
            {
                AnswerStrong = Words(error);
                return;
            }

            Answer = Text(reply.Data, "text");
        }
        catch (Exception e) when (IsServiceProblem(e))
        {
            AnswerStrong = e.Message;
            return;
        }

        await RefreshAsync(cancellationToken);
    }

    private void AddPage(JsonElement data)
    {
        var now = _time.GetUtcNow();
        var zone = _zone();
        ZoneLine = "Times in " + NewsFormat.ZoneLabel(zone);
        foreach (var item in data.GetProperty("items").EnumerateArray())
        {
            var status = Text(item, "status");
            var shortId = Text(item, "short_id");
            var started = At(item, "started_at");
            var words = status == "running" && _stalled().Contains(shortId) ? "Stalled" : RunWords(status);
            var failed = status == "failed";
            Runs.Add(new RunRow(
                shortId,
                Title(Text(item, "preset")) + " " + shortId,
                started is { } startedAt ? NewsFormat.Time(startedAt, now, zone) : "",
                started is { } start ? NewsFormat.Duration((At(item, "finished_at") ?? now) - start) : "",
                item.TryGetProperty("tokens", out var tokens) && tokens.ValueKind == JsonValueKind.Number ? NewsFormat.Whole(tokens.GetInt64()) : "",
                failed ? "" : words,
                failed ? words : ""));
        }

        _cursor = data.TryGetProperty("next_cursor", out var next) ? next.GetString() : null;
        HasOlder = _cursor is not null;
    }

    // Fills the detail from run.show's data and returns the run's uuid, which log lines carry.
    private string ShowDetail(JsonElement data)
    {
        var now = _time.GetUtcNow();
        var run = data.GetProperty("run");
        var status = Text(run, "status");
        ShownRun = Text(run, "short_id");
        Heading = Text(run, "preset_name") + " " + ShownRun;
        Meta = Text(data, "text");
        Figures = Runs.FirstOrDefault(r => r.Id == ShownRun) is { Took.Length: > 0 } row
            ? "Took " + row.Took + (row.Tokens.Length > 0 ? ", " + row.Tokens + " AI tokens" : "")
            : "";
        CanCancel = status is not ("succeeded" or "failed" or "cancelled" or "skipped");

        Steps.Clear();
        foreach (var step in data.GetProperty("steps").EnumerateArray())
        {
            var stepStatus = Text(step, "status");
            var words = StepWords(stepStatus) + ProgressWords(step.GetProperty("progress"));
            var started = At(step, "started_at");
            var failed = stepStatus == "failed";
            Steps.Add(new StepRow(
                Text(step, "title"),
                failed ? "" : words,
                failed ? words : "",
                started is { } start ? NewsFormat.Duration((At(step, "finished_at") ?? now) - start) : ""));
        }

        ShowAiCalls(data, now);

        var wrap = data.GetProperty("wrap");
        HasWrap = wrap.ValueKind == JsonValueKind.Object;
        var reason = HasWrap && wrap.GetProperty("reason").ValueKind == JsonValueKind.String ? Text(wrap, "reason") : "";
        FailureReason = status == "failed" ? reason : "";
        HasFailure = FailureReason.Length > 0;
        WrapText = HasWrap ? Text(wrap, "text") : "";
        WrapFacts = HasWrap ? Facts(wrap, HasFailure ? "" : reason) : "No Wrap yet: the service writes it when the run ends.";
        IsOpen = true;
        return Text(run, "run_id");
    }

    private void ShowAiCalls(JsonElement data, DateTimeOffset now)
    {
        AiCalls.Clear();
        if (!data.TryGetProperty("ai_calls", out var calls) || calls.ValueKind != JsonValueKind.Object)
        {
            // A service from before the Hotline carried them.
            AiCallsNote = "AI calls are not available from this service.";
            return;
        }

        var zone = _zone();
        foreach (var call in calls.GetProperty("items").EnumerateArray())
        {
            var outcome = Text(call, "outcome");
            var words = outcome.Length == 0 ? outcome : char.ToUpperInvariant(outcome[0]) + outcome[1..].Replace('_', ' ');
            var succeeded = outcome == "success";
            AiCalls.Add(new AiCallRow(
                NewsFormat.Time(call.GetProperty("at").GetDateTimeOffset(), now, zone),
                Text(call, "step"),
                Text(call, "model"),
                Whole(call, "tokens_in") + " in",
                Whole(call, "tokens_out") + " out",
                succeeded ? words : "",
                succeeded ? "" : words));
        }

        var total = calls.GetProperty("total").GetInt64();
        AiCallsNote = total == 0
            ? "The run has made no AI calls."
            : total > AiCalls.Count
                ? "Showing newest " + NewsFormat.Whole(AiCalls.Count) + " of " + NewsFormat.Whole(total) + " AI calls."
                : NewsFormat.Whole(total) + (total == 1 ? " AI call." : " AI calls.");
    }

    private void ShowLog(HotlineReply reply, string runId)
    {
        Log.Clear();
        if (reply.Error is { } error)
        {
            LogAnswer = Words(error);
            return;
        }

        var now = _time.GetUtcNow();
        var zone = _zone();
        foreach (var line in reply.Data.GetProperty("items").EnumerateArray())
        {
            if (line.GetProperty("run_id").ValueKind == JsonValueKind.String && Text(line, "run_id") == runId)
            {
                var level = Text(line, "level") switch
                {
                    "warn" => "Warning",
                    "error" => "Error",
                    _ => "",
                };
                Log.Add(new LogRow(NewsFormat.Time(line.GetProperty("at").GetDateTimeOffset(), now, zone), level, Text(line, "message")));
            }
        }

        LogAnswer = Log.Count == 0 ? "The service's recent log has no lines about this run." : "";
    }

    private void Close(string why)
    {
        IsOpen = false;
        ShownRun = "";
        Heading = "";
        Meta = why;
        Figures = "";
        HasFailure = false;
        FailureReason = "";
        CanCancel = false;
        HasWrap = false;
        WrapText = "";
        WrapFacts = "";
        LogAnswer = "";
        AiCallsNote = "";
        Steps.Clear();
        Log.Clear();
        AiCalls.Clear();
    }

    private static string Facts(JsonElement wrap, string reason)
    {
        var lines = new List<string>();
        if (reason.Length > 0)
        {
            lines.Add("Reason: " + reason);
        }

        if (wrap.GetProperty("tokens") is { ValueKind: JsonValueKind.Object } tokens)
        {
            lines.Add("Tokens: " + Whole(tokens, "input") + " input, " + Whole(tokens, "output") + " output, "
                + Whole(tokens, "cache_read") + " cache read, " + Whole(tokens, "cache_creation") + " cache creation");
        }

        var counts = wrap.GetProperty("counts").EnumerateObject()
            .Select(c => c.Name.Replace('_', ' ') + " " + NewsFormat.Whole(c.Value.GetInt64()))
            .ToList();
        if (counts.Count > 0)
        {
            lines.Add("Counts: " + string.Join(", ", counts));
        }

        foreach (var approval in wrap.GetProperty("approvals").EnumerateArray())
        {
            lines.Add("Gate " + Text(approval, "gate") + ", round " + Whole(approval, "round") + ": " + Text(approval, "decision"));
        }

        foreach (var page in wrap.GetProperty("unresolved_publishes").EnumerateArray())
        {
            lines.Add("Not published: " + Text(page, "page_id") + ", " + Text(page, "reason"));
        }

        return string.Join('\n', lines);
    }

    private static string RunWords(string status) => status switch
    {
        "queued" => "Queued",
        "running" => RunRow.RunningWords,
        "waiting_approval" => "Waiting for approval",
        "waiting_ai" => "Waiting for AI",
        "pausing" => "Pausing",
        "paused" => "Paused",
        "succeeded" => "Succeeded",
        "failed" => "Failed",
        "cancelled" => "Cancelled",
        "skipped" => "Skipped",
        _ => status,
    };

    private static string StepWords(string status) => status switch
    {
        "pending" => "Not started",
        "running" => "Running",
        "done" => "Done",
        "skipped" => "Skipped",
        "failed" => "Failed",
        _ => status,
    };

    // ", 41 of 120, 2 failed" or ", 41"; empty without progress.
    private static string ProgressWords(JsonElement progress)
    {
        if (progress.ValueKind != JsonValueKind.Object)
        {
            return "";
        }

        var total = progress.GetProperty("total");
        var words = ", " + Whole(progress, "done") + (total.ValueKind == JsonValueKind.Number ? " of " + NewsFormat.Whole(total.GetInt64()) : "");
        return progress.TryGetProperty("failed", out var failed) && failed.GetInt64() > 0
            ? words + ", " + NewsFormat.Whole(failed.GetInt64()) + " failed"
            : words;
    }

    // "edition" to "Edition": run.list carries the preset id, not its name.
    private static string Title(string preset) => preset.Length == 0 ? preset : char.ToUpperInvariant(preset[0]) + preset[1..];

    private static string Text(JsonElement element, string name) => element.GetProperty(name).GetString() ?? "";

    private static string Whole(JsonElement element, string name) => NewsFormat.Whole(element.GetProperty(name).GetInt64());

    private static DateTimeOffset? At(JsonElement element, string name) =>
        element.GetProperty(name) is { ValueKind: JsonValueKind.String } at ? at.GetDateTimeOffset() : null;

    private static string Words(HotlineError error) => error.Text ?? error.Message;

    private static bool IsServiceProblem(Exception e) =>
        e is IOException or TimeoutException or InvalidDataException or JsonException or UnauthorizedAccessException
            or KeyNotFoundException or InvalidOperationException or FormatException;

    private static ReadOnlyMemory<byte> Args(Action<Utf8JsonWriter> write)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var writer = new Utf8JsonWriter(buffer))
        {
            writer.WriteStartObject();
            write(writer);
            writer.WriteEndObject();
        }

        return buffer.WrittenMemory;
    }
}
