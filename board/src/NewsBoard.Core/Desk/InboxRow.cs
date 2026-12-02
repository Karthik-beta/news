using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;

namespace NewsBoard.Core.Desk;

/// <summary>What an inbox row is. Headings head a group; every other kind is an item.</summary>
public enum InboxKind
{
    /// <summary>A group heading: Needs you, Running, Lineup, Recent.</summary>
    Heading,

    /// <summary>A gate waiting for an answer.</summary>
    Gate,

    /// <summary>A form step waiting for an answer.</summary>
    Form,

    /// <summary>A paused run.</summary>
    Paused,

    /// <summary>A failed run that no later success of its preset has superseded (or, in Recent, one that has).</summary>
    Failure,

    /// <summary>A credential that is not set.</summary>
    Credential,

    /// <summary>A running run.</summary>
    Running,

    /// <summary>A run in the Lineup.</summary>
    Queued,

    /// <summary>A run that finished in the last seven days.</summary>
    Recent,
}

/// <summary>
/// One row of the Desk inbox (design/board.md, "The Desk"), all text finished by the view model. Rows are
/// <c>board.row-double</c> high, headings included, so the list virtualizes with one fixed height.
/// </summary>
public sealed partial class InboxRow : ObservableObject
{
    internal InboxRow(InboxKind kind, string key, string title, string line, string when, bool needsYou, double progress = 0, object? source = null, string? run = null, string live = "")
    {
        Kind = kind;
        Key = key;
        Title = title;
        Line = line;
        When = when;
        NeedsYou = needsYou;
        Progress = progress;
        Source = source;
        Run = run;
        Live = live;
    }

    public InboxKind Kind { get; }

    /// <summary>Stable across refreshes: the selection follows it.</summary>
    public string Key { get; }

    /// <summary>The run or subject in Fira Sans 600: <c>Frontpage r_f4v8</c>; a heading's words.</summary>
    public string Title { get; }

    /// <summary>The second line: what it does or waits for; a heading's count and order.</summary>
    public string Line { get; }

    /// <summary>A live state's word before <see cref="Line"/> ("Running. "), shown in <c>color.live</c>; empty otherwise.</summary>
    public string Live { get; }

    /// <summary>The wait or time at the right, in caption ink-3. Updated in place as time passes.</summary>
    [ObservableProperty]
    public partial string When { get; set; }

    /// <summary>Carries the crimson rule (crimson's one status job, design/board.md R15).</summary>
    public bool NeedsYou { get; }

    /// <summary>A running run's progress, 0 to 1, drawn as an ink rule in the hairline's place; 0 draws none.</summary>
    public double Progress { get; }

    public bool HasProgress => Progress > 0;

    public bool IsHeading => Kind == InboxKind.Heading;

    public bool IsItem => Kind != InboxKind.Heading;

    /// <summary>Draws the 2 epx ink selection rule.</summary>
    [ObservableProperty]
    public partial bool IsSelected { get; set; }

    /// <summary>What a screen reader says for the row.</summary>
    public string Spoken => (NeedsYou ? "Needs you. " : "") + Title + ". " + Live + Line + (When.Length > 0 ? ". " + When : "");

    /// <summary>The record behind the row: a <see cref="GateSnapshot"/>, a run or a credential.</summary>
    internal object? Source { get; }

    /// <summary>The run's short id, when the row is a run.</summary>
    internal string? Run { get; }

    /// <summary>The list item's automation name comes from here.</summary>
    public override string ToString() => Spoken;

    /// <summary>Everything but <see cref="When"/> and <see cref="IsSelected"/> is the same.</summary>
    internal bool SameAs(InboxRow other) =>
        Kind == other.Kind && Key == other.Key && Title == other.Title && Live == other.Live && Line == other.Line && NeedsYou == other.NeedsYou
        && Progress.Equals(other.Progress) && Equals(Source, other.Source);
}

/// <summary>The inbox, updated in place so a refresh keeps the scroll position and the selected row.</summary>
public sealed class InboxRows : ObservableCollection<InboxRow>
{
    /// <summary>
    /// Makes the list equal <paramref name="next"/>, keeping each existing row that is <see cref="InboxRow.SameAs"/>
    /// the new one (its <see cref="InboxRow.When"/> is updated in place) and replacing the others.
    /// </summary>
    internal void Sync(IReadOnlyList<InboxRow> next)
    {
        for (var i = 0; i < next.Count; i++)
        {
            if (i < Count && this[i].SameAs(next[i]))
            {
                this[i].When = next[i].When;
            }
            else if (i < Count)
            {
                this[i] = next[i];
            }
            else
            {
                Add(next[i]);
            }
        }

        while (Count > next.Count)
        {
            RemoveAt(Count - 1);
        }
    }
}
