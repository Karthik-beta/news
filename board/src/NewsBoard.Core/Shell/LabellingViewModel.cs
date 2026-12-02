using System.Buffers;
using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;
using NewsBoard.Core.Hotline;

namespace NewsBoard.Core.Shell;

/// <summary>A label set: one A12 judge's failure mode, or the G3 story pairs.</summary>
/// <param name="Judge">The judge id <c>eval.items</c> and <c>eval.label</c> name; null for story pairs.</param>
/// <param name="Title">The set's name in the selector bar.</param>
public sealed record LabelSet(string? Judge, string Title)
{
    /// <summary>The <c>kind</c> the commands take.</summary>
    public string Kind => Judge is null ? "pair" : "judge";
}

/// <summary>
/// Labelling: judge items and story pairs, one at a time (<c>eval.items</c>, R tier; <c>eval.label</c>, H tier).
/// A label is sent for the item on screen at the click or key, and every label and every new item disarms the
/// shell's guard first, so a key pressed twice cannot label the next item unseen.
/// </summary>
public sealed partial class LabellingViewModel : ObservableObject
{
    private const int Batch = 20;

    private readonly IHotline _hotline;
    private readonly HashSet<string> _skipped = new(StringComparer.Ordinal);
    private List<EvalItem> _items = [];
    private int _index;
    private int _waiting;
    private bool _sending;

    // The item on screen; a label names this one and nothing read later.
    private (LabelSet Set, EvalItem Item)? _shown;

    /// <summary>A screen that reads and labels through <paramref name="hotline"/>.</summary>
    public LabellingViewModel(IHotline hotline, HTierGuard guard)
    {
        _hotline = hotline;
        Guard = guard;
        Guard.PropertyChanged += (_, _) => OnPropertyChanged(nameof(CanAct));
        Current = Sets[0];
        Question = "";
        Progress = "";
        ItemId = "";
        ItemText = "";
        Facts = "";
        PairA = "";
        PairB = "";
        EmptyText = "";
        Answer = "";
        Refusal = "";
    }

    /// <summary>The five judges in the contract's order, then the story pairs.</summary>
    public static IReadOnlyList<LabelSet> Sets { get; } =
    [
        .. new[] { "wrong_direction", "unsupported_claim", "attribution", "missing_context", "tone" }.Select(j => new LabelSet(j, ArgField.Words(j))),
        new LabelSet(null, "Story pairs"),
    ];

    /// <summary>The shell's high-tier guard.</summary>
    public HTierGuard Guard { get; }

    /// <summary>The set being labelled.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsJudge), nameof(IsPair))]
    public partial LabelSet Current { get; private set; }

    /// <summary>Judge items show Pass and Fail.</summary>
    public bool IsJudge => Current.Judge is not null;

    /// <summary>Story pairs show Same story and Different.</summary>
    public bool IsPair => Current.Judge is null;

    /// <summary>The judge's rubric question, or the pair question.</summary>
    [ObservableProperty]
    public partial string Question { get; private set; }

    /// <summary>"34 of 50 labelled, 12 waiting".</summary>
    [ObservableProperty]
    public partial string Progress { get; private set; }

    /// <summary>The item's id, in caption.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasItem), nameof(PassName), nameof(FailName), nameof(SameName), nameof(DifferentName), nameof(SkipName))]
    public partial string ItemId { get; private set; }

    /// <summary>Whether an item is on screen.</summary>
    public bool HasItem => ItemId.Length > 0;

    /// <summary>A judge item's text, as stored.</summary>
    [ObservableProperty]
    public partial string ItemText { get; private set; }

    /// <summary>The recorded figures the text is read against, one per line.</summary>
    [ObservableProperty]
    public partial string Facts { get; private set; }

    /// <summary>A pair's candidate, one field per line.</summary>
    [ObservableProperty]
    public partial string PairA { get; private set; }

    /// <summary>A pair's story, one field per line.</summary>
    [ObservableProperty]
    public partial string PairB { get; private set; }

    /// <summary>A sentence when nothing waits in the set, else empty.</summary>
    [ObservableProperty]
    public partial string EmptyText { get; private set; }

    /// <summary>The service's reply to the last label.</summary>
    [ObservableProperty]
    public partial string Answer { get; private set; }

