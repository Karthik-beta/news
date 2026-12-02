using System.Buffers;
using System.Globalization;
using System.Text.Encodings.Web;
using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;
using NewsBoard.Core.Hotline;

namespace NewsBoard.Core.Shell;

/// <summary>
/// One vault credential as <c>credential.list</c> gives it: never a value, nor its length (ADR 0019 section 9).
/// Get-only (not a record): the XAML compiler writes setters for init-only properties.
/// </summary>
public sealed class CredentialRow(string name, string label, string usedBy, bool isSet, string changed, string lastUsed, string lastAccepted, string lastError)
{
    /// <summary>The contract enum name.</summary>
    public string Name { get; } = name;

    /// <summary>The service's words for it.</summary>
    public string Label { get; } = label;

    /// <summary>What stops working without it.</summary>
    public string UsedBy { get; } = usedBy;

    /// <summary>Whether the vault holds a value.</summary>
    public bool IsSet { get; } = isSet;

    /// <summary>"Set" or "Not set".</summary>
    public string State => IsSet ? "Set" : "Not set";

    /// <summary>When it last changed, in the service's zone; empty when never.</summary>
    public string Changed { get; } = changed;

    /// <summary>When the service last sent it to its provider; "None yet" if not since the service started; empty when not set or the service does not say.</summary>
    public string LastUsed { get; } = lastUsed;

    /// <summary>When the provider last accepted it; as <see cref="LastUsed"/>.</summary>
    public string LastAccepted { get; } = lastAccepted;

    /// <summary>"Refused 1 Dec 09:40: unauthorised (HTTP 401)" when the provider refused it last time; empty otherwise.</summary>
    public string LastError { get; } = lastError;
}

/// <summary>
/// The Credentials screen (design/board.md, ADR 0019 section 9): each vault credential's state, and set, replace and
/// delete. The value is never a property here: the view reads the PasswordBox once and hands it to
/// <see cref="SetAsync"/>, which writes it into a buffer it zeroes after the send.
/// </summary>
public sealed partial class CredentialsViewModel : ObservableObject
{
    private const string ValueRule = "Enter 1 to 4,096 characters, with no line breaks or control characters.";
    private const string UsageSinceStart = "Last used, last accepted and the last refusal are recorded only since the service started.";
    private const string ListCommand = "credential.list";
    private const string SetCommand = "credential.set";
    private const string DeleteCommand = "credential.delete";

    private readonly IHotline _hotline;
    private readonly TimeProvider _time;
    private readonly Func<TimeZoneInfo> _zone;

    /// <summary>A screen that talks to the service through <paramref name="hotline"/>.</summary>
    public CredentialsViewModel(IHotline hotline, HTierGuard guard, TimeProvider time, Func<TimeZoneInfo> zone)
    {
        _hotline = hotline;
        _time = time;
        _zone = zone;
        Guard = guard;
        Rows = [];
        Summary = "";
        UsageNote = UsageSinceStart;
        FieldError = "";
        Answer = "";
        Refusal = "";
        guard.PropertyChanged += (_, e) =>
        {
            if (e.PropertyName == nameof(HTierGuard.IsArmed))
            {
                OnPropertyChanged(nameof(CanAct));
                OnPropertyChanged(nameof(CanDelete));
            }
        };
    }

    /// <summary>contracts/hotline/common.schema.json <c>credentialName</c>: the only names Board shows or sends.</summary>
    public static IReadOnlyList<string> Names { get; } = ["write-api-key", "fred-api-key", "bls-api-key", "bea-api-key", "openalex-api-key"];

    /// <summary>The shell's high-tier hold.</summary>
    public HTierGuard Guard { get; }

    /// <summary>One row per vault credential, in the service's order.</summary>
    [ObservableProperty]
    public partial IReadOnlyList<CredentialRow> Rows { get; private set; }

    /// <summary>The row the actions act on.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanAct), nameof(CanDelete), nameof(HasSelection), nameof(SetLabel), nameof(Heading))]
    public partial CredentialRow? Selected { get; set; }

    /// <summary>A request is in flight; nothing else is sent until it answers.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanAct), nameof(CanDelete))]
    public partial bool IsBusy { get; private set; }

    /// <summary><c>credential.list</c>'s text ("2 of 5 credentials set."), or why the list could not be read.</summary>
    [ObservableProperty]
    public partial string Summary { get; private set; }

    /// <summary>What the usage columns cover, or that the service does not report them.</summary>
    [ObservableProperty]
    public partial string UsageNote { get; private set; }

    /// <summary>A form error under the value field. Never contains the value.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasFieldError))]
    public partial string FieldError { get; private set; }

