using System.Globalization;
using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;
using NewsBoard.Core.Hotline;

namespace NewsBoard.Core.Shell;

/// <summary>
/// One row of the Sources table, as finished strings (design/board.md W13). <see cref="Toggle"/> is the H-tier
/// control: the page binds its <c>IsEnabled</c> to <see cref="Guard"/>'s <c>IsArmed</c>.
/// </summary>
public sealed class SourceRow
{
    private readonly SourcesViewModel _owner;

    internal SourceRow(SourcesViewModel owner, SourceItem item, DateTimeOffset now, TimeZoneInfo zone)
    {
        _owner = owner;
        SourceId = item.SourceId;
        Name = item.Name;
        Publisher = item.Publisher;
        // The switch acts on the effective value: Standing's setting when there is one, else the registry's.
        var on = item.EnabledSetting ?? item.Enabled;
        TurnOn = !on;
        ToggleLabel = on ? "Turn off" : "Turn on";
        ToggleName = ToggleLabel + " " + item.Name;
        ProbeName = "Probe " + item.Name;
        State = item.Enabled ? "On" : "Off";
        StateNote = item.EnabledSetting is { } setting && setting != item.Enabled ? "Standing says " + (setting ? "on" : "off") : "";
        LastSuccess = item.LastSuccessAt is { } success ? NewsFormat.Time(DateTimeOffset.Parse(success, CultureInfo.InvariantCulture), now, zone) : "Never";

        var health = HealthWords(item.Health);
        if (item.HealthSince is { } since)
        {
            health += ", since " + DateOnly.ParseExact(since, "yyyy-MM-dd", CultureInfo.InvariantCulture).ToString("d MMM", NewsFormat.Culture);
        }

        Health = health;
        IsHealthy = item.Health == "green";
        var detail = new List<string>();
        if (item.HealthReason is { Length: > 0 } reason)
        {
            detail.Add(reason);
        }

        if (item.LastOutcome == "failed" && item.LastError is { } error)
        {
            detail.Add("Last fetch failed " + NewsFormat.Time(DateTimeOffset.Parse(error.At, CultureInfo.InvariantCulture), now, zone) + ": " + error.Message);
        }

        HealthDetail = string.Join("\n", detail);

        var key = new List<string>();
        if (item.NeedsKey)
        {
            key.Add(item.KeySet == true ? "Key set" : "Key missing");
        }

        if (item.NeedsContact)
        {
            key.Add(item.ContactSet == true ? "Contact email set" : "Contact email missing");
        }

        Key = key.Count == 0 ? "None needed" : string.Join(", ", key);
    }

    /// <summary>The registry id, used in the <c>sources.&lt;id&gt;.enabled</c> setting.</summary>
    public string SourceId { get; }

    /// <summary>The source's name.</summary>
    public string Name { get; }

    /// <summary>Who publishes it.</summary>
    public string Publisher { get; }

    /// <summary>Health in words, with the date it began when the service gives one.</summary>
    public string Health { get; }

    /// <summary>The health is green: the words show in <c>color.live</c> (design/board.md, live states).</summary>
    public bool IsHealthy { get; }

    /// <summary>The reason and the last failed fetch; empty when there is nothing to say.</summary>
    public string HealthDetail { get; }

    /// <summary>The latest successful fetch, or "Never".</summary>
    public string LastSuccess { get; }

    /// <summary>Whether the key and contact email are set, never their values.</summary>
    public string Key { get; }

    /// <summary>"On" or "Off": the registry's switch, which the Runner honours.</summary>
    public string State { get; }

    /// <summary>Only when Standing holds a different value than the registry's switch.</summary>
    public string StateNote { get; }

    /// <summary>"Turn on" or "Turn off".</summary>
    public string ToggleLabel { get; }

    /// <summary>The toggle's accessible name: "Turn off FRED".</summary>
    public string ToggleName { get; }

    /// <summary>The Probe button's accessible name: "Probe FRED".</summary>
    public string ProbeName { get; }

    /// <summary>The high-tier guard the toggle button waits on.</summary>
    public HTierGuard Guard => _owner.Guard;

