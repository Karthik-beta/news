using System.Text;
using System.Text.Json;

namespace NewsBoard.Core.Desk;

/// <summary>
/// A plan gate's summary (Edition's and Catchup's <c>plan</c> gate) in words: the pages, the chunks, the token estimate
/// and the stories it skipped, with why. This is how the gate reads; the hash still covers every field of the summary
/// (<see cref="GateSnapshot.SubjectText"/> lists them all, one click away), so nothing hashed is hidden.
/// </summary>
internal static class PlanWords
{
    /// <summary>The words for <paramref name="summary"/>, or null when it is not shaped like a plan (it is then shown field by field).</summary>
    public static string? Describe(JsonElement summary, out bool nothingToWrite)
    {
        nothingToWrite = false;
        if (summary.ValueKind != JsonValueKind.Object || !summary.TryGetProperty("items", out var items) || !items.TryGetInt64(out var pages) || pages < 0)
        {
            return null;
        }

        var text = new StringBuilder();
        nothingToWrite = pages == 0;
        var skipped = Skipped(summary, out var skippedTotal);
        if (nothingToWrite)
        {
            text.Append("Nothing to write.");
            text.Append(skippedTotal > 0
                ? " No story could be planned: " + NewsFormat.Whole(skippedTotal) + (skippedTotal == 1 ? " story was" : " stories were") + " skipped, so there is nothing for this run to write."
                : " No story reached this plan.");
        }
        else
        {
            text.Append(NewsFormat.Whole(pages)).Append(pages == 1 ? " page to write." : " pages to write.");
        }

        if (summary.TryGetProperty("chunks", out var chunks) && chunks.TryGetInt64(out var chunkCount))
        {
            text.Append('\n').Append("Chunks: ").Append(NewsFormat.Whole(chunkCount)).Append('.');
        }

        if (summary.TryGetProperty("estimated_tokens", out var tokens))
        {
            text.Append('\n').Append("Estimated tokens: ");
            text.Append(tokens.ValueKind == JsonValueKind.Number && tokens.TryGetInt64(out var count) ? NewsFormat.Whole(count) : "not known yet").Append('.');
        }

        foreach (var line in skipped)
        {
            text.Append('\n').Append(line);
        }

        if (nothingToWrite)
        {
            text.Append('\n').Append("Approving ends the run without writing anything.");
        }

        return text.ToString();
    }

    // "9 stories skipped: no data points yet (FRED key not set). For example policy:fed:2026-10-28." One line a reason,
    // as the service sent them (a reason is code-rendered text; the count and example are shown as sent).
    private static List<string> Skipped(JsonElement summary, out long total)
    {
        total = 0;
        var lines = new List<string>();
        if (!summary.TryGetProperty("skipped", out var skipped) || skipped.ValueKind != JsonValueKind.Array)
        {
            return lines;
        }

        foreach (var group in skipped.EnumerateArray())
        {
            if (group.ValueKind != JsonValueKind.Object || !group.TryGetProperty("count", out var count) || !count.TryGetInt64(out var n) || n < 0)
            {
                continue;
            }

            total += n;
            var line = NewsFormat.Whole(n) + (n == 1 ? " story skipped: " : " stories skipped: ") + (DeskData.TextOrNull(group, "reason") ?? "not scored") + ".";
            if (DeskData.TextOrNull(group, "example") is { Length: > 0 } example)
            {
                line += " For example " + example + ".";
            }

            lines.Add(line);
        }

        return lines;
    }
}
