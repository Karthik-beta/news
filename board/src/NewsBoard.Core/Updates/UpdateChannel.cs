using System.Globalization;
using System.Text.Json;
using System.Xml;
using System.Xml.Linq;

namespace NewsBoard.Core.Updates;

/// <summary>Board's package as board-channel's App Installer file names it.</summary>
/// <param name="Version">The package version, <c>1.0.&lt;n&gt;.0</c>.</param>
/// <param name="Tag">Its release, <c>board-v1.0.&lt;n&gt;.0</c>.</param>
/// <param name="Msix">The package's file name.</param>
/// <param name="MsixUri">Where the release serves it.</param>
public sealed record BoardRelease(Version Version, string Tag, string Msix, Uri MsixUri);

/// <summary>The newest <c>news.exe</c> on bureau-channel (<c>bureau.json</c>, written by release-exe.yml).</summary>
/// <param name="Commit">The main commit it was built from, 40 hex digits.</param>
/// <param name="Sha256">Its SHA-256, 64 hex digits.</param>
/// <param name="BuiltAt">When CI published it, if the manifest says.</param>
public sealed record ServiceRelease(string Commit, string Sha256, DateTimeOffset? BuiltAt);

/// <summary>
/// Where updates come from and the checks <c>scripts/update-bureau.ps1</c> makes, as pure functions (ADR 0019 section
/// 10, amended 2 Dec 2026). Every refusal is an <see cref="InvalidDataException"/> whose message says why in words.
/// </summary>
public static class UpdateChannel
{
    /// <summary>The repository every release comes from.</summary>
    public const string Repo = "Karthik-beta/news";

    /// <summary>The Board's package family (ADR 0019 section 4).</summary>
    public const string BoardFamily = "News.Board_zm4e8vt6d8a7c";

    /// <summary>The workflow that builds <c>news.exe</c>.</summary>
    public const string ServiceWorkflow = "release-exe.yml";

    /// <summary>The workflow that builds and signs Board.</summary>
    public const string BoardWorkflow = "board-release.yml";

    private const string AppInstallerNamespace = "http://schemas.microsoft.com/appx/appinstaller/2021";

    /// <summary>Release downloads of the repository; public, so no sign-in is needed.</summary>
    public static Uri Downloads { get; } = new("https://github.com/" + Repo + "/releases/download/");

    /// <summary>board-channel's App Installer file.</summary>
    public static Uri BoardChannel { get; } = new(Downloads, "board-channel/NewsBoard.appinstaller");

    /// <summary>bureau-channel's manifest.</summary>
    public static Uri BureauManifest { get; } = new(Downloads, "bureau-channel/bureau.json");

    /// <summary>bureau-channel's <c>news.exe</c>.</summary>
    public static Uri BureauExe { get; } = new(Downloads, "bureau-channel/news.exe");

    /// <summary>The attestation bundle of bureau-channel's <c>news.exe</c>.</summary>
    public static Uri BureauBundle { get; } = new(Downloads, "bureau-channel/news.exe.intoto.jsonl");

