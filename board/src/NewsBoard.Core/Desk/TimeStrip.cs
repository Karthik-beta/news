namespace NewsBoard.Core.Desk;

/// <summary>The time strip's three lanes, top to bottom.</summary>
public enum StripLane
{
    /// <summary>Runs that take the heavy slot.</summary>
    Heavy,

    /// <summary>Every other run.</summary>
    Light,

    /// <summary>Diary releases.</summary>
    Releases,
}

/// <summary>How a mark is drawn (design/board.md, "The Desk", item 1).</summary>
public enum StripMarkKind
{
    /// <summary>A finished run: a bar in <c>chart.context</c>.</summary>
    Past,

    /// <summary>The running run: a bar in ink, to now.</summary>
    Running,

    /// <summary>A failed run: <c>chart.neutral</c>, its label in bold ink.</summary>
    Failed,

    /// <summary>A scheduled start: a dashed outline.</summary>
    Scheduled,

    /// <summary>A gate waiting: a crimson tick when it opened and a dotted crimson line to now.</summary>
    Gate,

    /// <summary>A Diary release: a 1 epx tick.</summary>
    Release,

    /// <summary>A tier-1 Diary release: a 2 epx tick.</summary>
    KeyRelease,
}

/// <summary>One mark. <see cref="From"/> and <see cref="To"/> are fractions of the strip's width (0 to 1).</summary>
/// <param name="Lane">Which lane.</param>
/// <param name="Kind">How it is drawn.</param>
/// <param name="From">Start, 0 to 1.</param>
/// <param name="To">End, 0 to 1; equal to <paramref name="From"/> for a point.</param>
/// <param name="Label">Its words: drawn for failed and running runs, a tooltip for the rest.</param>
/// <param name="RowKey">The inbox row it selects when clicked, or null.</param>
public sealed record StripMark(StripLane Lane, StripMarkKind Kind, double From, double To, string Label, string? RowKey);

/// <summary>An hour line every 3 hours; <paramref name="EverySix"/> ones stay when the strip is under 700 epx.</summary>
/// <param name="At">Where, 0 to 1.</param>
/// <param name="Label"><c>09:00</c>, or the date at midnight.</param>
/// <param name="EverySix">On a 6-hour boundary.</param>
public sealed record StripHour(double At, string Label, bool EverySix);

/// <summary>The Desk's time strip: 36 hours, from 12 hours ago to 24 hours ahead, with a Now line.</summary>
/// <param name="Marks">Runs, schedules, gates and releases.</param>
/// <param name="Hours">Hour lines.</param>
/// <param name="Now">Where the Now line is, 0 to 1.</param>
/// <param name="Description">The strip in words, for screen readers.</param>
public sealed record TimeStripModel(IReadOnlyList<StripMark> Marks, IReadOnlyList<StripHour> Hours, double Now, string Description)
{
    private static readonly TimeSpan Before = TimeSpan.FromHours(12);
    private static readonly TimeSpan Span = TimeSpan.FromHours(36);

    /// <summary>Before the first status reply.</summary>
    public static TimeStripModel Empty { get; } = new([], [], Before / Span, "");

    internal static TimeStripModel Build(StatusBoard status, IReadOnlyList<RecentRun> recent, Func<string, PresetInfo> preset, TimeZoneInfo zone)
    {
        var start = status.AsOf - Before;
        var marks = new List<StripMark>();

        foreach (var run in recent)
        {
            if (run.FinishedAt is { } end && run.StartedAt is { } begin && run.Status is not ("failed" or "skipped"))
            {
                Add(Lane(run.Preset), StripMarkKind.Past, begin, end, preset(run.Preset).Name + " " + run.ShortId, "recent:" + run.ShortId);
            }
        }

        foreach (var run in status.Failed)
        {
            var began = recent.FirstOrDefault(r => r.ShortId == run.ShortId)?.StartedAt ?? run.FinishedAt;
            var key = run.FixedBy is null ? "failed:" : "recent:";
            Add(Lane(run.Preset), StripMarkKind.Failed, began, run.FinishedAt, preset(run.Preset).Name + " failed " + NewsFormat.Clock(run.FinishedAt, zone), key + run.ShortId);
        }

        foreach (var run in status.Running)
        {
            Add(run.Heavy ? StripLane.Heavy : StripLane.Light, StripMarkKind.Running, run.StartedAt ?? status.AsOf, status.AsOf, run.Name + " " + run.ShortId, "running:" + run.ShortId);
        }

        foreach (var wait in status.Waiting.Where(w => w.Kind == "gate"))
        {
            Add(Lane(wait.Preset), StripMarkKind.Gate, wait.Since, status.AsOf, preset(wait.Preset).Name + " " + wait.ShortId + " waits for you", DeskViewModel.WaitingKey(wait));
        }

        foreach (var due in status.Schedules)
        {
            Add(Lane(due.What), StripMarkKind.Scheduled, due.At, due.At, preset(due.What).Name + " at " + NewsFormat.Clock(due.At, zone), null);
        }

        foreach (var release in status.Releases)
        {
            Add(StripLane.Releases, release.TierOne ? StripMarkKind.KeyRelease : StripMarkKind.Release, release.At, release.At, release.What + ", " + NewsFormat.Clock(release.At, zone), null);
        }

        var running = status.Running.Count;
        var failed = status.Failed.Count(f => f.FixedBy is null);
        var gates = status.Waiting.Count(w => w.Kind == "gate");
        var description = "Today, times in " + NewsFormat.ZoneLabel(zone) + ". Now " + NewsFormat.Clock(status.AsOf, zone) + ". "
            + NewsFormat.Whole(running) + " running, " + NewsFormat.Whole(failed) + " failed, " + NewsFormat.Whole(gates)
            + (gates == 1 ? " gate" : " gates") + " waiting, " + NewsFormat.Whole(status.Schedules.Count) + " scheduled.";
        return new TimeStripModel(marks, HourLines(start, zone), Before / Span, description);

        StripLane Lane(string id) => preset(id).Heavy ? StripLane.Heavy : StripLane.Light;

        void Add(StripLane lane, StripMarkKind kind, DateTimeOffset from, DateTimeOffset to, string label, string? rowKey)
        {
            var a = (from - start) / Span;
            var b = (to - start) / Span;
            if (b < 0 || a > 1)
            {
                return;
            }

            marks.Add(new StripMark(lane, kind, Math.Clamp(a, 0, 1), Math.Clamp(b, 0, 1), label, rowKey));
        }
    }

    // Local hours on a 3-hour boundary, found in 15-minute steps so zones at :30 and :45 offsets line up too.
    private static List<StripHour> HourLines(DateTimeOffset start, TimeZoneInfo zone)
    {
        var hours = new List<StripHour>();
        var step = TimeSpan.FromMinutes(15);
        var first = new DateTimeOffset(start.Ticks - (start.Ticks % step.Ticks), start.Offset);
        for (var at = first; at <= start + Span; at += step)
        {
            var local = TimeZoneInfo.ConvertTime(at, zone);
            if (at < start || local.Minute != 0 || local.Hour % 3 != 0)
            {
                continue;
            }

            var label = local.Hour == 0 ? NewsFormat.DayMonth(at, zone) : NewsFormat.Clock(at, zone);
            hours.Add(new StripHour((at - start) / Span, label, local.Hour % 6 == 0));
        }

        return hours;
    }
}
