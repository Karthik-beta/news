using System.Globalization;
using System.Text.Json;

namespace NewsBoard.Core.Desk;

// shortcut: the Desk reads its replies by hand from the contract shapes (contracts/hotline/commands: status, run.list,
// run.presets, credential.list, usage.history). When ContractGen (ADR 0019 section 8) generates NewsBoard.Contracts,
// these readers map from the generated types instead; every read is in this file so the swap touches one place.
// Hashed objects (a gate's summary and preview) are never typed: GateSnapshot keeps their received bytes.

/// <summary>A preset's display name and slot, from <c>run.presets</c>.</summary>
internal sealed record PresetInfo(string Name, bool Heavy);

/// <summary>An item of <c>status.waiting</c>: a gate, a form or a paused run.</summary>
internal sealed record WaitingRun(string Kind, string ShortId, string Preset, DateTimeOffset Since, string SummaryText, GateSnapshot? Gate, string? PausedReason);

/// <summary>An item of <c>status.running</c>.</summary>
internal sealed record ActiveRun(string ShortId, string Preset, string Name, bool Heavy, DateTimeOffset? StartedAt, DateTimeOffset? LastSeenAt, bool Stalled, string? StepTitle, long? Done, long? Total);

/// <summary>An item of <c>status.queued</c>, the Lineup.</summary>
internal sealed record QueuedRun(long Position, string ShortId, string Preset, DateTimeOffset QueuedAt, DateTimeOffset? StartBy, string HeldBy);

/// <summary>An item of <c>status.problems.failed_runs</c>. Open while <see cref="FixedBy"/> is null.</summary>
internal sealed record FailedRun(string ShortId, string Preset, string Status, DateTimeOffset FinishedAt, string? Reason, string? FixedBy, DateTimeOffset? FixedAt);

/// <summary>An item of <c>run.list</c>.</summary>
internal sealed record RecentRun(string ShortId, string Preset, string Status, DateTimeOffset? StartedAt, DateTimeOffset? FinishedAt, string Headline);

/// <summary>A schedule's next start or a Diary release, from <c>status.due</c>.</summary>
internal sealed record DueAt(string What, DateTimeOffset At, bool TierOne);

/// <summary><c>status.problems.usage</c>: Bureau tokens today against the daily cap.</summary>
internal sealed record SpendToday(bool Known, long? Tokens, long? Cap, long? Reserve);

/// <summary>A credential from <c>credential.list</c>.</summary>
internal sealed record CredentialInfo(string Name, string Label, string UsedBy, bool IsSet);

/// <summary><c>usage.history</c>: the recorded cost per local day and the label every cost figure carries.</summary>
internal sealed record CostDays(string Note, IReadOnlyDictionary<string, decimal> ByDay);

/// <summary>The status board (<c>status</c>), as far as the Desk reads it.</summary>
internal sealed record StatusBoard(
    DateTimeOffset AsOf,
    string TimeZone,
    IReadOnlyList<ActiveRun> Running,
    IReadOnlyList<WaitingRun> Waiting,
    IReadOnlyList<QueuedRun> Queued,
    IReadOnlyList<DueAt> Schedules,
    IReadOnlyList<DueAt> Releases,
    IReadOnlyList<FailedRun> Failed,
    SpendToday Spend,
    string NextReason,
    string? NextRun);

/// <summary>Reads the Desk's replies. Throws <see cref="KeyNotFoundException"/> or <see cref="InvalidOperationException"/> on a shape it cannot read.</summary>
internal static class DeskData
{
    public static StatusBoard Status(JsonElement data)
    {
        var due = data.GetProperty("due");
        var problems = data.GetProperty("problems");
        var usage = problems.GetProperty("usage");
        var next = data.GetProperty("next");
        return new StatusBoard(
            At(data, "as_of"),
            Text(data, "time_zone"),
            [.. Items(data, "running").Select(Active)],
            [.. Items(data, "waiting").Select(Waiting)],
            [.. Items(data, "queued").Select(Queued)],
            [.. Items(due, "schedules").Select(s => new DueAt(Text(s, "preset"), At(s, "next_at"), false))],
            [.. Items(due, "diary").Where(d => AtOrNull(d, "expected_at") is not null).Select(d => new DueAt(Text(d, "title"), At(d, "expected_at"), Whole(d, "tier") == 1))],
            [.. Items(problems, "failed_runs").Select(Failed)],
            new SpendToday(usage.GetProperty("known").GetBoolean(), Whole(usage, "bureau_today"), Whole(usage, "cap_today"), Whole(usage, "reserve_today")),
            Text(next, "reason"),
            TextOrNull(next, "short_id"));
    }

