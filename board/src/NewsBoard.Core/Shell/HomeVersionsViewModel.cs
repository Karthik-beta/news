using System.Globalization;
using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;
using NewsBoard.Core.Hotline;

namespace NewsBoard.Core.Shell;

/// <summary>
/// One curation of the home page. Rolling back is H tier: the page enables the button with <see cref="CanAct"/>, and
/// both the confirmation dialog and the request read this one object.
/// </summary>
public sealed class HomeVersionRow
{
    internal HomeVersionRow(HomeVersionsViewModel owner, int version, bool isLive, string published = "", string madeBy = "", string curator = "")
    {
        Owner = owner;
        Version = version;
        IsLive = isLive;
        Published = published;
        MadeBy = madeBy;
        Curator = curator;
        Title = "Curation v" + version.ToString(CultureInfo.InvariantCulture);
        State = isLive ? "Live" : "";
        ActionName = "Roll back to curation v" + version.ToString(CultureInfo.InvariantCulture);
        ConfirmTitle = ActionName + "?";
        ConfirmBody = "Makes curation v" + version.ToString(CultureInfo.InvariantCulture) + " the live home page again, and clears the cached pages that show it.";
    }

    /// <summary>The screen's view model, for the busy flag and the guard.</summary>
    public HomeVersionsViewModel Owner { get; }

    /// <summary>The version, which is also the request's argument.</summary>
    public int Version { get; }

    /// <summary>Whether this is the version readers see now.</summary>
    public bool IsLive { get; }

    /// <summary>"Curation v12".</summary>
    public string Title { get; }

    /// <summary>"Live" or empty.</summary>
    public string State { get; }

    /// <summary>When it was published, in the service's zone (when it was saved if it never was).</summary>
    public string Published { get; }

    /// <summary>The run that made it ("Frontpage r_c3m1"), or that it was saved outside a run or its run is gone.</summary>
    public string MadeBy { get; }

    /// <summary>The model that curated it, or "Not recorded".</summary>
    public string Curator { get; }

    /// <summary>The button's accessible name: "Roll back to curation v12".</summary>
    public string ActionName { get; }

    /// <summary>The dialog's question.</summary>
    public string ConfirmTitle { get; }

    /// <summary>What rolling back does.</summary>
    public string ConfirmBody { get; }

    /// <summary>Whether the button may act: not the live version, the guard is armed and no rollback is in flight.</summary>
    public bool CanAct(bool armed, bool busy) => armed && !busy && !IsLive;

    /// <summary>The same row with the live marker set or cleared, for after a rollback.</summary>
    internal HomeVersionRow WithLive(bool live) => new(Owner, Version, live, Published, MadeBy, Curator);

    /// <summary>Sends <c>home.rollback</c> for this row's version (H tier).</summary>
    public Task ActAsync() => Owner.RollbackAsync(this);
}

/// <summary>
/// The Home versions screen: curations of the home page from <c>home.list</c> (R tier), which one is live, which run
/// made each, and roll back (<c>home.rollback</c>, H tier).
/// </summary>
public sealed partial class HomeVersionsViewModel : ObservableObject
{
    private const string ListCommand = "home.list";
    private const string RollbackCommand = "home.rollback";
    private const int Limit = 100;

    private readonly IHotline _hotline;
    private readonly TimeProvider _time;
    private readonly Func<TimeZoneInfo> _zone;
    private readonly ServiceFeatures _features;

    // Whether a list has been asked for, and whether the service had both commands then: a ping that changes the
    // answer reloads the screen, so a list read before the first ping cannot keep the wrong state.
    private bool _loaded;
    private bool _gate;

    /// <summary>A screen that lists and rolls back through <paramref name="hotline"/>, with times in <paramref name="zone"/>'s zone.</summary>
    public HomeVersionsViewModel(IHotline hotline, HTierGuard guard, TimeProvider time, Func<TimeZoneInfo> zone, ServiceFeatures features)
    {
        _hotline = hotline;
        _time = time;
        _zone = zone;
        _features = features;
        _features.PropertyChanged += (_, _) =>
        {
            if (_loaded && _features.Has(ListCommand, RollbackCommand) != _gate)
            {
                _ = LoadAsync();
            }
        };
        Guard = guard;
        Rows = [];
        Unavailable = "";
        EmptyText = "";
        Summary = "";
        Answer = "";
        Refusal = "";
    }

    /// <summary>The shell's high-tier guard.</summary>
    public HTierGuard Guard { get; }

    /// <summary>One row per curation, newest first.</summary>
    [ObservableProperty]
    public partial IReadOnlyList<HomeVersionRow> Rows { get; private set; }

    /// <summary>Why there is no list: the service lacks <c>home.list</c> or <c>home.rollback</c>. Empty when it has both.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasUnavailable))]
    public partial string Unavailable { get; private set; }

    /// <summary>Whether <see cref="Unavailable"/> shows, with the disabled Roll back button that goes with it.</summary>
    public bool HasUnavailable => Unavailable.Length > 0;