    /// <summary>The service's answer to the last action, verbatim.</summary>
    [ObservableProperty]
    public partial string Answer { get; private set; }

    /// <summary>The service's refusal of the last action, or why it could not be sent, in words.</summary>
    [ObservableProperty]
    public partial string Refusal { get; private set; }

    /// <summary>Whether a row is chosen.</summary>
    public bool HasSelection => Selected is not null;

    /// <summary>Whether <see cref="FieldError"/> shows.</summary>
    public bool HasFieldError => FieldError.Length > 0;

    /// <summary>Set or Replace may act: armed, a row chosen, nothing in flight.</summary>
    public bool CanAct => Guard.IsArmed && Selected is not null && !IsBusy;

    /// <summary>Delete may act: as <see cref="CanAct"/>, and the credential is set.</summary>
    public bool CanDelete => CanAct && Selected is { IsSet: true };

    /// <summary>"Replace" for a set credential, "Set" otherwise.</summary>
    public string SetLabel => Selected is { IsSet: true } ? "Replace" : "Set";

    /// <summary>The chosen credential's label.</summary>
    public string Heading => Selected?.Label ?? "";

    /// <summary>Reads the list again. Keeps the chosen row by name.</summary>
    public async Task RefreshAsync(CancellationToken cancellationToken = default)
    {
        if (IsBusy)
        {
            return;
        }

        IsBusy = true;
        try
        {
            var reply = await _hotline.RequestAsync(ListCommand, Commands.NoArgs, cancellationToken);
            if (reply.Error is { } error)
            {
                Summary = error.Text ?? error.Message;
                return;
            }

            var rows = new List<CredentialRow>();
            var reported = true;
            foreach (var item in reply.Data.GetProperty("items").EnumerateArray())
            {
                var name = item.GetProperty("name").GetString();
                if (name is not null && Names.Contains(name))
                {
                    var set = item.GetProperty("set").GetBoolean();
                    reported &= item.TryGetProperty("last_used_at", out _);
                    var (used, accepted, refusal) = Usage(item, set);
                    rows.Add(Row(name, Text(item, "label") ?? name, Text(item, "used_by") ?? "", set, Text(item, "changed_at"), used, accepted, refusal));
                }
            }

            var keep = Selected?.Name;
            Rows = rows;
            Summary = reply.Data.GetProperty("text").GetString() ?? "";
            UsageNote = reported ? UsageSinceStart : "Last used, last accepted and the last refusal are not available from this service.";
            Selected = rows.FirstOrDefault(r => r.Name == keep);
        }
        catch (Exception e) when (e is IOException or TimeoutException or InvalidDataException or UnauthorizedAccessException or KeyNotFoundException or InvalidOperationException or FormatException)
        {
            Summary = "Board cannot read the credentials: " + e.Message;
        }
        finally
        {
            IsBusy = false;
        }
    }

