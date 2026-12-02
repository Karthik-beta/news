using System.Buffers;
using System.Globalization;
using System.Text;
using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;
using NewsBoard.Core.Hotline;

namespace NewsBoard.Core.Shell;

/// <summary>
/// One field of a preset's start form, built from its <c>argDecl</c>. A field left at its default is not sent, so
/// Chief applies its own default.
/// </summary>
public sealed partial class ArgField : ObservableObject
{
    private readonly ArgDecl _decl;
    private readonly string _defaultText;
    private readonly bool _defaultChecked;

    internal ArgField(ArgDecl decl)
    {
        _decl = decl;
        Label = Words(decl.Name) + (decl.Required ? "" : " (optional)");
        IsCheck = decl.Type == "boolean";
        _defaultChecked = decl.DefaultValue.ValueKind == JsonValueKind.True;
        _defaultText = decl.DefaultValue.ValueKind switch
        {
            JsonValueKind.Number => decl.DefaultValue.GetRawText(),
            JsonValueKind.String => decl.DefaultValue.GetString() ?? "",
            JsonValueKind.Array => string.Join(", ", decl.DefaultValue.EnumerateArray().Select(e => e.ToString())),
            _ => "",
        };

        var hint = new List<string> { decl.Doc };
        switch (decl.Type)
        {
            case "date":
                hint.Add("A date as 2026-12-01");
                break;
            case "list":
                hint.Add("Separate items with commas");
                break;
            case "enum" when decl.Choices is { } choices:
                hint.Add("One of: " + string.Join(", ", choices));
                break;
            case "integer" when decl.Min is { } min && decl.Max is { } max:
                hint.Add("From " + NewsFormat.Whole(min) + " to " + NewsFormat.Whole(max));
                break;
            default:
                break;
        }

        Hint = string.Join(". ", hint.Where(h => h.Length > 0));
        Text = _defaultText;
        Checked = _defaultChecked;
        Problem = "";
    }

    /// <summary>The field's name in words: "Review plan (optional)".</summary>
    public string Label { get; }

    /// <summary>What the field means and the form it takes.</summary>
    public string Hint { get; }

    /// <summary>A yes-or-no argument: a check box rather than a text box.</summary>
    public bool IsCheck { get; }

    /// <summary>Every other argument is typed into a text box.</summary>
    public bool IsTextual => !IsCheck;

    /// <summary>What Karthik typed; starts at the declared default.</summary>
    [ObservableProperty]
    public partial string Text { get; set; }

    /// <summary>The check box; starts at the declared default.</summary>
    [ObservableProperty]
    public partial bool? Checked { get; set; }

    /// <summary>A form error in words, shown under the field in the error colour; empty when the field is fine.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasProblem))]
    public partial string Problem { get; private set; }

    /// <summary>Whether <see cref="Problem"/> shows.</summary>
    public bool HasProblem => Problem.Length > 0;

    /// <summary>"review_plan" as "Review plan".</summary>
    internal static string Words(string id) => id.Length == 0 ? id : char.ToUpperInvariant(id[0]) + id[1..].Replace('_', ' ');

    /// <summary>Writes the field into the args object unless it is at its default; false (and a problem) when it is not valid.</summary>
    internal bool TryWrite(Utf8JsonWriter writer)
    {
        Problem = "";
        if (IsCheck)
        {
            var on = Checked == true;
            if (on != _defaultChecked)
            {
                writer.WriteBoolean(_decl.Name, on);
            }

            return true;
        }

        var text = Text.Trim();
        if (text.Length == 0)
        {
            if (_decl.Required)
            {
                Problem = "Fill this in to start.";
            }

            return !_decl.Required;
        }

        if (text == _defaultText && !_decl.Required)
        {
            return true;
        }

        switch (_decl.Type)
        {
            case "integer":
                if (!long.TryParse(text, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out var number)
                    || number < (_decl.Min ?? long.MinValue) || number > (_decl.Max ?? long.MaxValue))
                {
                    Problem = _decl.Min is { } min && _decl.Max is { } max
                        ? "Enter a whole number from " + NewsFormat.Whole(min) + " to " + NewsFormat.Whole(max) + "."
                        : "Enter a whole number.";
                    return false;
                }

                writer.WriteNumber(_decl.Name, number);
                return true;
            case "date":
                if (!DateOnly.TryParseExact(text, "yyyy-MM-dd", CultureInfo.InvariantCulture, DateTimeStyles.None, out _))
                {
                    Problem = "Enter a date as 2026-12-01.";
                    return false;
                }

                break;
            case "enum":
                if (_decl.Choices is { } choices && !choices.Contains(text, StringComparer.Ordinal))
                {
                    Problem = "Enter one of: " + string.Join(", ", choices) + ".";
                    return false;
                }

                break;
            case "list":
                writer.WriteStartArray(_decl.Name);
                foreach (var item in text.Split(',', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries))
                {
                    writer.WriteStringValue(item);
                }

                writer.WriteEndArray();
                return true;
            default:
                break;
        }

        writer.WriteString(_decl.Name, text);
        return true;
    }
}