    /// <summary>The screen's view model, whose <see cref="SourcesViewModel.CanProbe"/> the Probe button waits on.</summary>
    public SourcesViewModel Owner => _owner;

    internal bool TurnOn { get; }

    /// <summary>Sends the switch as a Standing change (<c>standing.set</c>, H tier).</summary>
    public void Toggle() => _ = _owner.SetEnabledAsync(this);

    /// <summary>Makes one live discovery call for this source (<c>sources.probe</c>, R tier); it changes nothing.</summary>
    public void Probe() => _ = _owner.ProbeAsync(this);

    private static string HealthWords(string health) => health switch
    {
        "green" => "Healthy",
        "amber" => "Needs attention",
        "red" => "Failing",
        _ => "Not checked yet",
    };
}

/// <summary>
/// The Sources screen: each source's health, last success, key state and on or off (<c>sources.list</c>, R tier).
/// Turning one on or off is a Standing change, so it is H tier and goes through the shell's guard.
/// </summary>
public sealed partial class SourcesViewModel : ObservableObject
{
    private const string ProbeCommand = "sources.probe";

    private readonly IHotline _hotline;
    private readonly TimeProvider _time;
    private readonly Func<TimeZoneInfo> _zone;
    private readonly ServiceFeatures _features;

    // Standing's version when the list was loaded: standing.set sends this one, so a change made elsewhere since
    // then is refused as a conflict instead of being overwritten.
    private long? _loadedVersion;

    /// <summary>A screen that reads through <paramref name="hotline"/> and shows times in <paramref name="zone"/>'s zone.</summary>
    public SourcesViewModel(IHotline hotline, TimeProvider time, HTierGuard guard, Func<TimeZoneInfo> zone, ServiceFeatures features)
    {
        _hotline = hotline;
        _time = time;
        _zone = zone;
        _features = features;
        _features.PropertyChanged += (_, _) =>
        {
            OnPropertyChanged(nameof(CanProbe));
            OnPropertyChanged(nameof(ProbeNote));
        };
        Guard = guard;
        Rows = [];
        ZoneLine = "";
        EmptyText = "";
        Answer = "";
        Refusal = "";
        ProbeAnswer = "";
    }

    /// <summary>The shell's high-tier guard.</summary>
    public HTierGuard Guard { get; }

    /// <summary>One row per source, in the service's order.</summary>
    [ObservableProperty]
    public partial IReadOnlyList<SourceRow> Rows { get; private set; }

    /// <summary>"Times in IST", stated once.</summary>
    [ObservableProperty]
    public partial string ZoneLine { get; private set; }

    /// <summary>A sentence when there are no sources, else empty.</summary>
    [ObservableProperty]
    public partial string EmptyText { get; private set; }

    /// <summary>The service's reply to the last change, shown under the table.</summary>
    [ObservableProperty]
    public partial string Answer { get; private set; }

    /// <summary>A refusal or failure in words, shown in bold ink under the table.</summary>
    [ObservableProperty]
    public partial string Refusal { get; private set; }

    /// <summary>The service's reply to the last probe, which names the source; a refusal goes to <see cref="Refusal"/>.</summary>
    [ObservableProperty]
    public partial string ProbeAnswer { get; private set; }

    /// <summary>True from a click of Probe until the reply: one probe at a time.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanProbe))]
    public partial bool IsProbing { get; private set; }

    /// <summary>Whether the service answers <c>sources.probe</c> and no probe is in flight.</summary>
    public bool CanProbe => !IsProbing && _features.Has(ProbeCommand);

    /// <summary>"Probe is not available from this service." when it lacks the command; empty otherwise.</summary>
    public string ProbeNote => _features.Has(ProbeCommand) ? "" : "Probe is not available from this service.";

    /// <summary>Clears the last answer and reads the list.</summary>
    public Task LoadAsync(CancellationToken cancellationToken = default)
    {
        Answer = "";
        Refusal = "";
        return ReadAsync(cancellationToken);
    }

