using System.Globalization;
using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;
using NewsBoard.Core.Hotline;

namespace NewsBoard.Core.Shell;

/// <summary>One day's bar in the Usage chart. Its pixel positions follow the width the page gives the plot.</summary>
public sealed partial class UsageBar : ObservableObject
{
    private readonly long _counted;
    private readonly long _cap;
    private readonly long _scale;

    internal UsageBar(string day, long counted, long cap, long scale, bool highlight)
    {
        _counted = counted;
        _cap = cap;
        _scale = scale;
        Day = day;
        ValueText = NewsFormat.Whole(counted);
        IsHighlight = highlight;
        HasCap = cap > 0;
        Description = day + ": " + ValueText + " tokens counted" + (!highlight ? "" : cap > 0 ? ", at least 90% of the daily cap" : ", the most in the window");
    }

    /// <summary><c>Tue 1 Dec</c>.</summary>
    public string Day { get; }

    /// <summary>Tokens the cap counts that day: <c>2,232,000</c>.</summary>
    public string ValueText { get; }

    /// <summary>The one highlighted kind of bar: a day at or over 90% of the cap.</summary>
    public bool IsHighlight { get; }

    /// <summary>Every other bar (<c>chart.context</c>).</summary>
    public bool IsContext => !IsHighlight;

    /// <summary>Whether a cap line is drawn.</summary>
    public bool HasCap { get; }

    /// <summary>The bar as one sentence, for screen readers.</summary>
    public string Description { get; }

    /// <summary>The bar's length in epx.</summary>
    [ObservableProperty]
    public partial double BarWidth { get; private set; }

    /// <summary>Where the cap line sits, in epx from the plot's left edge.</summary>
    [ObservableProperty]
    public partial double CapX { get; private set; }

    internal void Place(double plotWidth)
    {
        BarWidth = _scale > 0 ? plotWidth * _counted / _scale : 0;
        CapX = _scale > 0 ? plotWidth * _cap / _scale : 0;
    }
}

/// <summary>One preset's line in the By preset table: finished strings. A class, not a record: the XAML compiler cannot bind init-only properties.</summary>
public sealed class UsageRow
{
    /// <summary>A row.</summary>
    public UsageRow(string name, string calls, string tokens, string cost)
    {
        Name = name;
        Calls = calls;
        Tokens = tokens;
        Cost = cost;
    }

    /// <summary>The preset id, or "No run" for calls with none.</summary>
    public string Name { get; }

    /// <summary>AI calls.</summary>
    public string Calls { get; }

    /// <summary>Tokens counted by the cap.</summary>
    public string Tokens { get; }

    /// <summary>Estimated cost in USD as recorded, never converted.</summary>
    public string Cost { get; }
}

/// <summary>
/// The Usage screen: the last 7 days of Bureau's own AI tokens against the cap, by preset, by model and by step
/// (<c>usage.history</c>, R tier).
/// </summary>
public sealed partial class UsageViewModel : ObservableObject
{
    /// <summary>The window Board asks for.</summary>
    public const int Days = 7;

    // A day at or above this share of the cap is the chart's one highlight (design/board.md R14).
    private const long NearCapPercent = 90;

    private readonly IHotline _hotline;
    private double _plotWidth;

    /// <summary>A screen that reads through <paramref name="hotline"/>.</summary>
    public UsageViewModel(IHotline hotline)
    {
        _hotline = hotline;
        Bars = [];
        Presets = [];
        Models = [];
        Steps = [];
        BreakdownNote = "";
        ZoneLine = "";
        TokensFigure = "";
        CallsFigure = "";
        CostFigure = "";
        CostNote = "";
        CapLine = "";
        ChartTitle = "";
        ChartSubtitle = "";
        ChartSource = "";
        EmptyLine = "";
        Refusal = "";
    }

    /// <summary>One bar per local day, oldest first.</summary>
    [ObservableProperty]
    public partial IReadOnlyList<UsageBar> Bars { get; private set; }

    /// <summary>The By preset table, most tokens first.</summary>
    [ObservableProperty]
    public partial IReadOnlyList<UsageRow> Presets { get; private set; }

    /// <summary>The By model table, most tokens first.</summary>
    [ObservableProperty]
    public partial IReadOnlyList<UsageRow> Models { get; private set; }

    /// <summary>The By step table, most tokens first.</summary>
    [ObservableProperty]
    public partial IReadOnlyList<UsageRow> Steps { get; private set; }

    /// <summary>Why the By model and By step tables are missing: a service from before they were added. Empty when it sent them.</summary>
    [ObservableProperty]
    public partial string BreakdownNote { get; private set; }

    /// <summary>"Days in IST".</summary>
    [ObservableProperty]
    public partial string ZoneLine { get; private set; }

    /// <summary>Tokens counted over the window.</summary>
    [ObservableProperty]
    public partial string TokensFigure { get; private set; }

    /// <summary>AI calls over the window.</summary>
    [ObservableProperty]
    public partial string CallsFigure { get; private set; }

    /// <summary>"Est. $17.60": USD as recorded, an estimate.</summary>
    [ObservableProperty]
    public partial string CostFigure { get; private set; }

    /// <summary>The service's own label for every cost, verbatim.</summary>
    [ObservableProperty]
    public partial string CostNote { get; private set; }

    /// <summary>The cap and the gate reserve in words, or that there is no cap.</summary>
    [ObservableProperty]
    public partial string CapLine { get; private set; }

    /// <summary>The chart's takeaway, counted by code.</summary>
    [ObservableProperty]
    public partial string ChartTitle { get; private set; }

    /// <summary>What is plotted, the period and the unit.</summary>
    [ObservableProperty]
    public partial string ChartSubtitle { get; private set; }