/// <summary>One preset in the list: what it does, its markers and its start form.</summary>
public sealed partial class PresetRow : ObservableObject
{
    internal PresetRow(PresetDecl decl, string markers, string? formRun)
    {
        Id = decl.Id;
        Name = decl.Name;
        Markers = markers;
        FormRun = formRun;
        StartName = "Start " + decl.Name;
        Fields = decl.Args.Select(a => new ArgField(a)).ToList();
        FieldsNote = decl.Args.Count == 0 ? decl.Name + " takes no arguments." : "";

        var writes = decl.Writes.Select(w => w switch
        {
            "home_curation" => "the home page curation",
            "source_state" => "source state",
            "task_drafts" => "task drafts",
            "eval_results" => "eval results",
            "config" => "settings",
            _ => w,
        }).ToList();
        var does = (writes.Count == 0 ? "Writes nothing." : "Writes " + string.Join(", ", writes) + ".") + (decl.Publishes ? " Publishes." : "");
        var stops = decl.Steps.Where(s => s.Kind is "approval" or "form").Select(s => s.Title).ToList();
        if (stops.Count > 0)
        {
            does += " Waits for you at " + string.Join(", ", stops) + ".";
        }

        Description = does + " Steps: " + string.Join(", ", decl.Steps.Select(s => s.Title)) + ".";
    }

    /// <summary>The list item's accessible name.</summary>
    public override string ToString() => Name;

    /// <summary>The preset id <c>run.start</c> names.</summary>
    public string Id { get; }

    /// <summary>"Edition".</summary>
    public string Name { get; }

    /// <summary>"Heavy, due, next 2 Dec 06:00", or empty.</summary>
    public string Markers { get; }

    /// <summary>What it writes, whether it publishes, where it waits for Karthik, and its steps.</summary>
    public string Description { get; }

    /// <summary>The Start button's words and accessible name: "Start Edition".</summary>
    public string StartName { get; }

    /// <summary>The start form's fields, one per declared argument.</summary>
    public IReadOnlyList<ArgField> Fields { get; }

    /// <summary>Says so when the preset takes no arguments.</summary>
    public string FieldsNote { get; }

    /// <summary>The short id of this preset's run that waits at a form, from the status reply's <c>waiting</c>.</summary>
    public string? FormRun { get; }

    /// <summary>Whether this is the chosen preset: the row draws the 2 epx ink rule at its left edge (design/board.md R9).</summary>
    [ObservableProperty]
    public partial bool IsSelected { get; set; }
}

/// <summary>One pairwise question of an open Huddle form: which story deserved a page first.</summary>
public sealed partial class FormQuestion : ObservableObject
{
    internal FormQuestion(int number, JsonElement question)
    {
        var n = number.ToString(CultureInfo.InvariantCulture);
        Group = "question-" + n;
        StoryA = question.GetProperty("a").GetProperty("story_id").GetInt64();
        StoryB = question.GetProperty("b").GetProperty("story_id").GetInt64();
        TitleA = question.GetProperty("a").GetProperty("title").GetString() ?? "";
        TitleB = question.GetProperty("b").GetProperty("title").GetString() ?? "";
        Heading = "Question " + n;
        Skip = true;
    }

    /// <summary>"Question 1": the group's accessible name.</summary>
    public string Heading { get; }

    /// <summary>The radio group's name, unique on the screen.</summary>
    public string Group { get; }

    /// <summary>The first story's title.</summary>
    public string TitleA { get; }

