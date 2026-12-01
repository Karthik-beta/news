using System.ComponentModel;
using System.Globalization;
using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;
using NewsBoard.Core.Hotline;

namespace NewsBoard.Core.Shell;

/// <summary>Settings that live on this laptop only: theme, notification categories, window placement (ADR 0019 section 4).</summary>
public interface ILocalStore
{
    /// <summary>The saved text, or null.</summary>
    string? Load(string key);

    /// <summary>Saves <paramref name="value"/>.</summary>
    void Save(string key, string value);

    /// <summary>Forgets <paramref name="key"/>.</summary>
    void Remove(string key);
}

/// <summary>A store that forgets everything when Board closes: unpackaged runs and tests.</summary>
public sealed class MemoryLocalStore : ILocalStore
{
    private readonly Dictionary<string, string> _values = new();

    /// <inheritdoc/>
    public string? Load(string key) => _values.GetValueOrDefault(key);

    /// <inheritdoc/>
    public void Save(string key, string value) => _values[key] = value;

    /// <inheritdoc/>
    public void Remove(string key) => _values.Remove(key);
}

/// <summary>
/// The Settings screen: appearance and notification categories (local), Standing and the Rota schedules
/// (<c>standing.get</c>, R tier, and <c>standing.set</c>, H tier), and the service's status and last log lines
/// (<c>service.ping</c>, <c>service.log</c>, R tier). Schedules are Standing keys, so one Save sends every changed
/// setting and schedule in one <c>standing.set</c> at the version this screen loaded.
/// </summary>
public sealed partial class SettingsViewModel : ObservableObject
{
    /// <summary>Where the window's saved position lives (the app's WindowPlacement writes it).</summary>
    public const string WindowPlacementKey = "window-placement";

    private const int LogLines = 30;
    private static readonly byte[] LogArgs = "{\"limit\":30}"u8.ToArray();

    private readonly IHotline _hotline;
    private readonly TimeProvider _time;
    private readonly Func<TimeZoneInfo> _zone;
    private ILocalStore _store = new MemoryLocalStore();
    private bool _busy;

    // Standing's version when the settings were loaded: Save sends this one, never a fresh read, so a change made
    // elsewhere since then is refused as a conflict instead of being overwritten.
    private long? _loadedVersion;

    /// <summary>A screen that reads through <paramref name="hotline"/> and shows times in <paramref name="zone"/>'s zone.</summary>
    public SettingsViewModel(IHotline hotline, TimeProvider time, HTierGuard guard, Func<TimeZoneInfo> zone)
    {
        _hotline = hotline;
        _time = time;
        _zone = zone;
        Guard = guard;
        Settings = [];
        Schedules = [];
        Log = [];
        Notifications = [];
        Theme = "system";
        ServiceLine = "";
        ServiceDetail = "";
        LogNote = "";
        ScheduleZoneLine = "";
        StandingEmpty = "";
        SchedulesEmpty = "";
        Answer = "";
        Refusal = "";
        SaveName = "Save settings";
        CanReload = true;
        UseStore(_store);
        guard.PropertyChanged += OnGuardChanged;
    }

    /// <summary>The shell's high-tier guard.</summary>
    public HTierGuard Guard { get; }

    /// <summary>Every Standing key that is not a schedule.</summary>
    [ObservableProperty]
    public partial IReadOnlyList<SettingRow> Settings { get; private set; }

    /// <summary>Rota's schedules.</summary>
    [ObservableProperty]
    public partial IReadOnlyList<ScheduleRow> Schedules { get; private set; }

    /// <summary>The five notification categories.</summary>
    [ObservableProperty]
    public partial IReadOnlyList<NotifyRow> Notifications { get; private set; }

    /// <summary>The newest service log lines, oldest first.</summary>
    [ObservableProperty]
    public partial IReadOnlyList<ServiceLogRow> Log { get; private set; }

    /// <summary><c>system</c>, <c>light</c> or <c>dark</c>.</summary>
    [ObservableProperty]
    public partial string Theme { get; private set; }

    /// <summary>The service's own words about itself: "Bureau service up".</summary>
    [ObservableProperty]
    public partial string ServiceLine { get; private set; }

    /// <summary>Version, build, start time and Standing version.</summary>
    [ObservableProperty]
    public partial string ServiceDetail { get; private set; }

    /// <summary>Why the log is empty, when it is.</summary>
    [ObservableProperty]
    public partial string LogNote { get; private set; }

    /// <summary>"Cron lines run in Asia/Kolkata".</summary>
    [ObservableProperty]
    public partial string ScheduleZoneLine { get; private set; }

    /// <summary>A sentence when the service has no settings, else empty.</summary>
    [ObservableProperty]
    public partial string StandingEmpty { get; private set; }

    /// <summary>A sentence when there are no schedules, else empty.</summary>
    [ObservableProperty]
    public partial string SchedulesEmpty { get; private set; }