    /// <summary>A refusal or failure in words, in bold ink.</summary>
    [ObservableProperty]
    public partial string Refusal { get; private set; }

    /// <summary>"Pass a12:7731": each button's accessible name carries its subject.</summary>
    public string PassName => "Pass " + ItemId;

    /// <summary>"Fail a12:7731".</summary>
    public string FailName => "Fail " + ItemId;

    /// <summary>"Same story g3:2210".</summary>
    public string SameName => "Same story " + ItemId;

    /// <summary>"Different stories g3:2210".</summary>
    public string DifferentName => "Different stories " + ItemId;

    /// <summary>"Skip a12:7731".</summary>
    public string SkipName => "Skip " + ItemId;

    /// <summary>Whether the label buttons and keys may act: armed, an item shown, nothing being sent.</summary>
    public bool CanAct => Guard.IsArmed && !_sending && _shown is not null;

    /// <summary>Whether the selector bar may change the set: not while a label is being sent.</summary>
    public bool CanChoose => !_sending;

    /// <summary>Reads the current set from the start.</summary>
    public Task LoadAsync(CancellationToken cancellationToken = default) => ReadAsync(cancellationToken);

    /// <summary>Switches to <paramref name="set"/>; the page calls it when the selector bar changes.</summary>
    public Task ChooseAsync(LabelSet set)
    {
        if (set == Current || _sending)
        {
            return Task.CompletedTask;
        }

        Current = set;
        _skipped.Clear();
        Answer = "";
        Refusal = "";
        return ReadAsync(CancellationToken.None);
    }

    /// <summary>The keyboard map (design/board.md): P and F on judge items, S and D on pairs, K skips.</summary>
    public Task PressAsync(char key) => char.ToUpperInvariant(key) switch
    {
        'P' when IsJudge => LabelAsync(true),
        'F' when IsJudge => LabelAsync(false),
        'S' when IsPair => LabelAsync(true),
        'D' when IsPair => LabelAsync(false),
        'K' => SkipAsync(),
        _ => Task.CompletedTask,
    };

    /// <summary>Labels the shown item: pass or same story when <paramref name="yes"/> (<c>eval.label</c>, H tier).</summary>
    public async Task LabelAsync(bool yes)
    {
        if (!CanAct || _shown is not { } shown)
        {
            return;
        }

        Guard.Disarm();
        _sending = true;
        Answer = "";
        Refusal = "";
        OnPropertyChanged(nameof(CanAct));
        OnPropertyChanged(nameof(CanChoose));
        try
        {
            var reply = await _hotline.RequestAsync("eval.label", LabelArgs(shown.Set, shown.Item.Item, yes));
            if (shown.Set != Current)
            {
                // The set changed meanwhile: its progress and position are not this reply's.
                return;
            }

            if (reply.Error is not { } error)
            {
                var data = reply.Data.Deserialize(StartLabellingJson.Default.EvalLabelData)
                    ?? throw new InvalidDataException("The service sent an empty label reply.");
                Answer = data.Text;
                _waiting = Math.Max(0, _waiting - 1);
                Progress = ProgressLine(data.Labelled, _waiting, data.Target);
                await NextAsync();
            }
            else
            {
                Refusal = error.Text ?? error.Message;
                if (error.Code is "not_found" or "precondition")
                {
                    // Gone or labelled elsewhere: nothing more to do with it here.
                    await NextAsync();
                }
            }
        }
        catch (Exception e) when (IsServiceFailure(e))
        {
            Refusal = e.Message;
        }
        finally
        {
            _sending = false;
            OnPropertyChanged(nameof(CanAct));
            OnPropertyChanged(nameof(CanChoose));
        }
    }

    /// <summary>Leaves the shown item unlabelled until the set is opened again.</summary>
    public Task SkipAsync()
    {
        if (!CanAct || _shown is not { } shown)
        {
            return Task.CompletedTask;
        }

        _skipped.Add(shown.Item.Item);
        return NextAsync();
    }

    private Task NextAsync()
    {
        _index++;
        if (_index < _items.Count)
        {
            Show();
            return Task.CompletedTask;
        }

        return ReadAsync(CancellationToken.None);
    }