    /// <summary>A sentence when the service lists no curations, else empty.</summary>
    [ObservableProperty]
    public partial string EmptyText { get; private set; }

    /// <summary><c>home.list</c>'s own sentence ("13 curation versions; v13 is live."), with how many are shown when it is more than that.</summary>
    [ObservableProperty]
    public partial string Summary { get; private set; }

    /// <summary>The service's reply to the last rollback.</summary>
    [ObservableProperty]
    public partial string Answer { get; private set; }

    /// <summary>A refusal or failure in words, in bold ink.</summary>
    [ObservableProperty]
    public partial string Refusal { get; private set; }

    /// <summary>True from the click of Roll back until the reply: one rollback at a time.</summary>
    [ObservableProperty]
    public partial bool IsBusy { get; private set; }

    /// <summary>Reads the curations. A service without <c>home.list</c> and <c>home.rollback</c> gets the "not available" note instead.</summary>
    public async Task LoadAsync(CancellationToken cancellationToken = default)
    {
        // The rows on screen are about to be replaced: nothing can be rolled back to one until the new list is shown.
        Guard.Disarm();
        Answer = "";
        Refusal = "";
        EmptyText = "";
        Summary = "";
        _loaded = true;
        _gate = _features.Has(ListCommand, RollbackCommand);
        if (!_gate)
        {
            Unavailable = "The list of home page curations is not available from this service, so there is nothing to roll back to.";
            SetRows([]);
            return;
        }

        Unavailable = "";

        // The earlier rows stay on screen while the reply is out, so no Roll back is offered until it arrives.
        IsBusy = true;
        try
        {
            var args = JsonSerializer.SerializeToUtf8Bytes(new HomeListArgs(Limit), HomeDockerJson.Default.HomeListArgs);
            var reply = await _hotline.RequestAsync(ListCommand, args, cancellationToken);
            if (reply.Error is { } error)
            {
                Refusal = error.Text ?? error.Message;
                SetRows([]);
                return;
            }

            var data = reply.Data.Deserialize(HomeDockerJson.Default.HomeListData)
                ?? throw new InvalidDataException("The service sent an empty curation list.");
            var now = _time.GetUtcNow();
            var zone = _zone();
            SetRows(data.Items.Select(item => Row(item, now, zone)).ToList());
            // An empty list says so once, in the table's place; the service's own sentence would repeat it.
            Summary = data.Items.Count == 0 ? "" : data.Text + (data.Total > data.Items.Count ? " Showing the newest " + NewsFormat.Whole(data.Items.Count) + "." : "");
            EmptyText = data.Items.Count == 0 ? "No curation has been published yet." : "";
        }
        catch (Exception e) when (e is IOException or TimeoutException or InvalidDataException or JsonException or UnauthorizedAccessException or FormatException)
        {
            Refusal = e.Message;
            SetRows([]);
        }
        finally
        {
            IsBusy = false;
        }
    }

    // Shows versions with no details; versions are newest first.
    internal void Show(IReadOnlyList<int> versions, int? live) =>
        SetRows(versions.Select(v => new HomeVersionRow(this, v, v == live)).ToList());

    private void SetRows(IReadOnlyList<HomeVersionRow> rows)
    {
        Rows = rows;
        Guard.Disarm();
    }

    private HomeVersionRow Row(HomeCuration item, DateTimeOffset now, TimeZoneInfo zone)
    {
        var at = item.PublishedAt ?? item.CreatedAt;
        var made = item.Run switch
        {
            null => "Saved outside a run",
            { ShortId: null } => "A run that is no longer kept",
            var run => (run.Preset is { Length: > 0 } preset ? char.ToUpperInvariant(preset[0]) + preset[1..] + " " : "") + run.ShortId,
        };
        return new HomeVersionRow(
            this,
            item.Version,
            item.Live,
            NewsFormat.Time(DateTimeOffset.Parse(at, CultureInfo.InvariantCulture), now, zone),
            made,
            item.CuratorModel ?? "Not recorded");
    }

    internal async Task RollbackAsync(HomeVersionRow row)
    {
        // Before any await: nothing else can be clicked while this goes out, and the request names the shown row.
        Guard.Disarm();
        if (IsBusy || row.IsLive)
        {
            return;
        }

        IsBusy = true;
        Answer = "";
        Refusal = "";
        try
        {
            var args = JsonSerializer.SerializeToUtf8Bytes(new RollbackArgs(row.Version), HomeDockerJson.Default.RollbackArgs);
            var reply = await _hotline.RequestAsync(RollbackCommand, args);
            if (reply.Error is { } error)
            {
                Refusal = error.Text ?? error.Message;
            }
            else if (reply.Data.Deserialize(HomeDockerJson.Default.RollbackData) is { } data)
            {
                Answer = data.Text;
                SetRows(Rows.Select(r => r.WithLive(r.Version == data.LiveVersion)).ToList());
            }
        }
        catch (Exception e) when (e is IOException or TimeoutException or InvalidDataException or JsonException or UnauthorizedAccessException)
        {
            Refusal = e.Message;
        }
        finally
        {
            IsBusy = false;
        }
    }
}
