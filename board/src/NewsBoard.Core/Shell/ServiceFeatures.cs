using CommunityToolkit.Mvvm.ComponentModel;

namespace NewsBoard.Core.Shell;

/// <summary>
/// Which commands the running service answers, from <c>service.ping</c>'s <c>commands</c> (ADR 0019 section 7.3).
/// A feature is on only when every command it needs is listed. Until a service that lists its commands has
/// answered, and for an old service that does not list them at all, every feature is assumed available.
/// </summary>
public sealed class ServiceFeatures : ObservableObject
{
    private HashSet<string>? _commands;

    /// <summary>Records the commands the service listed (null when it listed none) and tells the screens, with an empty property name.</summary>
    public void Update(IReadOnlyList<string>? commands)
    {
        _commands = commands is null ? null : new HashSet<string>(commands, StringComparer.Ordinal);
        OnPropertyChanged(string.Empty);
    }

    /// <summary>Whether every one of <paramref name="commands"/> is available.</summary>
    public bool Has(params string[] commands) => _commands is null || commands.All(_commands.Contains);
}