    private async Task ReadAsync(CancellationToken cancellationToken)
    {
        var set = Current;
        Clear();
        try
        {
            var reply = await _hotline.RequestAsync("eval.items", ItemsArgs(set), cancellationToken);
            if (set != Current)
            {
                return;
            }

            if (reply.Error is { } error)
            {
                Refusal = error.Text ?? error.Message;
                return;
            }

            var data = reply.Data.Deserialize(StartLabellingJson.Default.EvalItemsData)
                ?? throw new InvalidDataException("The service sent an empty item list.");
            if (set.Judge is { } judge && data.Judges.FirstOrDefault(x => x.Id == judge) is { } j)
            {
                Question = j.Question;
                _waiting = j.Waiting;
                Progress = ProgressLine(j.Labelled, j.Waiting, j.Target);
            }
            else if (set.Judge is null)
            {
                Question = "Do both describe the same story?";
                _waiting = data.Pairs.Waiting;
                Progress = ProgressLine(data.Pairs.Labelled, data.Pairs.Waiting, data.Pairs.Target);
            }

            _items = data.Items.Where(i => !_skipped.Contains(i.Item)).ToList();
            _index = 0;
            if (_items.Count == 0)
            {
                // The count and the items come from one reply; when they disagree, say so rather than "nothing waits".
                EmptyText = _skipped.Count > 0
                    ? "Only skipped items are left in " + set.Title + ". They come back when you open the set again."
                    : _waiting > 0
                        ? "The service counts " + NewsFormat.Whole(_waiting) + " waiting in " + set.Title + " but sent none to label. Open the set again to retry."
                        : "Nothing waits in " + set.Title + ".";
                return;
            }

            Show();
        }
        catch (Exception e) when (IsServiceFailure(e))
        {
            Refusal = e.Message;
        }
    }

    private void Show()
    {
        var item = _items[_index];
        ItemText = item.Text ?? "";
        Facts = item.Facts is { } facts ? string.Join("\n", facts) : "";
        PairA = Describe(item.A);
        PairB = Describe(item.B);
        _shown = (Current, item);
        ItemId = item.Item;
        Guard.Disarm();
        OnPropertyChanged(nameof(CanAct));
    }

    private void Clear()
    {
        _shown = null;
        _items = [];
        _index = 0;
        Question = "";
        Progress = "";
        ItemId = "";
        ItemText = "";
        Facts = "";
        PairA = "";
        PairB = "";
        EmptyText = "";
        Guard.Disarm();
        OnPropertyChanged(nameof(CanAct));
    }

    private static string ProgressLine(int labelled, int waiting, int target) =>
        NewsFormat.Whole(labelled) + " of " + NewsFormat.Whole(target) + " labelled, " + (waiting == 0 ? "none" : NewsFormat.Whole(waiting)) + " waiting";

    // A pair side is a free object (title, source, start of text, member titles): its text fields, one per line.
    private static string Describe(JsonElement? side)
    {
        if (side is not { ValueKind: JsonValueKind.Object } value)
        {
            return "";
        }

        var lines = new List<string>();
        foreach (var property in value.EnumerateObject())
        {
            if (property.Value.ValueKind == JsonValueKind.String)
            {
                lines.Add(property.Value.GetString() ?? "");
            }
            else if (property.Value.ValueKind == JsonValueKind.Array)
            {
                lines.AddRange(property.Value.EnumerateArray().Where(e => e.ValueKind == JsonValueKind.String).Select(e => e.GetString() ?? ""));
            }
        }

        return string.Join("\n", lines);
    }

    private static ReadOnlyMemory<byte> ItemsArgs(LabelSet set) => Json(writer =>
    {
        writer.WriteString("kind", set.Kind);
        if (set.Judge is { } judge)
        {
            writer.WriteString("judge", judge);
        }

        writer.WriteNumber("limit", Batch);
    });

    private static ReadOnlyMemory<byte> LabelArgs(LabelSet set, string item, bool yes) => Json(writer =>
    {
        writer.WriteString("kind", set.Kind);
        if (set.Judge is { } judge)
        {
            writer.WriteString("judge", judge);
        }

        writer.WriteString("item", item);
        writer.WriteBoolean(set.Judge is null ? "same" : "pass", yes);
    });

    private static ReadOnlyMemory<byte> Json(Action<Utf8JsonWriter> write)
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

    private static bool IsServiceFailure(Exception e) =>
        e is IOException or TimeoutException or InvalidDataException or JsonException or UnauthorizedAccessException or FormatException;
}
