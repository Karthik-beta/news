using CommunityToolkit.Mvvm.ComponentModel;

namespace NewsBoard.Core.Shell;

/// <summary>
/// Which commands the running service answers, from <c>service.ping</c>'s <c>commands</c> (ADR 0019 section 7.3).
/// A feature is on only when every command it needs is listed. A service that sends no list (one built before
/// the field) answers none of the newer commands, as the contract says. Until a ping has answered, nothing is
/// known and every feature is assumed available.
/// </summary>
public sealed class ServiceFeatures : ObservableObject
{
    private HashSet<string>? _commands;

    /// <summary>Records the commands the service listed, an empty set when it sent none, and tells the screens, with an empty property name.</summary>
    public void Update(IReadOnlyList<string>? commands)
    {
        _commands = new HashSet<string>(commands ?? [], StringComparer.Ordinal);
        OnPropertyChanged(string.Empty);
    }

    /// <summary>Whether every one of <paramref name="commands"/> is available.</summary>
    public bool Has(params string[] commands) => _commands is null || commands.All(_commands.Contains);
}