    public static Dictionary<string, PresetInfo> Presets(JsonElement data) =>
        Items(data, "items").ToDictionary(p => Text(p, "id"), p => new PresetInfo(Text(p, "name"), p.GetProperty("heavy").GetBoolean()), StringComparer.Ordinal);

    public static List<RecentRun> Recent(JsonElement data) =>
    [
        .. Items(data, "items").Select(r => new RecentRun(
            Text(r, "short_id"), Text(r, "preset"), Text(r, "status"), AtOrNull(r, "started_at"), AtOrNull(r, "finished_at"), Text(r, "headline"))),
    ];

    public static List<CredentialInfo> Credentials(JsonElement data) =>
    [
        .. Items(data, "items").Select(c => new CredentialInfo(Text(c, "name"), Text(c, "label"), Text(c, "used_by"), c.GetProperty("set").GetBoolean())),
    ];

    public static CostDays Cost(JsonElement data) =>
        new(Text(data, "cost_note"), Items(data, "items").ToDictionary(d => Text(d, "day"), d => d.GetProperty("est_cost_usd").GetDecimal(), StringComparer.Ordinal));

    private static ActiveRun Active(JsonElement r)
    {
        var step = Child(r, "step");
        var progress = Child(r, "progress");
        return new ActiveRun(
            Text(r, "short_id"),
            Text(r, "preset"),
            Text(r, "preset_name"),
            r.GetProperty("heavy").GetBoolean(),
            AtOrNull(r, "started_at"),
            AtOrNull(r, "last_seen_at"),
            r.GetProperty("stalled").GetBoolean(),
            step is { } s ? Text(s, "title") : null,
            progress is { } p ? Whole(p, "done") : null,
            progress is { } q ? Whole(q, "total") : null);
    }

    private static WaitingRun Waiting(JsonElement w) =>
        new(
            Text(w, "kind"),
            Text(w, "short_id"),
            Text(w, "preset"),
            At(w, "since"),
            Text(w.GetProperty("summary"), "text"),
            Child(w, "gate") is { } gate ? GateSnapshot.Read(gate) : null,
            TextOrNull(w, "paused_reason"));

    private static QueuedRun Queued(JsonElement q) =>
        new(Whole(q, "position") ?? 0, Text(q, "short_id"), Text(q, "preset"), At(q, "queued_at"), AtOrNull(q, "start_by"), Text(q, "held_by"));

    private static FailedRun Failed(JsonElement f)
    {
        var fixedBy = Child(f, "superseded_by");
        return new FailedRun(
            Text(f, "short_id"),
            Text(f, "preset"),
            Text(f, "status"),
            At(f, "finished_at"),
            TextOrNull(f, "reason"),
            fixedBy is { } a ? Text(a, "run") : null,
            fixedBy is { } b ? At(b, "finished_at") : null);
    }

    internal static string Text(JsonElement e, string name) =>
        e.GetProperty(name).GetString() ?? throw new InvalidOperationException(name + " is null.");

    internal static string? TextOrNull(JsonElement e, string name) =>
        e.TryGetProperty(name, out var v) && v.ValueKind == JsonValueKind.String ? v.GetString() : null;

    private static long? Whole(JsonElement e, string name) =>
        e.TryGetProperty(name, out var v) && v.ValueKind == JsonValueKind.Number ? v.GetInt64() : null;

    internal static DateTimeOffset At(JsonElement e, string name) =>
        DateTimeOffset.Parse(Text(e, name), CultureInfo.InvariantCulture, DateTimeStyles.AssumeUniversal);

    private static DateTimeOffset? AtOrNull(JsonElement e, string name) =>
        TextOrNull(e, name) is { } text ? DateTimeOffset.Parse(text, CultureInfo.InvariantCulture, DateTimeStyles.AssumeUniversal) : null;

    private static JsonElement? Child(JsonElement e, string name) =>
        e.TryGetProperty(name, out var v) && v.ValueKind == JsonValueKind.Object ? v : null;

    private static JsonElement.ArrayEnumerator Items(JsonElement e, string name) => e.GetProperty(name).EnumerateArray();
}
