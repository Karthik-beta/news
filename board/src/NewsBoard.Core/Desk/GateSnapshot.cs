using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;

namespace NewsBoard.Core.Desk;

/// <summary>
/// One displayed gate, immutable (ADR 0019 section 6.4). It keeps the received bytes of the gate's <c>summary</c> and
/// <c>preview</c>; the Desk shows every key and value of both, and the approval hash is computed from the same bytes.
/// A refresh makes a new snapshot; a different one behind the controls disarms them.
/// </summary>
internal sealed class GateSnapshot : IEquatable<GateSnapshot>
{
    private GateSnapshot(string run, string preset, string gate, long round, DateTimeOffset since, string summaryText, string subjectText, string? planText, bool nothingToWrite, ReadOnlyMemory<byte> summary, ReadOnlyMemory<byte>? preview)
    {
        Run = run;
        Preset = preset;
        Gate = gate;
        Round = round;
        Since = since;
        SummaryText = summaryText;
        SubjectText = subjectText;
        PlanText = planText ?? "";
        NothingToWrite = nothingToWrite;
        Summary = summary;
        Preview = preview;
        if (GateHash.TryGateSha(summary, preview, out var sha, out var error))
        {
            Sha = sha;
        }
        else
        {
            Sha = "";
            Refusal = "This gate cannot be approved: the service sent a malformed subject (" + error + ").";
        }
    }

    /// <summary>The run's short id, which the answer names.</summary>
    public string Run { get; }

    public string Preset { get; }

    public string Gate { get; }

    public long Round { get; }

    public DateTimeOffset Since { get; }

    /// <summary>The summary's code-rendered <c>text</c>.</summary>
    public string SummaryText { get; }

    /// <summary>Every other key and value of the summary, then the preview, one per line. For a plan gate, every key.</summary>
    public string SubjectText { get; }

    /// <summary>A plan gate's summary in words (<see cref="PlanWords"/>); empty for any other gate, or a plan not shaped like one.</summary>
    public string PlanText { get; }

    /// <summary>The plan has no pages: approving it only ends the run.</summary>
    public bool NothingToWrite { get; }

    public ReadOnlyMemory<byte> Summary { get; }

    public ReadOnlyMemory<byte>? Preview { get; }

    /// <summary><c>gate_sha</c> of what is shown, or empty when the subject is refused.</summary>
    public string Sha { get; }

    /// <summary>Why the gate cannot be approved, or null.</summary>
    public string? Refusal { get; }

    /// <summary>Reads a <c>gateOpen</c> object.</summary>
    public static GateSnapshot Read(JsonElement gate)
    {
        var summary = gate.GetProperty("summary");
        var preview = gate.TryGetProperty("preview", out var p) && p.ValueKind != JsonValueKind.Null ? p : (JsonElement?)null;
        var subject = new StringBuilder();
        string? plan = null;
        var nothing = false;
        try
        {
            // A plan reads in words; every field behind them, `text` included, stays listed (the hash covers them all).
            plan = DeskData.Text(gate, "gate") == "plan" ? PlanWords.Describe(summary, out nothing) : null;
            Flatten(summary, "", subject, skip: plan is null ? "text" : null);
            if (preview is { } shown)
            {
                subject.Append("preview\n");
                Flatten(shown, "  ", subject, skip: null);
            }
        }
        catch (InvalidOperationException)
        {
            // A key that is not valid text: show the subject as sent. The hash refuses it anyway.
            subject.Clear().Append(summary.GetRawText()).Append('\n').Append(preview?.GetRawText() ?? "");
            plan = null;
            nothing = false;
        }

        return new GateSnapshot(
            DeskData.Text(gate, "short_id"),
            DeskData.Text(gate, "preset"),
            DeskData.Text(gate, "gate"),
            gate.GetProperty("round").GetInt64(),
            DeskData.At(gate, "since"),
            DeskData.TextOrNull(summary, "text") ?? "",
            subject.ToString().TrimEnd('\n'),
            plan,
            nothing,
            JsonMarshal.GetRawUtf8Value(summary).ToArray(),
            preview is { } raw ? new ReadOnlyMemory<byte>(JsonMarshal.GetRawUtf8Value(raw).ToArray()) : (ReadOnlyMemory<byte>?)null);
    }

    /// <summary>The same gate, round and subject: the controls may stay armed.</summary>
    public bool Equals(GateSnapshot? other) =>
        other is not null && Run == other.Run && Gate == other.Gate && Round == other.Round && Sha == other.Sha
        && SubjectText == other.SubjectText && SummaryText == other.SummaryText && PlanText == other.PlanText;

    public override bool Equals(object? obj) => Equals(obj as GateSnapshot);

    public override int GetHashCode() => HashCode.Combine(Run, Gate, Round, Sha);

    // Every key and value, so nothing hashed is hidden from Karthik: scalars as the source wrote them (numbers keep
    // their digits), objects and arrays indented under their key.
    private static void Flatten(JsonElement value, string indent, StringBuilder into, string? skip)
    {
        switch (value.ValueKind)
        {
            case JsonValueKind.Object:
                foreach (var property in value.EnumerateObject())
                {
                    if (property.Name == skip)
                    {
                        continue;
                    }

                    if (property.Value.ValueKind is JsonValueKind.Object or JsonValueKind.Array)
                    {
                        into.Append(indent).Append(property.Name).Append('\n');
                        Flatten(property.Value, indent + "  ", into, null);
                    }
                    else
                    {
                        into.Append(indent).Append(property.Name).Append(": ").Append(Scalar(property.Value)).Append('\n');
                    }
                }

                break;
            case JsonValueKind.Array:
                foreach (var item in value.EnumerateArray())
                {
                    if (item.ValueKind is JsonValueKind.Object or JsonValueKind.Array)
                    {
                        into.Append(indent).Append("-\n");
                        Flatten(item, indent + "  ", into, null);
                    }
                    else
                    {
                        into.Append(indent).Append("- ").Append(Scalar(item)).Append('\n');
                    }
                }

                break;
            default:
                into.Append(indent).Append(Scalar(value)).Append('\n');
                break;
        }
    }

    private static string Scalar(JsonElement value)
    {
        if (value.ValueKind != JsonValueKind.String)
        {
            return value.GetRawText();
        }

        try
        {
            return value.GetString() ?? "";
        }
        catch (InvalidOperationException)
        {
            // A lone escaped surrogate: show it as sent. The hash refuses this subject anyway.
            return value.GetRawText();
        }
    }
}