    /// <summary>The chart's source line.</summary>
    [ObservableProperty]
    public partial string ChartSource { get; private set; }

    /// <summary>A failure in words, shown in bold ink.</summary>
    [ObservableProperty]
    public partial string Refusal { get; private set; }

    /// <summary>Whether the window has any AI calls: the figures, chart and tables show only then.</summary>
    [ObservableProperty]
    public partial bool HasCalls { get; private set; }

    /// <summary>"No AI calls recorded in the last 7 days." when the window is empty; empty otherwise.</summary>
    [ObservableProperty]
    public partial string EmptyLine { get; private set; }

    /// <summary>The page reports the width of the bar area; bars are re-placed to fit.</summary>
    public void SetPlotWidth(double width)
    {
        _plotWidth = Math.Max(0, width);
        foreach (var bar in Bars)
        {
            bar.Place(_plotWidth);
        }
    }

    /// <summary>Reads the last <see cref="Days"/> days.</summary>
    public async Task LoadAsync(CancellationToken cancellationToken = default)
    {
        Refusal = "";
        try
        {
            var args = JsonSerializer.SerializeToUtf8Bytes(new UsageArgs(Days), ScreenJson.Default.UsageArgs);
            var reply = await _hotline.RequestAsync("usage.history", args, cancellationToken);
            if (reply.Error is { } error)
            {
                Refusal = error.Text ?? error.Message;
                return;
            }

            Show(reply.Data.Deserialize(ScreenJson.Default.UsageData)
                ?? throw new InvalidDataException("The service sent an empty usage reply."));
        }
        catch (Exception e) when (e is IOException or TimeoutException or InvalidDataException or JsonException or UnauthorizedAccessException or FormatException)
        {
            Refusal = e.Message;
        }
    }

    private void Show(UsageData data)
    {
        var cap = data.CapDailyTokens is > 0 ? data.CapDailyTokens.Value : 0;
        var scale = Math.Max(cap, data.Items.Select(d => d.TokensCounted).DefaultIfEmpty(0).Max());
        var near = data.Items.Count(d => cap > 0 && d.TokensCounted * 100 >= cap * NearCapPercent);

        // Without a cap the takeaway is the busiest day, which is then the one highlight (charts.md, R14).
        var peak = cap == 0 ? data.Items.OrderByDescending(d => d.TokensCounted).ThenBy(d => d.Day, StringComparer.Ordinal).FirstOrDefault() : null;
        string Label(UsageDay d) => DateOnly.ParseExact(d.Day, "yyyy-MM-dd", CultureInfo.InvariantCulture).ToString("ddd d MMM", NewsFormat.Culture);

        // The contract says oldest first, but its fixture lists the newest day first; a chart reads left to right in time.
        Bars = data.Items
            .OrderBy(d => d.Day, StringComparer.Ordinal)
            .Select(d => new UsageBar(
                Label(d),
                d.TokensCounted,
                cap,
                scale,
                cap > 0 ? d.TokensCounted * 100 >= cap * NearCapPercent : ReferenceEquals(d, peak)))
            .ToList();
        SetPlotWidth(_plotWidth);

        // Nothing to chart: one plain line instead of an empty chart and empty tables (design/board.md V5).
        HasCalls = data.Totals.Calls > 0;
        var window = NewsFormat.Whole(data.Days) + (data.Days == 1 ? " day" : " days");
        EmptyLine = HasCalls ? "" : "No AI calls recorded in the last " + window + ".";

        var days = NewsFormat.Whole(data.Items.Count);
        ChartTitle = peak is not null
            ? Label(peak) + " counted the most tokens: " + NewsFormat.Whole(peak.TokensCounted)
            : near == 0
                ? "No day used 90% of the daily token cap"
                : NewsFormat.Whole(near) + " of " + days + " days used at least 90% of the daily token cap";
        ChartSubtitle = "Tokens counted per day over the last " + window + ". Input, output and cache writes count; cache reads do not."
            + (cap > 0 ? " The line marks the daily cap of " + NewsFormat.Whole(cap) + "." : "");
        ChartSource = "Source: Bureau's AI call log";
        CapLine = (cap > 0 ? "Daily cap " + NewsFormat.Whole(cap) + " tokens" : "No daily cap is set")
            + (data.ReserveDailyTokens is { } reserve ? ", gate reserve " + NewsFormat.Whole(reserve) + " tokens" : "");

        ZoneLine = "Days in " + NewsFormat.ZoneLabel(NewsFormat.Zone(data.TimeZone));
        TokensFigure = NewsFormat.Whole(data.Totals.TokensCounted);
        CallsFigure = NewsFormat.Whole(data.Totals.Calls);
        CostFigure = "Est. $" + NewsFormat.Number((decimal)data.Totals.EstCostUsd, 2);
        CostNote = data.CostNote;
        Presets = data.ByPreset
            .OrderByDescending(p => p.TokensCounted)
            .Select(p => Row(p.Preset ?? "No run", p.Calls, p.TokensCounted, p.EstCostUsd))
            .ToList();
        Models = (data.ByModel ?? [])
            .OrderByDescending(m => m.TokensCounted)
            .Select(m => Row(m.Model, m.Calls, m.TokensCounted, m.EstCostUsd))
            .ToList();
        Steps = (data.ByStep ?? [])
            .OrderByDescending(t => t.TokensCounted)
            .Select(t => Row(t.Step, t.Calls, t.TokensCounted, t.EstCostUsd))
            .ToList();
        BreakdownNote = data.ByModel is null || data.ByStep is null ? "Tokens by model and by step are not available from this service." : "";
    }

    private static UsageRow Row(string name, long calls, long tokens, double cost) =>
        new(name, NewsFormat.Whole(calls), NewsFormat.Whole(tokens), "$" + NewsFormat.Number((decimal)cost, 2));
}
