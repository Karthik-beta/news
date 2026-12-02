using System.Globalization;
using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;
using NewsBoard.Core.Hotline;

namespace NewsBoard.Core.Shell;

/// <summary>
/// One container row, as finished strings (design/board.md, Docker). Start and Stop are H tier: the page enables the
/// button with <see cref="CanAct"/>, and both the confirmation dialog and the request read this one object.
/// </summary>
public sealed class DockerRow
{
    internal DockerRow(DockerViewModel owner, DockerContainer container, DateTimeOffset now, TimeZoneInfo zone)
    {
        Owner = owner;
        Container = container.Name;
        Role = container.Role switch
        {
            "postgres" => "PostgreSQL",
            "otel" => "OpenTelemetry collector",
            "dynamodb" => "DynamoDB",
            "clickhouse" => "ClickHouse (shared)",
            _ => "Other",
        };
        State = container.State switch
        {
            "running" => "Running",
            "starting" => "Starting",
            "exited" => "Stopped",
            "missing" => "Missing",
            _ => "Unknown",
        };
        Health = container.Health switch
        {
            "healthy" => "Healthy",
            "unhealthy" => "Unhealthy",
            "starting" => "Starting",
            "none" => "No health check",
            _ => "Unknown",
        };
        IsRunning = container.State == "running";
        IsHealthy = container.Health == "healthy";
        Started = container.StartedAt is { } at ? NewsFormat.Time(DateTimeOffset.Parse(at, CultureInfo.InvariantCulture), now, zone) : "";

        Stops = container.State is "running" or "starting";
        CanChange = container.Managed && (Stops || container.State == "exited");
        Note = !container.Managed
            ? "Shared with other projects: Board shows its health only."
            : container.State == "missing"
                ? "The container does not exist, so there is nothing to start."
                : container.State == "unknown" ? "The state is unknown, so Board will not change it." : "";
        ActionLabel = Stops ? "Stop" : "Start";
        ActionName = ActionLabel + " " + Container;
        ConfirmTitle = "Stop " + Container + "?";
        ConfirmBody = "Stops the " + Container + " container. Whatever uses it loses it until it is started again.";
    }

    /// <summary>The screen's view model, for the busy flag and the guard.</summary>
    public DockerViewModel Owner { get; }

    /// <summary>The container's name, which is also the request's argument.</summary>
    public string Container { get; }

    /// <summary>What the container is for, in words.</summary>
    public string Role { get; }

    /// <summary>"Running", "Stopped", "Missing"...</summary>
    public string State { get; }

    /// <summary>"Healthy", "Unhealthy", "No health check"...</summary>
    public string Health { get; }

    /// <summary>The container is running: its state words show in <c>color.live</c> (design/board.md, live states).</summary>
    public bool IsRunning { get; }

    /// <summary>The health check passes: its words show in <c>color.live</c>.</summary>
    public bool IsHealthy { get; }

    /// <summary>When it started, or empty when it is not running.</summary>
    public string Started { get; }

    /// <summary>Why Board will not act on this row; empty when it will.</summary>
    public string Note { get; }

    /// <summary>"Stop" or "Start".</summary>
    public string ActionLabel { get; }

    /// <summary>The button's accessible name: "Stop news-otel".</summary>
    public string ActionName { get; }

    /// <summary>The dialog's question: "Stop news-otel?".</summary>
    public string ConfirmTitle { get; }

    /// <summary>One line on what stopping does.</summary>
    public string ConfirmBody { get; }

    /// <summary>Stopping needs the dialog; starting does not.</summary>
    public bool Stops { get; }

    internal bool CanChange { get; }

    /// <summary>Whether the button may act: Board manages the container, the guard is armed and no change is in flight.</summary>
    public bool CanAct(bool armed, bool busy) => armed && !busy && CanChange;

    /// <summary>Sends <c>docker.start</c> or <c>docker.stop</c> for this row's container (H tier).</summary>
    public Task ActAsync() => Owner.ChangeAsync(this);
}

/// <summary>
/// The Docker screen: each News container's state and health (<c>docker.status</c>, R tier), and start and stop for the
/// ones Board manages (<c>docker.start</c>, <c>docker.stop</c>, H tier).
/// </summary>
public sealed partial class DockerViewModel : ObservableObject
{
    private readonly IHotline _hotline;
    private readonly TimeProvider _time;
    private readonly Func<TimeZoneInfo> _zone;

