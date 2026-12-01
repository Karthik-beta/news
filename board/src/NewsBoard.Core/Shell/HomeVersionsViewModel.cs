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
    internal HomeVersionRow(HomeVersionsViewModel owner, int version, bool isLive)
    {
        Owner = owner;
        Version = version;
        IsLive = isLive;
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

    /// <summary>The button's accessible name: "Roll back to curation v12".</summary>
    public string ActionName { get; }

    /// <summary>The dialog's question.</summary>
    public string ConfirmTitle { get; }

    /// <summary>What rolling back does.</summary>
    public string ConfirmBody { get; }

    /// <summary>Whether the button may act: not the live version, the guard is armed and no rollback is in flight.</summary>
    public bool CanAct(bool armed, bool busy) => armed && !busy && !IsLive;

    /// <summary>Sends <c>home.rollback</c> for this row's version (H tier).</summary>
    public Task ActAsync() => Owner.RollbackAsync(this);
}

/// <summary>
/// The Home versions screen: curations of the home page, which one is live, and roll back (<c>home.rollback</c>, H tier).
/// The Hotline has no command that lists curations or names the live one, so the list stays empty and says so.
/// </summary>
public sealed partial class HomeVersionsViewModel : ObservableObject
{
    private readonly IHotline _hotline;

    /// <summary>A screen that rolls back through <paramref name="hotline"/>.</summary>
    public HomeVersionsViewModel(IHotline hotline, HTierGuard guard)
    {
        _hotline = hotline;
        Guard = guard;
        Rows = [];
        Unavailable = "";
        Answer = "";
        Refusal = "";
    }

    /// <summary>The shell's high-tier guard.</summary>
    public HTierGuard Guard { get; }

    /// <summary>One row per curation, newest first.</summary>
    [ObservableProperty]
    public partial IReadOnlyList<HomeVersionRow> Rows { get; private set; }

    /// <summary>Why the list is empty: the service has no command for it.</summary>
    [ObservableProperty]
    public partial string Unavailable { get; private set; }

    /// <summary>The service's reply to the last rollback.</summary>
    [ObservableProperty]
    public partial string Answer { get; private set; }

    /// <summary>A refusal or failure in words, in bold ink.</summary>
    [ObservableProperty]
    public partial string Refusal { get; private set; }

    /// <summary>True from the click of Roll back until the reply: one rollback at a time.</summary>
    [ObservableProperty]
    public partial bool IsBusy { get; private set; }

    /// <summary>Shows the list. No Hotline command lists curations yet (it needs a home.list), so it says so.</summary>
    public Task LoadAsync()
    {
        Answer = "";
        Refusal = "";
        Unavailable = "The list of home page curations is not available from this service, so there is nothing to roll back to yet.";
        Show([], null);
        return Task.CompletedTask;
    }

    // Where a future listing's versions land; versions are newest first.
    internal void Show(IReadOnlyList<int> versions, int? live)
    {
        Rows = versions.Select(v => new HomeVersionRow(this, v, v == live)).ToList();
        Guard.Disarm();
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
            var reply = await _hotline.RequestAsync("home.rollback", args);
            if (reply.Error is { } error)
            {
                Refusal = error.Text ?? error.Message;
            }
            else if (reply.Data.Deserialize(HomeDockerJson.Default.RollbackData) is { } data)
            {
                Answer = data.Text;
                Show(Rows.Select(r => r.Version).ToList(), data.LiveVersion);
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
