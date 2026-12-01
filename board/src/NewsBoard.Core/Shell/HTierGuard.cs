using CommunityToolkit.Mvvm.ComponentModel;

namespace NewsBoard.Core.Shell;

/// <summary>
/// The one-second hold on high-tier controls (ADR 0019 section 6.4). Approve, Request changes, Reject, Start, Cancel,
/// Pause, Save settings and the credential actions bind <c>IsEnabled</c> to <see cref="IsArmed"/>. The shell calls
/// <see cref="Disarm"/> on every window activation and navigation; a screen calls it whenever the snapshot behind
/// its controls changes. A click or key aimed at one subject then cannot land on another.
/// </summary>
public sealed partial class HTierGuard : ObservableObject, IDisposable
{
    /// <summary>How long controls stay disabled after a disarm.</summary>
    public static readonly TimeSpan Hold = TimeSpan.FromSeconds(1);

    private readonly TimeProvider _time;
    private readonly SynchronizationContext? _context;
    private ITimer? _timer;

    // Bumped by every Disarm on the UI thread. Each hold's timer carries its own number, so a hold that has already
    // fired, or whose arm is still queued on the UI thread, cannot arm the controls after a later disarm.
    private int _generation;

    /// <summary>Starts disarmed: a screen that has just appeared holds its controls for one second.</summary>
    public HTierGuard(TimeProvider time)
    {
        // Property changes must reach XAML on the UI thread that created the guard.
        _context = SynchronizationContext.Current;
        _time = time;
        Disarm();
    }

    /// <summary>Whether high-tier controls may act.</summary>
    [ObservableProperty]
    public partial bool IsArmed { get; private set; }

    /// <summary>Disables high-tier controls now and re-enables them <see cref="Hold"/> later.</summary>
    public void Disarm()
    {
        IsArmed = false;
        var generation = ++_generation;
        _timer?.Dispose();
        _timer = _time.CreateTimer(_ => Post(generation), null, Hold, Timeout.InfiniteTimeSpan);
    }

    /// <inheritdoc/>
    public void Dispose()
    {
        _timer?.Dispose();
        GC.SuppressFinalize(this);
    }

    private void Post(int generation)
    {
        if (_context is null)
        {
            Arm(generation);
        }
        else
        {
            _context.Post(_ => Arm(generation), null);
        }
    }

    private void Arm(int generation)
    {
        if (generation == _generation)
        {
            IsArmed = true;
        }
    }
}
