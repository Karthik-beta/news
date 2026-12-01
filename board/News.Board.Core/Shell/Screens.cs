namespace News.Board.Core.Shell;

/// <summary>Board's ten screens (design/board.md, "Information architecture").</summary>
public enum Screen
{
    /// <summary>What needs Karthik, what is running, what is next. The default screen.</summary>
    Desk,

    /// <summary>Every run, newest first.</summary>
    Runs,

    /// <summary>Each preset and its form.</summary>
    StartRun,

    /// <summary>Each source's health.</summary>
    Sources,

    /// <summary>The last seven days of tokens.</summary>
    Usage,

    /// <summary>Judge items and story pairs.</summary>
    Labelling,

    /// <summary>Curations of the home page.</summary>
    HomeVersions,

    /// <summary>Each credential's state.</summary>
    Credentials,

    /// <summary>Containers.</summary>
    Docker,

    /// <summary>Appearance, schedules, service, log.</summary>
    Settings,
}

/// <summary>How a screen is named in the pane and in <c>newsboard://screen/</c> links.</summary>
/// <param name="Screen">The screen.</param>
/// <param name="Title">The words in the navigation pane and the screen heading.</param>
/// <param name="Slug">Its name in a <c>newsboard://screen/&lt;slug&gt;</c> link.</param>
/// <param name="Upkeep">In the upkeep group at the foot of the pane.</param>
public sealed record ScreenInfo(Screen Screen, string Title, string Slug, bool Upkeep);

/// <summary>The one list of screens, in pane order. The pane, deep links and keyboard shortcuts all read it.</summary>
public static class Screens
{
    /// <summary>Daily group first, then upkeep.</summary>
    public static IReadOnlyList<ScreenInfo> All { get; } =
    [
        new(Screen.Desk, "Desk", "desk", false),
        new(Screen.Runs, "Runs", "runs", false),
        new(Screen.StartRun, "Start a run", "start", false),
        new(Screen.Sources, "Sources", "sources", false),
        new(Screen.Usage, "Usage", "usage", false),
        new(Screen.Labelling, "Labelling", "labelling", false),
        new(Screen.HomeVersions, "Home versions", "home", true),
        new(Screen.Credentials, "Credentials", "credentials", true),
        new(Screen.Docker, "Docker", "docker", true),
        new(Screen.Settings, "Settings", "settings", true),
    ];

    /// <summary>The entry for <paramref name="screen"/>.</summary>
    public static ScreenInfo Of(Screen screen) => All[(int)screen];
}