    /// <summary>The second story's title.</summary>
    public string TitleB { get; }

    /// <summary>The first story deserved a page first.</summary>
    [ObservableProperty]
    public partial bool? PickA { get; set; }

    /// <summary>The second story deserved a page first.</summary>
    [ObservableProperty]
    public partial bool? PickB { get; set; }

    /// <summary>No answer to this question; the default.</summary>
    [ObservableProperty]
    public partial bool? Skip { get; set; }

    internal long StoryA { get; }

    internal long StoryB { get; }
}

/// <summary>
/// Start a run: each preset, what it does, its due and heavy markers and its form (<c>run.presets</c> and
/// <c>status</c>, R tier). Start, Queue and Send answers are H tier: each disarms the shell's guard and disables
/// itself before its first await, and sends what is on screen at the click, never a later selection.
/// </summary>
public sealed partial class StartRunViewModel : ObservableObject
{
    private readonly IHotline _hotline;
    private readonly TimeProvider _time;
    private readonly Func<TimeZoneInfo> _zone;
    private bool _sending;

    // The preset the service offered to queue; Queue sends its fields as they are on screen at the click.
    private PresetRow? _offer;

    // The form shown on screen; Send answers takes everything it sends from this one object.
    private OpenForm? _form;

    // The presets reply and each row's markers and form run behind Rows, so a visit that changes nothing keeps them.
    private string _rowsKey = "";

    /// <summary>A screen that reads through <paramref name="hotline"/> and shows times in <paramref name="zone"/>'s zone.</summary>
    public StartRunViewModel(IHotline hotline, TimeProvider time, HTierGuard guard, Func<TimeZoneInfo> zone)
    {
        _hotline = hotline;
        _time = time;
        _zone = zone;
        Guard = guard;
        Guard.PropertyChanged += (_, _) => OnPropertyChanged(nameof(CanAct));
        Rows = [];
        ZoneLine = "";
        Answer = "";
        Refusal = "";
        QueueName = "";
        FormTitle = "";
        FormText = "";
        FormQuestions = [];
        SendName = "";
        SearchConsole = "";
    }

    /// <summary>The shell's high-tier guard.</summary>
    public HTierGuard Guard { get; }

    /// <summary>The eleven presets, in the service's order.</summary>
    [ObservableProperty]
    public partial IReadOnlyList<PresetRow> Rows { get; private set; }

    /// <summary>The preset whose form is shown.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasSelected))]
    public partial PresetRow? Selected { get; private set; }

    /// <summary>Whether a preset is shown.</summary>
    public bool HasSelected => Selected is not null;

    /// <summary>"Times in IST", stated once.</summary>
    [ObservableProperty]
    public partial string ZoneLine { get; private set; }

    /// <summary>The service's reply to the last action, under the control that sent it.</summary>
    [ObservableProperty]
    public partial string Answer { get; private set; }

    /// <summary>A refusal or failure in words, in bold ink.</summary>
    [ObservableProperty]
    public partial string Refusal { get; private set; }

    /// <summary>"Queue Audit" while the service offers to queue the start behind the heavy slot, else empty.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasQueueOffer))]
    public partial string QueueName { get; private set; }

    /// <summary>Whether the Queue button shows.</summary>
    public bool HasQueueOffer => QueueName.Length > 0;

    /// <summary>"Huddle r_h5n3 waits for your answers", while the selected preset's run waits at a form.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasForm))]
    public partial string FormTitle { get; private set; }

    /// <summary>Whether the form section shows.</summary>
    public bool HasForm => FormTitle.Length > 0;

    /// <summary>The form's own text, or why it cannot be answered.</summary>
    [ObservableProperty]
    public partial string FormText { get; private set; }

    /// <summary>The form's questions.</summary>
    [ObservableProperty]
    public partial IReadOnlyList<FormQuestion> FormQuestions { get; private set; }

    /// <summary>"Send answers for Huddle r_h5n3"; empty when the form cannot be answered.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanSendForm))]
    public partial string SendName { get; private set; }

    /// <summary>Whether the Send answers button shows.</summary>
    public bool CanSendForm => SendName.Length > 0;

    /// <summary>The Search Console status as Karthik read it; optional.</summary>
    [ObservableProperty]
    public partial string SearchConsole { get; set; }

