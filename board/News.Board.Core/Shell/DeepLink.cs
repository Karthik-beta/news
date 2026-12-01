using System.Diagnostics.CodeAnalysis;
using System.Text.RegularExpressions;

namespace News.Board.Core.Shell;

/// <summary>
/// A <c>newsboard:</c> link (ADR 0019 section 4). Only three shapes are accepted, with ids matched against the
/// contract patterns; anything else is ignored. A link only navigates: it never starts, approves, cancels or changes
/// anything, because any program or web page can send one.
/// </summary>
/// <param name="Screen">Where to go.</param>
/// <param name="Run">The run to select (<c>run/</c> and <c>gate/</c> links).</param>
/// <param name="Gate">The gate to select (<c>gate/</c> links).</param>
public sealed partial record DeepLink(Screen Screen, string? Run, string? Gate)
{
    private const string Scheme = "newsboard://";

    /// <summary>
    /// Parses <c>newsboard://run/&lt;run&gt;</c>, <c>newsboard://gate/&lt;run&gt;/&lt;gate&gt;</c> or
    /// <c>newsboard://screen/&lt;name&gt;</c>. No query, fragment, percent-encoding or extra segment.
    /// </summary>
    public static bool TryParse(string? text, [NotNullWhen(true)] out DeepLink? link)
    {
        link = null;
        if (text is null || text.Length > 256 || !text.StartsWith(Scheme, StringComparison.OrdinalIgnoreCase))
        {
            return false;
        }

        var parts = text[Scheme.Length..].TrimEnd('/').Split('/');
        switch (parts)
        {
            case ["run", var run] when RunPattern().IsMatch(run):
                link = new DeepLink(Screen.Runs, run, null);
                break;
            case ["gate", var run, var gate] when RunPattern().IsMatch(run) && GatePattern().IsMatch(gate):
                link = new DeepLink(Screen.Desk, run, gate);
                break;
            case ["screen", var slug]:
                var screen = Screens.All.FirstOrDefault(s => s.Slug == slug);
                link = screen is null ? null : new DeepLink(screen.Screen, null, null);
                break;
            default:
                break;
        }

        return link is not null;
    }

    // contracts/hotline/common.schema.json: runRef (uuid or shortId) and gateName.
    [GeneratedRegex(@"^(?:[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}|r_[a-z0-9]{4,16})\z", RegexOptions.CultureInvariant)]
    private static partial Regex RunPattern();

    [GeneratedRegex(@"^[a-z]+(?::[A-Za-z0-9_.-]{1,64})?\z", RegexOptions.CultureInvariant)]
    private static partial Regex GatePattern();
}
