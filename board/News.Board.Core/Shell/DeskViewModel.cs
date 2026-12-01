using CommunityToolkit.Mvvm.ComponentModel;
using News.Board.Core.Hotline;

namespace News.Board.Core.Shell;

/// <summary>
/// The Desk as far as the shell goes: the heading's date line and the service's own status text. The inbox, the
/// time strip and the spend band arrive with the Desk screen.
/// </summary>
public sealed partial class DeskViewModel : ObservableObject
{
    /// <summary>An empty Desk until the first status reply.</summary>
    public DeskViewModel()
    {
        DateLine = "";
        ServiceText = "";
    }

    /// <summary><c>Tuesday 1 December 2026, 08:40 IST</c>, in the service's zone.</summary>
    [ObservableProperty]
    public partial string DateLine { get; private set; }

    /// <summary><c>service.ping</c>'s code-rendered <c>text</c>, shown verbatim.</summary>
    [ObservableProperty]
    public partial string ServiceText { get; private set; }

    /// <summary>Takes a new status reply.</summary>
    public void Update(PingData ping, DateTimeOffset now, TimeZoneInfo zone)
    {
        DateLine = NewsFormat.DateLine(now, zone);
        ServiceText = ping.Text;
    }
}