    /// <summary>Whether the H-tier buttons may act: the guard is armed and nothing is being sent.</summary>
    public bool CanAct => Guard.IsArmed && !_sending;

    /// <summary>Clears the last answer and reads the presets and the status, keeping the selected preset.</summary>
    public Task LoadAsync(CancellationToken cancellationToken = default)
    {
        Answer = "";
        Refusal = "";
        return ReadAsync(keepUnchanged: true, cancellationToken);
    }

    // Reads the presets and the status again; typed values on the rows are replaced with the defaults. With
    // keepUnchanged (a visit to the screen), a read that changes nothing keeps the rows and what was typed in them:
    // rebuilding the list on every visit cost most of the 100 ms switch budget (design/board.md W8).
    private async Task ReadAsync(bool keepUnchanged, CancellationToken cancellationToken)
    {
        try
        {
            var reply = await _hotline.RequestAsync("run.presets", Commands.NoArgs, cancellationToken);
            if (reply.Error is { } error)
            {
                Refusal = error.Text ?? error.Message;
                return;
            }

            var presets = reply.Data.Deserialize(StartLabellingJson.Default.PresetsData)
                ?? throw new InvalidDataException("The service sent an empty preset list.");

            // The markers are a help, not a precondition: a status the service refuses leaves them out.
            var status = await _hotline.RequestAsync("status", Commands.NoArgs, cancellationToken);
            var zone = _zone();
            var now = _time.GetUtcNow();
            var rows = presets.Items.Select(p => Row(p, status.Ok ? status.Data : default, now, zone)).ToList();
            ZoneLine = "Times in " + NewsFormat.ZoneLabel(zone);
            var key = reply.Data.GetRawText() + string.Concat(rows.Select(r => "\n" + r.Markers + "|" + r.FormRun));
            if (keepUnchanged && key == _rowsKey)
            {
                return;
            }

            _rowsKey = key;
            Rows = rows;
            var keep = Selected?.Id;
            Selected = null;
            Select(Rows.FirstOrDefault(r => r.Id == keep) ?? (Rows.Count > 0 ? Rows[0] : null));
        }
        catch (Exception e) when (IsServiceFailure(e))
        {
            Refusal = e.Message;
        }
    }

    /// <summary>Shows <paramref name="row"/>'s form; the page calls it when the list's selection changes.</summary>
    public void Select(PresetRow? row)
    {
        if (row is null || ReferenceEquals(row, Selected))
        {
            return;
        }

        if (Selected is { } previous)
        {
            previous.IsSelected = false;
        }

        row.IsSelected = true;
        Selected = row;
        _offer = null;
        QueueName = "";
        ClearForm();
        Guard.Disarm();
        if (row.FormRun is { } run)
        {
            _ = LoadFormAsync(row, run);
        }
    }

    /// <summary>Starts the shown preset with the shown form's values (<c>run.start</c>, H tier).</summary>
    public async Task StartAsync()
    {
        if (!CanAct || Selected is not { } row)
        {
            return;
        }

        var args = Args(row);
        if (args is null)
        {
            Refusal = "Check the fields marked below.";
            return;
        }

        await SendStartAsync(row, args, queue: false);
    }

    /// <summary>Queues the start the service offered to queue (<c>run.start</c> with <c>if_busy: queue</c>, H tier).</summary>
    public async Task QueueAsync()
    {
        if (!CanAct || _offer is not { } row || !ReferenceEquals(row, Selected))
        {
            return;
        }

        var args = Args(row);
        if (args is null)
        {
            Refusal = "Check the fields marked below.";
            return;
        }

        await SendStartAsync(row, args, queue: true);
    }

    /// <summary>Answers the shown form (<c>form.submit</c>, H tier), bound to its round and <c>form_sha</c>.</summary>
    public async Task SendFormAsync()
    {
        if (!CanAct || _form is not { } form)
        {
            return;
        }

        var args = FormArgs(form, SearchConsole.Trim());
        var done = false;
        Hold();
        try
        {
            var reply = await _hotline.RequestAsync("form.submit", args);
            if (reply.Error is not { } error)
            {
                Answer = Text(reply.Data);
                ClearForm();
                done = true;
            }
            else
            {
                Refusal = error.Text ?? error.Message;
                if (error.Code == "gated" && Selected is { FormRun: { } run } row)
                {
                    // The form changed since it was shown: show the current one, never resend to it.
                    ClearForm();
                    _ = LoadFormAsync(row, run);
                }
            }
        }
        catch (Exception e) when (IsServiceFailure(e))
        {
            Refusal = e.Message;
        }
        finally
        {
            Release();
        }

        // The markers and any open form changed with the answer.
        if (done)
        {
            await ReadAsync(keepUnchanged: false, CancellationToken.None);
        }
    }