    /// <summary>A screen that reads through <paramref name="hotline"/> and shows times in <paramref name="zone"/>'s zone.</summary>
    public DockerViewModel(IHotline hotline, TimeProvider time, HTierGuard guard, Func<TimeZoneInfo> zone)
    {
        _hotline = hotline;
        _time = time;
        _zone = zone;
        Guard = guard;
        Rows = [];
        EngineLine = "";
        ZoneLine = "";
        EmptyText = "";
        Answer = "";
        Refusal = "";
    }

    /// <summary>The shell's high-tier guard.</summary>
    public HTierGuard Guard { get; }

    /// <summary>One row per container, in the service's order.</summary>
    [ObservableProperty]
    public partial IReadOnlyList<DockerRow> Rows { get; private set; }

    /// <summary>Whether Docker answers, and why not when it does not.</summary>
    [ObservableProperty]
    public partial string EngineLine { get; private set; }

    /// <summary>"Times in IST", stated once.</summary>
    [ObservableProperty]
    public partial string ZoneLine { get; private set; }

    /// <summary>A sentence when there are no containers, else empty.</summary>
    [ObservableProperty]
    public partial string EmptyText { get; private set; }

    /// <summary>The service's reply to the last change.</summary>
    [ObservableProperty]
    public partial string Answer { get; private set; }

    /// <summary>A refusal or failure in words, in bold ink.</summary>
    [ObservableProperty]
    public partial string Refusal { get; private set; }

    /// <summary>True from the click of Start or Stop until the list has been read again: one change at a time.</summary>
    [ObservableProperty]
    public partial bool IsBusy { get; private set; }

    /// <summary>Clears the last answer and reads the containers.</summary>
    public Task LoadAsync(CancellationToken cancellationToken = default)
    {
        Answer = "";
        Refusal = "";
        return ReadAsync(cancellationToken);
    }

    internal async Task ChangeAsync(DockerRow row)
    {
        // Before any await: nothing else can be clicked while this goes out, and the request names the shown row.
        Guard.Disarm();
        if (IsBusy || !row.CanChange)
        {
            return;
        }

        IsBusy = true;
        Answer = "";
        Refusal = "";
        // One finally for the whole change, so an unexpected exception can't leave Start and Stop disabled.
        try
        {
            try
            {
                var args = JsonSerializer.SerializeToUtf8Bytes(new ContainerArgs(row.Container), HomeDockerJson.Default.ContainerArgs);
                var reply = await _hotline.RequestAsync(row.Stops ? "docker.stop" : "docker.start", args);
                if (reply.Error is { } error)
                {
                    Refusal = error.Text ?? error.Message;
                }
                else
                {
                    Answer = reply.Data.Deserialize(HomeDockerJson.Default.ContainerData)?.Text ?? "";
                }
            }
            catch (Exception e) when (IsServiceFailure(e))
            {
                Refusal = e.Message;
            }

            // A failed reload must not hide why the change was refused.
            var refusal = Refusal;
            await ReadAsync(CancellationToken.None);
            if (refusal.Length > 0)
            {
                Refusal = refusal;
            }
        }
        finally
        {
            IsBusy = false;
        }
    }

    private async Task ReadAsync(CancellationToken cancellationToken)
    {
        try
        {
            var reply = await _hotline.RequestAsync("docker.status", Commands.NoArgs, cancellationToken);
            if (reply.Error is { } error)
            {
                Refusal = error.Text ?? error.Message;
                return;
            }

            var data = reply.Data.Deserialize(HomeDockerJson.Default.DockerStatusData)
                ?? throw new InvalidDataException("The service sent an empty container list.");
            var zone = _zone();
            var now = _time.GetUtcNow();
            Rows = data.Containers.Select(c => new DockerRow(this, c, now, zone)).ToList();
            ZoneLine = "Times in " + NewsFormat.ZoneLabel(zone);
            EngineLine = data.Engine.Reachable ? "Docker is reachable." : "Docker is not reachable" + (data.Engine.Reason is { Length: > 0 } reason ? ": " + reason : ".");
            EmptyText = data.Engine.Reachable && Rows.Count == 0 ? "No News containers exist yet." : "";
            Guard.Disarm();
        }
        catch (Exception e) when (IsServiceFailure(e))
        {
            Refusal = e.Message;
        }
    }

    private static bool IsServiceFailure(Exception e) =>
        e is IOException or TimeoutException or InvalidDataException or JsonException or UnauthorizedAccessException or FormatException;
}
