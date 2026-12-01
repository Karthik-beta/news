namespace NewsBoard.Desktop;

/// <summary>
/// The command line Board reads. Everything else on it is ignored: activations only navigate, and a second launch
/// passes nothing but a checked <c>newsboard://</c> link (ADR 0019 section 4).
/// </summary>
public sealed class StartOptions
{
#if FIXTURE
    private const string FixturePipePrefix = "news-hotline-test-";
#endif

    /// <summary>Render the first screen from built-in data, open no pipe, print the start-up time and exit.</summary>
    public bool SelfTest { get; private init; }

    /// <summary>The pipe to the Bureau. A constant in every configuration but Fixture.</summary>
    public string PipeName { get; private init; } = Platform.HotlinePipe.Name;

    /// <summary>Whether this run talks to a fake Bureau (Fixture configuration only).</summary>
    public bool IsFixture { get; private init; }

    /// <summary>Reads the arguments.</summary>
    public static StartOptions Parse(string[] args)
    {
        var selfTest = args.Contains("--self-test", StringComparer.Ordinal);
#if FIXTURE
        // ADR 0019 section 6.5: only news-hotline-test-* pipes, which only the fake Bureau serves.
        var at = Array.IndexOf(args, "--pipe");
        if (at >= 0 && at + 1 < args.Length)
        {
            var name = args[at + 1];
            if (!name.StartsWith(FixturePipePrefix, StringComparison.Ordinal) || name.Length == FixturePipePrefix.Length
                || !name.All(c => char.IsAsciiLetterOrDigit(c) || c == '-'))
            {
                throw new ArgumentException("--pipe takes a news-hotline-test-* name only.", nameof(args));
            }

            return new StartOptions { SelfTest = selfTest, PipeName = name, IsFixture = true };
        }
#endif
        return new StartOptions { SelfTest = selfTest };
    }
}