    internal async Task SetEnabledAsync(SourceRow row)
    {
        Guard.Disarm();
        Answer = "";
        Refusal = "";
        try
        {
            if (_loadedVersion is not { } version)
            {
                Refusal = "The service did not report its settings version, so nothing was changed.";
                return;
            }

            var args = JsonSerializer.SerializeToUtf8Bytes(
                new StandingSetArgs(version, [new SettingChange("sources." + row.SourceId + ".enabled", row.TurnOn)]),
                ScreenJson.Default.StandingSetArgs);
            var reply = await _hotline.RequestAsync("standing.set", args);
            if (reply.Error is { } error)
            {
                Refuse(error);
            }
            else
            {
                Answer = reply.Data.TryGetProperty("text", out var text) ? text.GetString() ?? "" : "";
            }
        }
        catch (Exception e) when (IsServiceFailure(e))
        {
            Refusal = e.Message;
        }

        await ReadAsync(CancellationToken.None);
    }

    internal async Task ProbeAsync(SourceRow row)
    {
        if (!CanProbe)
        {
            return;
        }

        // R tier, so no guard: but one probe at a time, since the service allows one per source per 30 seconds.
        IsProbing = true;
        ProbeAnswer = "";
        Refusal = "";
        try
        {
            var args = JsonSerializer.SerializeToUtf8Bytes(new ProbeArgs(row.SourceId), ScreenJson.Default.ProbeArgs);
            var reply = await _hotline.RequestAsync(ProbeCommand, args);
            if (reply.Error is { } error)
            {
                Refusal = ProbeRefusal(row, error);
            }
            else
            {
                ProbeAnswer = reply.Data.TryGetProperty("text", out var text) ? text.GetString() ?? "" : "";
            }
        }
        catch (Exception e) when (IsServiceFailure(e))
        {
            Refusal = row.Name + ": " + e.Message;
        }
        finally
        {
            IsProbing = false;
        }
    }

    private static string ProbeRefusal(SourceRow row, HotlineError error)
    {
        // One probe per source per 30 seconds, service-wide: the service says how long is left.
        if (error.Code == "rate_limited" && error.Details is { ValueKind: JsonValueKind.Object } details
            && details.TryGetProperty("retry_after_seconds", out var seconds) && seconds.ValueKind == JsonValueKind.Number)
        {
            var left = seconds.GetInt64();
            return row.Name + " was probed a moment ago. Try again in " + NewsFormat.Whole(left) + (left == 1 ? " second." : " seconds.");
        }

        // The screen has one refusal line for every row, so it names the source.
        return row.Name + ": " + (error.Text ?? error.Message);
    }

    private async Task ReadAsync(CancellationToken cancellationToken)
    {
        try
        {
            // The version is read before the list, so it can only be older than the list, never newer.
            var ping = await _hotline.RequestAsync(Commands.ServicePing, Commands.NoArgs, cancellationToken);
            if (ping.Error is { } pingError)
            {
                Refuse(pingError);
                return;
            }

            var loaded = ping.Data.Deserialize(HotlineJson.Default.PingData)?.SettingsVersion;
            var reply = await _hotline.RequestAsync("sources.list", Commands.NoArgs, cancellationToken);
            if (reply.Error is { } error)
            {
                Refuse(error);
                return;
            }

            var data = reply.Data.Deserialize(ScreenJson.Default.SourcesData)
                ?? throw new InvalidDataException("The service sent an empty source list.");
            _loadedVersion = loaded;
            var zone = _zone();
            var now = _time.GetUtcNow();
            Rows = data.Items.Select(item => new SourceRow(this, item, now, zone)).ToList();
            ZoneLine = "Times in " + NewsFormat.ZoneLabel(zone);
            EmptyText = Rows.Count == 0 ? "No sources are registered yet. They appear after the first sources sync." : "";
            Guard.Disarm();
        }
        catch (Exception e) when (IsServiceFailure(e))
        {
            Refusal = e.Message;
        }
    }

    private void Refuse(HotlineError error) => Refusal = error.Text ?? error.Message;

    private static bool IsServiceFailure(Exception e) =>
        e is IOException or TimeoutException or InvalidDataException or JsonException or UnauthorizedAccessException or FormatException;
}