    /// <summary>
    /// The package board-channel's App Installer file names. It must be this repository's board-v&lt;version&gt; release
    /// asset, follow board-channel for updates, add no other package and never force a downgrade.
    /// </summary>
    public static BoardRelease ParseAppInstaller(string xml)
    {
        XElement root;
        try
        {
            var settings = new XmlReaderSettings { DtdProcessing = DtdProcessing.Prohibit, XmlResolver = null };
            using var source = new StringReader(xml);
            using var reader = XmlReader.Create(source, settings);
            root = XDocument.Load(reader).Root ?? throw Refuse("is empty");
        }
        catch (XmlException e)
        {
            throw Refuse("is not XML (" + e.Message + ")");
        }

        XNamespace ns = AppInstallerNamespace;
        if (root.Name != ns + "AppInstaller")
        {
            throw Refuse("is not an App Installer file");
        }

        if ((string?)root.Attribute("Uri") != new Uri(Downloads, "board-channel/NewsBoard.appinstaller").AbsoluteUri)
        {
            throw Refuse("updates from " + (string?)root.Attribute("Uri"));
        }

        var children = root.Elements().ToList();
        if (children.Any(c => c.Name != ns + "MainPackage" && c.Name != ns + "UpdateSettings")
            || children.Count(c => c.Name == ns + "MainPackage") != 1)
        {
            throw Refuse("is not one main package and its update settings");
        }

        var force = root.Element(ns + "UpdateSettings")?.Element(ns + "ForceUpdateFromAnyVersion")?.Value.Trim();
        if (force == "true")
        {
            throw Refuse("forces a downgrade");
        }

        var main = root.Element(ns + "MainPackage")!;
        var text = (string?)main.Attribute("Version") ?? "";
        if (BoardVersion(text) is not { } version)
        {
            throw Refuse("names version '" + text + "'");
        }

        if ((string?)main.Attribute("Name") != "News.Board" || (string?)main.Attribute("Publisher") != "CN=News Board Signing"
            || (string?)main.Attribute("ProcessorArchitecture") != "x64")
        {
            throw Refuse("names " + (string?)main.Attribute("Name") + " by " + (string?)main.Attribute("Publisher") + " for "
                + (string?)main.Attribute("ProcessorArchitecture"));
        }

        var tag = "board-v" + text;
        var msix = "NewsBoard_" + text + "_x64.msix";
        var uri = new Uri(Downloads, tag + "/" + msix);
        if ((string?)main.Attribute("Uri") != uri.AbsoluteUri)
        {
            throw Refuse("downloads from " + (string?)main.Attribute("Uri"));
        }

        return new BoardRelease(version, tag, msix, uri);

        static InvalidDataException Refuse(string why) => new("Refused: board-channel's NewsBoard.appinstaller " + why + ".");
    }

    /// <summary>bureau-channel's <c>bureau.json</c>: <c>{"commit", "sha256", "built_at"}</c>.</summary>
    public static ServiceRelease ParseBureau(ReadOnlySpan<byte> json)
    {
        try
        {
            var reader = new Utf8JsonReader(json);
            using var document = JsonDocument.ParseValue(ref reader);
            var root = document.RootElement;
            var commit = root.GetProperty("commit").GetString() ?? "";
            var sha = root.GetProperty("sha256").GetString() ?? "";
            if (!IsHex(commit, 40) || !IsHex(sha, 64))
            {
                throw new InvalidDataException("Refused: bureau-channel's bureau.json does not name a commit and a SHA-256.");
            }

            DateTimeOffset? builtAt = root.TryGetProperty("built_at", out var at) && at.ValueKind == JsonValueKind.String
                && DateTimeOffset.TryParse(at.GetString(), CultureInfo.InvariantCulture, DateTimeStyles.AssumeUniversal, out var parsed)
                ? parsed
                : null;
            return new ServiceRelease(commit, sha, builtAt);
        }
        catch (Exception e) when (e is JsonException or KeyNotFoundException or InvalidOperationException)
        {
            throw new InvalidDataException("Refused: bureau-channel's bureau.json cannot be read (" + e.Message + ").", e);
        }
    }

    /// <summary>
    /// The signer pins in the service's <c>board-trust.json</c> (written by <c>news service trust-board</c>): the
    /// Board family and one or two lower- or upper-case SHA-256 hex strings.
    /// </summary>
    public static IReadOnlyList<string> ParsePins(string json)
    {
        const string Where = "the Board signing pin board-trust.json";
        try
        {
            using var document = JsonDocument.Parse(json);
            var root = document.RootElement;
            var family = root.GetProperty("family").GetString();
            if (family != BoardFamily)
            {
                throw new InvalidDataException("Refused: " + Where + " is for '" + family + "', not " + BoardFamily + ".");
            }

            var signers = root.GetProperty("signers_sha256").EnumerateArray().Select(s => s.ValueKind == JsonValueKind.String ? s.GetString() ?? "" : "").ToList();
            if (signers.Count == 0 || !signers.All(s => IsHex(s, 64)))
            {
                throw new InvalidDataException("Refused: " + Where + " has no valid signer list.");
            }

            return signers;
        }
        catch (Exception e) when (e is JsonException or KeyNotFoundException or InvalidOperationException)
        {
            throw new InvalidDataException("Refused: cannot read " + Where + " (" + e.Message + ").", e);
        }
    }