    private async Task SendStartAsync(PresetRow row, byte[] args, bool queue)
    {
        var done = false;
        Hold();
        _offer = null;
        QueueName = "";
        try
        {
            var reply = await _hotline.RequestAsync("run.start", StartArgs(row.Id, args, queue));
            if (reply.Error is not { } error)
            {
                Answer = Text(reply.Data);
                done = true;
            }
            else
            {
                Refusal = error.Text ?? error.Message;
                if (error.Details is { ValueKind: JsonValueKind.Object } details
                    && details.TryGetProperty("reason", out var reason) && reason.GetString() == "queue_offer"
                    && ReferenceEquals(row, Selected))
                {
                    _offer = row;
                    QueueName = "Queue " + row.Name;
                }
            }
        }
        catch (Exception e) when (IsServiceFailure(e))
        {
            Refusal = e.Message;
        }
        finally
        {
            Release();
        }

        if (done)
        {
            await ReadAsync(keepUnchanged: false, CancellationToken.None);
        }
    }

    private async Task LoadFormAsync(PresetRow row, string run)
    {
        try
        {
            var buffer = new ArrayBufferWriter<byte>();
            using (var writer = new Utf8JsonWriter(buffer))
            {
                writer.WriteStartObject();
                writer.WriteString("run", run);
                writer.WriteEndObject();
            }

            var reply = await _hotline.RequestAsync("run.show", buffer.WrittenMemory);
            if (!ReferenceEquals(row, Selected))
            {
                return;
            }

            if (reply.Error is { } error)
            {
                Refusal = error.Text ?? error.Message;
                return;
            }

            ShowForm(row, reply.Data);
        }
        catch (Exception e) when (IsServiceFailure(e))
        {
            if (ReferenceEquals(row, Selected))
            {
                Refusal = "Board cannot read the open form: " + e.Message;
            }
        }
    }

    // The running form step's summary.form is the object form_sha covers (news-board logic::open_form).
    private void ShowForm(PresetRow row, JsonElement detail)
    {
        var shortId = detail.GetProperty("run").GetProperty("short_id").GetString() ?? "";
        foreach (var step in detail.GetProperty("steps").EnumerateArray())
        {
            if (step.GetProperty("kind").GetString() != "form" || step.GetProperty("status").GetString() != "running"
                || !step.TryGetProperty("summary", out var summary) || !summary.TryGetProperty("form", out var form)
                || form.ValueKind != JsonValueKind.Object)
            {
                continue;
            }

            List<FormQuestion> questions = form.TryGetProperty("questions", out var q) && q.ValueKind == JsonValueKind.Array
                ? q.EnumerateArray().Select((x, i) => new FormQuestion(i + 1, x)).ToList()
                : [];
            FormTitle = row.Name + " " + shortId + " waits for your answers";
            FormQuestions = questions;
            if (!GateHash.TryFormSha(Encoding.UTF8.GetBytes(form.GetRawText()), out var sha, out var problem))
            {
                FormText = "This form cannot be answered: the service sent a malformed form (" + problem + ").";
                return;
            }

            FormText = form.TryGetProperty("text", out var text) ? text.GetString() ?? "" : "";
            _form = new OpenForm(shortId, row.Id + "." + step.GetProperty("id").GetString(), summary.GetProperty("round").GetInt64(), sha, questions);
            SendName = "Send answers for " + row.Name + " " + shortId;
            Guard.Disarm();
            return;
        }
    }

    private void ClearForm()
    {
        _form = null;
        FormTitle = "";
        FormText = "";
        FormQuestions = [];
        SendName = "";
        SearchConsole = "";
    }

    // Disables every H-tier button before the first await of an action.
    private void Hold()
    {
        Guard.Disarm();
        _sending = true;
        Answer = "";
        Refusal = "";
        OnPropertyChanged(nameof(CanAct));
    }

