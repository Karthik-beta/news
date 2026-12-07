using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;
using NewsBoard.Core.Desk;
using NewsBoard.Core.Hotline;
using NewsBoard.Core.Updates;

namespace NewsBoard.Core.Shell;

/// <summary>
/// The window around every screen: the status words in the title bar, the state banner while Board cannot act
/// (design/board.md, "The state banner"), the service's time zone, and the high-tier guard shared by all screens.
/// </summary>
public sealed partial class ShellViewModel : ObservableObject, IDisposable
{
    // How long after service.update a dropped pipe means "restarting", not "not reachable".
    private static readonly TimeSpan RestartGrace = TimeSpan.FromMinutes(10);

    private readonly IHotline _hotline;
    private readonly TimeProvider _time;
    private DateTimeOffset _restartingUntil;

    /// <summary>
    /// A shell that reads the service through <paramref name="hotline"/> and checks for updates through
    /// <paramref name="updates"/> (canned and up to date when none is given: tests and the self-test). A Frontpage
    /// gate's screenshots are taken by <paramref name="previews"/> (none: a build with no browser).
    /// </summary>
    public ShellViewModel(IHotline hotline, TimeProvider time, IUpdateHost? updates = null, IPreviewShooter? previews = null)
    {
        _hotline = hotline;
        _time = time;
        Guard = new HTierGuard(time);
        Features = new ServiceFeatures();
        Desk = new DeskViewModel(hotline, Guard, previews);
        Credentials = new CredentialsViewModel(hotline, Guard, time, () => Zone);
        Sources = new SourcesViewModel(hotline, time, Guard, () => Zone, Features);
        Usage = new UsageViewModel(hotline);
        StartRun = new StartRunViewModel(hotline, time, Guard, () => Zone);
        Labelling = new LabellingViewModel(hotline, Guard);
        Settings = new SettingsViewModel(hotline, time, Guard, () => Zone);
        HomeVersions = new HomeVersionsViewModel(hotline, Guard, time, () => Zone, Features);
        Docker = new DockerViewModel(hotline, time, Guard, () => Zone);
        Updates = new UpdatesViewModel(hotline, updates ?? new CannedUpdateHost("current"), Guard, time, () => Zone)
        {
            ServiceRestarting = () => _restartingUntil = _time.GetUtcNow() + RestartGrace,
        };
        Updates.PropertyChanged += (_, e) =>
        {
            if (e.PropertyName == nameof(UpdatesViewModel.DeskLine))
            {
                Desk.UpdateLine = Updates.DeskLine;
            }
        };
        StatusWords = "Connecting";
        BannerTitle = "Connecting to the Bureau service";
        BannerMessage = "";
        IsBannerOpen = true;
        Zone = TimeZoneInfo.Local;
    }

    /// <summary>The Desk screen's view model.</summary>
    public DeskViewModel Desk { get; }

    /// <summary>The Hotline every screen's view model reads through.</summary>
    public IHotline Hotline => _hotline;

    /// <summary>The Credentials screen's view model.</summary>
    public CredentialsViewModel Credentials { get; }

    /// <summary>The Sources screen's view model.</summary>
    public SourcesViewModel Sources { get; }

    /// <summary>The Usage screen's view model.</summary>
    public UsageViewModel Usage { get; }

    /// <summary>The Start a run screen's view model.</summary>
    public StartRunViewModel StartRun { get; }

    /// <summary>The Labelling screen's view model.</summary>
    public LabellingViewModel Labelling { get; }

    /// <summary>The Settings screen's view model.</summary>
    public SettingsViewModel Settings { get; }

    /// <summary>The Home versions screen's view model.</summary>
    public HomeVersionsViewModel HomeVersions { get; }

    /// <summary>The Docker screen's view model.</summary>
    public DockerViewModel Docker { get; }

    /// <summary>Settings, Updates: Board's and the service's versions and their updates.</summary>
    public UpdatesViewModel Updates { get; }

    /// <summary>The commands the service answers, for per-feature gating.</summary>
    public ServiceFeatures Features { get; }

    /// <summary>Holds high-tier controls for a second after activation, navigation and snapshot changes.</summary>
    public HTierGuard Guard { get; }

    /// <summary>The words at the right of the title bar: "Service up", "Service not reachable".</summary>
    [ObservableProperty]
    public partial string StatusWords { get; private set; }

    /// <summary>The service is up: the status words show in <c>color.live</c> (design/board.md, live states).</summary>
    [ObservableProperty]
    public partial bool IsServiceUp { get; private set; }

    /// <summary>Whether the state banner shows.</summary>
    [ObservableProperty]
    public partial bool IsBannerOpen { get; private set; }

    /// <summary>The banner's title, the state in words.</summary>
    [ObservableProperty]
    public partial string BannerTitle { get; private set; }

    /// <summary>The banner's message: the reason, as the service or the check gave it.</summary>
    [ObservableProperty]
    public partial string BannerMessage { get; private set; }

    /// <summary>The zone every time is shown in: <c>service.ping</c>'s <c>time_zone</c>.</summary>
    [ObservableProperty]
    public partial TimeZoneInfo Zone { get; private set; }

    /// <summary>Asks the service how it is and updates the title bar and the banner; when it is up, the Desk too.</summary>
    public async Task RefreshAsync(CancellationToken cancellationToken = default)
    {
        try
        {
            var reply = await _hotline.RequestAsync(Commands.ServicePing, Commands.NoArgs, cancellationToken);
            if (reply.Error is { } error)
            {
                Show("Service error", "The service refused the status request", error.Text ?? error.Message);
                return;
            }

            var ping = reply.Data.Deserialize(HotlineJson.Default.PingData)
                ?? throw new InvalidDataException("The service sent an empty status.");
            Zone = NewsFormat.Zone(ping.TimeZone);
            if (ping.State == "up")
            {
                Features.Update(ping.Commands);
                StatusWords = "Service up";
                IsServiceUp = true;
                IsBannerOpen = false;
                await Desk.RefreshAsync(cancellationToken);
                return;
            }

            var (words, title) = ping.State switch
            {
                "starting" => ("Service starting", "The service is starting"),
                "waiting_for_database" => ("Waiting for the database", "The service is waiting for the database"),
                "recovering" => ("Service recovering", "The service is recovering"),
                "stopping" => ("Service stopping", "The service is stopping"),
                _ => ("Service " + ping.State, "The service is " + ping.State),
            };
            Show(words, title, ping.Reason ?? ping.Text);
        }
        catch (Exception e) when (e is IOException or TimeoutException or InvalidDataException or JsonException or UnauthorizedAccessException)
        {
            // After Update the service, the service exits and Windows starts the new build within a minute: wait.
            if (_time.GetUtcNow() < _restartingUntil)
            {
                Show("Service restarting", "The service is restarting with its update", "Board reconnects on its own when it is back, usually within a minute.");
                return;
            }

            Show("Service not reachable", "Board cannot reach the Bureau service", e.Message);
        }
    }

    /// <inheritdoc/>
    public void Dispose()
    {
        Guard.Dispose();
        GC.SuppressFinalize(this);
    }

    private void Show(string status, string title, string message)
    {
        StatusWords = status;
        IsServiceUp = false;
        BannerTitle = title;
        BannerMessage = message;
        IsBannerOpen = true;
    }
}