    /// <summary>
    /// Sends <paramref name="value"/> once in <c>credential.set</c> for the chosen credential (ADR 0019 9.3, 9.4). The
    /// caller has already cleared the PasswordBox; the args buffer is zeroed after the send.
    /// </summary>
    public async Task SetAsync(string value, CancellationToken cancellationToken = default)
    {
        if (!CanAct || Selected is not { } row)
        {
            return;
        }

        // contracts credential.set value: 1 to 4,096 characters, no control characters, well-formed UTF-16 (an
        // unpaired surrogate cannot be written as UTF-8). The message never quotes it.
        if (value.Length is 0 or > 4096 || value.Any(c => c < ' ' || c == '\u007f') || !IsWellFormed(value))
        {
            FieldError = ValueRule;
            return;
        }

        FieldError = "";
        Answer = "";
        Refusal = "";
        // Room for the worst-case escaped value, so the buffer never grows and leaves an unzeroed copy behind.
        var args = new ArrayBufferWriter<byte>((value.Length * 18) + 8192);
        try
        {
            // Relaxed escaping writes most keys unescaped, so neither side makes an unescaping copy (ADR 9.4).
            try
            {
                using var json = new Utf8JsonWriter(args, new JsonWriterOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping });
                json.WriteStartObject();
                json.WriteString("name", row.Name);
                json.WriteString("value", value);
                json.WriteEndObject();
            }
            catch (ArgumentException)
            {
                // The writer refuses text it cannot encode. Its message is not shown, in case it quotes the value.
                FieldError = ValueRule;
                return;
            }

            var data = await SendAsync(SetCommand, args.WrittenMemory, cancellationToken);
            if (data is { } d)
            {
                Replace(row, true, Text(d, "changed_at"), Text(d, "text"));
            }
        }
        finally
        {
            // ArrayBufferWriter.Clear zeroes the written bytes in place.
            args.Clear();
        }
    }

    /// <summary>Sends <c>credential.delete</c> for <paramref name="row"/> after the view's confirmation, if it is still the chosen row.</summary>
    public async Task DeleteAsync(CredentialRow row, CancellationToken cancellationToken = default)
    {
        if (!CanDelete || Selected != row)
        {
            return;
        }

        Answer = "";
        Refusal = "";
        using var buffer = new MemoryStream();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            json.WriteString("name", row.Name);
            json.WriteEndObject();
        }

        var data = await SendAsync(DeleteCommand, buffer.ToArray(), cancellationToken);
        if (data is { } d)
        {
            Replace(row, false, null, Text(d, "text"));
        }
    }

    private async Task<JsonElement?> SendAsync(string command, ReadOnlyMemory<byte> args, CancellationToken cancellationToken)
    {
        IsBusy = true;
        try
        {
            var reply = await _hotline.RequestAsync(command, args, cancellationToken);
            if (reply.Error is { } error)
            {
                Refusal = error.Text ?? error.Message;
                return null;
            }

            return reply.Data;
        }
        catch (Exception e) when (e is IOException or TimeoutException or InvalidDataException or UnauthorizedAccessException)
        {
            Refusal = "Board cannot reach the Bureau service: " + e.Message;
            return null;
        }
        finally
        {
            IsBusy = false;
        }
    }

    // The new snapshot behind the controls: swap the row, keep it chosen (which disarms), then show the answer.
    private void Replace(CredentialRow row, bool set, string? changedAt, string? text)
    {
        // Usage is as the service last said: a new value has not been sent anywhere, but only a re-read can say what the service now records.
        var next = Row(row.Name, row.Label, row.UsedBy, set, changedAt, set ? row.LastUsed : "", set ? row.LastAccepted : "", set ? row.LastError : "");
        Rows = Rows.Select(r => r.Name == row.Name ? next : r).ToList();
        Selected = next;
        Answer = text ?? "";
    }

    private static bool IsWellFormed(string value)
    {
        for (var i = 0; i < value.Length; i++)
        {
            if (char.IsHighSurrogate(value[i]) && i + 1 < value.Length && char.IsLowSurrogate(value[i + 1]))
            {
                i++;
            }
            else if (char.IsSurrogate(value[i]))
            {
                return false;
            }
        }

        return true;
    }

    private static string? Text(JsonElement data, string name) =>
        data.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String ? value.GetString() : null;

    private CredentialRow Row(string name, string label, string usedBy, bool set, string? changedAt, string lastUsed, string lastAccepted, string lastError) =>
        new(name, label, usedBy, set, When(changedAt, ""), lastUsed, lastAccepted, lastError);

    // The three usage columns for a credential that is set: a missing field is a service that does not say, null is "none yet".
    private (string Used, string Accepted, string Error) Usage(JsonElement item, bool set)
    {
        if (!set || !item.TryGetProperty("last_used_at", out _))
        {
            return ("", "", "");
        }

        var error = Text(item, "last_error_code");
        // A refusal with no send time says only the refusal: "Refused: unauthorised (HTTP 401)", never "Refused None yet".
        var usedAt = When(Text(item, "last_used_at"), "");
        var refused = error is null ? "" : "Refused" + (usedAt.Length > 0 ? " " + usedAt : "") + ": " + RefusalWords(error);
        return (usedAt.Length > 0 ? usedAt : "None yet", When(Text(item, "last_ok_at"), "None yet"), refused);
    }

    /// <summary>A provider's refusal code in words: <c>http_401</c> is "unauthorised (HTTP 401)"; another code keeps its words.</summary>
    public static string RefusalWords(string code)
    {
        if (code.StartsWith("http_", StringComparison.Ordinal)
            && int.TryParse(code.AsSpan(5), NumberStyles.None, CultureInfo.InvariantCulture, out var status))
        {
            var words = status switch
            {
                400 => "bad request",
                401 => "unauthorised",
                403 => "forbidden",
                404 => "not found",
                429 => "too many requests",
                _ => "",
            };
            var http = "HTTP " + status.ToString(CultureInfo.InvariantCulture);
            return words.Length > 0 ? words + " (" + http + ")" : http;
        }

        return code.Replace('_', ' ');
    }

    private string When(string? timestamp, string none) =>
        DateTimeOffset.TryParse(timestamp, CultureInfo.InvariantCulture, DateTimeStyles.AssumeUniversal, out var at)
            ? NewsFormat.Time(at, _time.GetUtcNow(), _zone())
            : none;

    partial void OnSelectedChanged(CredentialRow? value)
    {
        FieldError = "";
        Answer = "";
        Refusal = "";
        Guard.Disarm();
    }
}