    /// <summary>The newest <c>board-v1.0.&lt;n&gt;.0</c> tag in <c>gh release list --json tagName</c>'s output, or null.</summary>
    public static string? LatestBoardTag(string json)
    {
        using var document = JsonDocument.Parse(json);
        return document.RootElement.EnumerateArray()
            .Select(r => r.TryGetProperty("tagName", out var t) ? t.GetString() ?? "" : "")
            .Where(t => t.StartsWith("board-v", StringComparison.Ordinal) && BoardVersion(t["board-v".Length..]) is not null)
            .OrderByDescending(t => BoardVersion(t["board-v".Length..]))
            .FirstOrDefault();
    }

    /// <summary>A Board package version, <c>1.0.&lt;1 to 5 digits&gt;.0</c>, or null.</summary>
    public static Version? BoardVersion(string text)
    {
        var parts = text.Split('.');
        return parts.Length == 4 && parts[0] == "1" && parts[1] == "0" && parts[3] == "0"
            && parts[2].Length is >= 1 and <= 5 && parts[2].All(char.IsAsciiDigit)
            ? new Version(1, 0, int.Parse(parts[2], CultureInfo.InvariantCulture), 0)
            : null;
    }

    /// <summary>
    /// The commit in <c>service.ping</c>'s <c>build</c> (<c>0.1.0+&lt;sha&gt;</c>, from <c>NEWS_BUILD_COMMIT</c> at
    /// build time), 7 to 40 hex digits; null for a build without one (<c>+dev</c>).
    /// </summary>
    public static string? CommitOf(string build)
    {
        var plus = build.LastIndexOf('+', StringComparison.Ordinal);
        var commit = plus < 0 ? "" : build[(plus + 1)..];
        return commit.Length is >= 7 and <= 40 && commit.All(char.IsAsciiHexDigit) ? commit : null;
    }

    /// <summary>Whether the installed service's commit (possibly abbreviated) is the channel's.</summary>
    public static bool IsCurrent(string? installed, string channel) =>
        installed is not null && channel.StartsWith(installed, StringComparison.OrdinalIgnoreCase);

    /// <summary>Whether two SHA-256 hex strings are the same hash, whatever their case and surrounding space.</summary>
    public static bool SameHash(string? a, string? b) =>
        a is not null && b is not null && IsHex(a.Trim(), 64) && string.Equals(a.Trim(), b.Trim(), StringComparison.OrdinalIgnoreCase);

    /// <summary>
    /// <c>gh</c>'s arguments for the script's provenance policy: built by <paramref name="workflow"/> of this
    /// repository from refs/heads/main at <paramref name="commit"/>, on a GitHub-hosted runner.
    /// </summary>
    public static IReadOnlyList<string> AttestationArgs(string file, string bundle, string workflow, string commit) =>
    [
        "attestation", "verify", file, "--bundle", bundle, "--repo", Repo,
        "--signer-workflow", Repo + "/.github/workflows/" + workflow,
        "--source-ref", "refs/heads/main", "--source-digest", commit, "--deny-self-hosted-runners",
    ];

    /// <summary>
    /// Why the package's signature is refused, or null: it must be signed, by a key the service pinned, and Windows
    /// must call the signature valid.
    /// </summary>
    public static string? SignerRefusal(PackageSignature signature, IReadOnlyList<string> pins)
    {
        if (signature.LeafSha256 is not { Length: > 0 } leaf)
        {
            return "Refused: the package is not signed.";
        }

        if (!pins.Any(p => string.Equals(p, leaf, StringComparison.OrdinalIgnoreCase)))
        {
            return "Refused: the package is signed by " + leaf + ", which the service has not pinned (" + string.Join(", ", pins) + ").";
        }

        return signature.IsValid ? null : "Refused: Windows reports the package's signature as " + signature.Status + ".";
    }

    /// <summary>Whether <paramref name="text"/> is exactly <paramref name="length"/> hex digits.</summary>
    public static bool IsHex(string text, int length) => text.Length == length && text.All(char.IsAsciiHexDigit);
}