    private void Release()
    {
        _sending = false;
        OnPropertyChanged(nameof(CanAct));
    }

    private static byte[]? Args(PresetRow row)
    {
        var buffer = new ArrayBufferWriter<byte>();
        var ok = true;
        using (var writer = new Utf8JsonWriter(buffer))
        {
            writer.WriteStartObject();
            foreach (var field in row.Fields)
            {
                ok &= field.TryWrite(writer);
            }

            writer.WriteEndObject();
        }

        return ok ? buffer.WrittenSpan.ToArray() : null;
    }

    private static byte[] StartArgs(string preset, byte[] args, bool queue)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var writer = new Utf8JsonWriter(buffer))
        {
            writer.WriteStartObject();
            writer.WriteString("preset", preset);
            writer.WritePropertyName("args");
            writer.WriteRawValue(args, skipInputValidation: true);
            if (queue)
            {
                writer.WriteString("if_busy", "queue");
            }

            writer.WriteEndObject();
        }

        return buffer.WrittenSpan.ToArray();
    }

    private static byte[] FormArgs(OpenForm form, string searchConsole)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var writer = new Utf8JsonWriter(buffer))
        {
            writer.WriteStartObject();
            writer.WriteString("run", form.Run);
            writer.WriteString("form", form.Form);
            writer.WriteNumber("round", form.Round);
            writer.WriteString("form_sha", form.Sha);
            writer.WriteStartObject("answer");
            writer.WriteStartArray("labels");
            foreach (var question in form.Questions.Where(q => q.PickA == true || q.PickB == true))
            {
                writer.WriteStartObject();
                writer.WriteNumber("a", question.StoryA);
                writer.WriteNumber("b", question.StoryB);
                writer.WriteString("winner", question.PickA == true ? "a" : "b");
                writer.WriteEndObject();
            }

            writer.WriteEndArray();
            if (searchConsole.Length > 0)
            {
                writer.WriteString("search_console", searchConsole);
            }

            writer.WriteEndObject();
            writer.WriteEndObject();
        }

        return buffer.WrittenSpan.ToArray();
    }

    private static PresetRow Row(PresetDecl preset, JsonElement status, DateTimeOffset now, TimeZoneInfo zone)
    {
        var markers = new List<string>();
        if (preset.Heavy)
        {
            markers.Add("Heavy");
        }

        string? formRun = null;
        if (status.ValueKind == JsonValueKind.Object)
        {
            var due = status.GetProperty("due");
            if (due.TryGetProperty(preset.Id, out var cadence) && cadence.ValueKind == JsonValueKind.Object)
            {
                var state = cadence.GetProperty("state").GetString();
                if (state is "due" or "stale")
                {
                    markers.Add(state == "due" ? "Due" : "Overdue");
                }
            }

            var next = due.GetProperty("schedules").EnumerateArray()
                .Where(s => s.GetProperty("preset").GetString() == preset.Id)
                .Select(s => DateTimeOffset.Parse(s.GetProperty("next_at").GetString()!, CultureInfo.InvariantCulture))
                .Order()
                .FirstOrDefault();
            if (next != default)
            {
                markers.Add("Next " + NewsFormat.Time(next, now, zone));
            }

            foreach (var waiting in status.GetProperty("waiting").EnumerateArray())
            {
                if (waiting.GetProperty("kind").GetString() == "form" && waiting.GetProperty("preset").GetString() == preset.Id)
                {
                    formRun = waiting.GetProperty("short_id").GetString();
                    markers.Add("Waits for your answers");
                }
            }
        }

        return new PresetRow(preset, string.Join(", ", markers), formRun);
    }

    private static string Text(JsonElement data) => data.TryGetProperty("text", out var text) ? text.GetString() ?? "" : "";

    private static bool IsServiceFailure(Exception e) =>
        e is IOException or TimeoutException or InvalidDataException or JsonException or UnauthorizedAccessException or FormatException
            or KeyNotFoundException or InvalidOperationException;

    /// <summary>An open form exactly as shown: Send answers reads nothing else.</summary>
    private sealed record OpenForm(string Run, string Form, long Round, string Sha, IReadOnlyList<FormQuestion> Questions);
}