    /// <summary>The service's reply to the last change, or the result of a local action.</summary>
    [ObservableProperty]
    public partial string Answer { get; private set; }

    /// <summary>A refusal or failure in words, in bold ink (never crimson: that is for form fields).</summary>
    [ObservableProperty]
    public partial string Refusal { get; private set; }

    /// <summary>Whether a Standing or schedule value was edited and not yet saved.</summary>
    [ObservableProperty]
    public partial bool HasChanges { get; private set; }

    /// <summary>Whether Save may be pressed: something changed, the guard is armed and no save is running.</summary>
    [ObservableProperty]
    public partial bool CanSave { get; private set; }

    /// <summary>Whether Reload may be pressed: not while a save is in flight.</summary>
    [ObservableProperty]
    public partial bool CanReload { get; private set; }

    /// <summary>Save's accessible name, with the count: "Save 2 changed settings".</summary>
    [ObservableProperty]
    public partial string SaveName { get; private set; }

    /// <summary>Reads local settings from <paramref name="store"/>.</summary>
    public void UseStore(ILocalStore store)
    {
        _store = store;
        var saved = store.Load("theme");
        Theme = saved is "light" or "dark" ? saved : "system";
        Notifications =
        [
            Notify("gates", "Gates waiting"),
            Notify("run-failed", "Run failed"),
            Notify("run-finished", "Run finished"),
            Notify("credentials", "Credential warnings"),
            Notify("service", "Service state"),
        ];
    }

    /// <summary>Saves the theme; the page applies it.</summary>
    public void SetTheme(string theme)
    {
        if (theme is "system" or "light" or "dark")
        {
            _store.Save("theme", theme);
            Theme = theme;
        }
    }

    /// <summary>Set once the position is forgotten: the window must not save it again when it closes.</summary>
    public bool IsWindowPlacementForgotten { get; private set; }

    /// <summary>Forgets the saved window position; Board opens at its default size next time.</summary>
    public void ForgetWindowPlacement()
    {
        _store.Remove(WindowPlacementKey);
        IsWindowPlacementForgotten = true;
        Refusal = "";
        Answer = "The saved window position is forgotten. Board opens at its default size next time.";
    }

    /// <summary>Clears the last answer, drops unsaved edits and reads everything again.</summary>
    public Task LoadAsync(CancellationToken cancellationToken = default)
    {
        Answer = "";
        Refusal = "";
        return ReadAsync(cancellationToken);
    }

    /// <summary>Reloads from the service and drops unsaved edits.</summary>
    public void Reload()
    {
        if (!_busy)
        {
            _ = LoadAsync();
        }
    }

    /// <summary>Sends every changed setting and schedule as one <c>standing.set</c> (H tier).</summary>
    public void Save() => _ = SaveAsync();

    /// <summary>Sends the changes at the version this screen loaded; a refusal keeps the edits.</summary>
    public async Task SaveAsync()
    {
        // The action is disabled before anything awaits, whatever the guard said a moment ago.
        Guard.Disarm();
        _busy = true;
        Recompute();
        Answer = "";
        Refusal = "";
        try
        {
            if (_loadedVersion is not { } version)
            {
                Refusal = "The service did not report its settings version, so nothing was changed.";
                return;
            }

            var changes = Collect();
            if (changes is null)
            {
                Refusal = "Fix the values marked in the lists first. Nothing was sent.";
                return;
            }

            if (changes.Count == 0)
            {
                return;
            }

            var reply = await _hotline.RequestAsync("standing.set", Args(version, changes));
            if (reply.Error is { } error)
            {
                // Edits and the loaded version stay: Reload is the user's choice, and saving again at the same
                // version is refused again rather than overwriting someone else's change.
                Refusal = error.Text ?? error.Message;
                return;
            }

            Answer = reply.Data.TryGetProperty("text", out var text) ? text.GetString() ?? "" : "";
            // The reply names the version this save created; keeping it means a failed re-read cannot make the
            // next save look like a conflict with our own change.
            if (reply.Data.TryGetProperty("version", out var created) && created.TryGetInt64(out var createdVersion))
            {
                _loadedVersion = createdVersion;
            }

            await ReadAsync(CancellationToken.None);
        }
        catch (Exception e) when (IsServiceFailure(e))
        {
            Refusal = e.Message;
        }
        finally
        {
            _busy = false;
            Recompute();
        }
    }

    internal void Touch() => Recompute();

    internal void SetNotify(NotifyRow row) => _store.Save("notify." + row.Key, row.IsOn ? "on" : "off");

    private static byte[] Args(long version, List<(string Key, string Json)> changes)
    {
        using var stream = new MemoryStream();
        using (var writer = new Utf8JsonWriter(stream))
        {
            writer.WriteStartObject();
            writer.WriteNumber("base_version", version);
            writer.WriteStartArray("changes");
            foreach (var (key, json) in changes)
            {
                writer.WriteStartObject();
                writer.WriteString("key", key);
                writer.WritePropertyName("value");
                writer.WriteRawValue(json);
                writer.WriteEndObject();
            }

            writer.WriteEndArray();
            writer.WriteEndObject();
        }

        return stream.ToArray();
    }

    private static bool IsServiceFailure(Exception e) =>
        e is IOException or TimeoutException or InvalidDataException or JsonException or UnauthorizedAccessException or FormatException;

    private NotifyRow Notify(string key, string title) => new(this, key, title, _store.Load("notify." + key) != "off");

    // Null when a value cannot be sent; each bad row says why under its own field.
    private List<(string Key, string Json)>? Collect()
    {
        var changes = new List<(string Key, string Json)>();
        var valid = true;
        foreach (var row in Settings.Where(r => r.IsChanged))
        {
            if (row.TryBuild(out var json))
            {
                changes.Add((row.Key, json));
            }
            else
            {
                valid = false;
            }
        }

        foreach (var row in Schedules.Where(r => r.IsChanged))
        {
            if (row.TryBuild(out var json))
            {
                changes.Add((row.Key, json));
            }
            else
            {
                valid = false;
            }
        }

        return valid ? changes : null;
    }

    private void Recompute()
    {
        var count = Settings.Count(r => r.IsChanged) + Schedules.Count(r => r.IsChanged);
        HasChanges = count > 0;
        CanSave = count > 0 && Guard.IsArmed && !_busy;
        CanReload = !_busy;
        SaveName = "Save " + NewsFormat.Whole(count) + " changed " + (count == 1 ? "setting" : "settings");
    }

    private void OnGuardChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(HTierGuard.IsArmed))
        {
            Recompute();
        }
    }

    private async Task ReadAsync(CancellationToken cancellationToken)
    {
        // What the controls act on is about to change: hold them before the first await.
        Guard.Disarm();
        try
        {
            var ping = await _hotline.RequestAsync(Commands.ServicePing, Commands.NoArgs, cancellationToken);
            if (ping.Error is { } pingError)
            {
                Refusal = pingError.Text ?? pingError.Message;
                return;
            }

            var status = ping.Data.Deserialize(HotlineJson.Default.PingData)
                ?? throw new InvalidDataException("The service sent an empty status.");
            var reply = await _hotline.RequestAsync("standing.get", Commands.NoArgs, cancellationToken);
            if (reply.Error is { } error)
            {
                Refusal = error.Text ?? error.Message;
                return;
            }

            var data = reply.Data.Deserialize(SettingsJson.Default.StandingData)
                ?? throw new InvalidDataException("The service sent an empty settings list.");
            _loadedVersion = data.Version;
            var zone = _zone();
            var now = _time.GetUtcNow();
            Settings = data.Items.Where(i => i.Type != "schedule").Select(i => new SettingRow(this, i)).ToList();
            Schedules = data.Items.Where(i => i.Type == "schedule").Select(i => new ScheduleRow(this, i)).ToList();
            StandingEmpty = Settings.Count == 0 ? "The service reports no settings." : "";
            SchedulesEmpty = Schedules.Count == 0 ? "No schedules are set. Rota starts nothing on its own until one is." : "";
            var rota = data.Items.FirstOrDefault(i => i.Key == "rota.time_zone");
            ScheduleZoneLine = "Cron lines run in " + (rota is null ? "the service's time zone" : SettingRow.Show(rota.Value));
            ServiceLine = status.Text;
            ServiceDetail = "Version " + status.Version + ", build " + status.Build + ", started "
                + NewsFormat.Time(DateTimeOffset.Parse(status.StartedAt, CultureInfo.InvariantCulture), now, zone)
                + ", Standing version " + NewsFormat.Whole(data.Version);
            await ReadLogAsync(now, zone, cancellationToken);
            Guard.Disarm();
            Recompute();
        }
        catch (Exception e) when (IsServiceFailure(e))
        {
            Refusal = e.Message;
        }
    }

    private async Task ReadLogAsync(DateTimeOffset now, TimeZoneInfo zone, CancellationToken cancellationToken)
    {
        var reply = await _hotline.RequestAsync("service.log", LogArgs, cancellationToken);
        if (reply.Error is { } error)
        {
            Log = [];
            LogNote = error.Text ?? error.Message;
            return;
        }

        var data = reply.Data.Deserialize(SettingsJson.Default.ServiceLogData)
            ?? throw new InvalidDataException("The service sent an empty log.");
        Log = data.Items.OrderBy(l => l.Seq).TakeLast(LogLines).Select(l => new ServiceLogRow(l, now, zone)).ToList();
        LogNote = Log.Count == 0 ? "The service has logged nothing at info or above since it started." : "";
    }
}
