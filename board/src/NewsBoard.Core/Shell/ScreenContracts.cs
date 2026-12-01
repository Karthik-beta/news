using System.Text.Json.Serialization;

namespace NewsBoard.Core.Shell;

// TODO(ContractGen, ADR 0019 section 8): hand-written for the Sources and Usage screens only, like PingData in
// Hotline/HotlineContracts.cs; the generated contracts project replaces both. ScreenTests reads every contract
// fixture into these types.

/// <summary><c>sources.list</c> item's <c>last_error</c>.</summary>
public sealed record SourceLastError(string At, string Class, string Message);

/// <summary>One item of <c>sources.list</c> (contracts/hotline/commands/sources.list.schema.json).</summary>
public sealed record SourceItem(
    string SourceId,
    string Name,
    string Publisher,
    int SourceTier,
    string Licence,
    string Attribution,
    bool Enabled,
    bool? EnabledSetting,
    bool NeedsKey,
    string? KeySecret,
    bool? KeySet,
    bool NeedsContact,
    bool? ContactSet,
    string Health,
    string? HealthReason,
    string? HealthSince,
    string? LastSuccessAt,
    string? LastFetchAt,
    string LastOutcome,
    SourceLastError? LastError);

/// <summary><c>sources.list</c> output.</summary>
public sealed record SourcesData(IReadOnlyList<SourceItem> Items);

/// <summary>One change of <c>standing.set</c>; every Board change here is a boolean switch.</summary>
public sealed record SettingChange(string Key, bool Value);

/// <summary><c>standing.set</c> input (no note: the contract's <c>note</c> is optional).</summary>
public sealed record StandingSetArgs(long BaseVersion, IReadOnlyList<SettingChange> Changes);

/// <summary><c>sources.probe</c> input.</summary>
public sealed record ProbeArgs(string Source);

/// <summary>The figures <c>usage.history</c> repeats for the window.</summary>
public sealed record UsageTotals(long Calls, long TokensIn, long TokensOut, long CacheRead, long TokensCounted, double EstCostUsd);

/// <summary>One preset's figures; <c>Preset</c> is null for calls with no run.</summary>
public sealed record UsagePreset(string? Preset, long Calls, long TokensIn, long TokensOut, long CacheRead, long TokensCounted, double EstCostUsd);

/// <summary>One local day of <c>usage.history</c>.</summary>
public sealed record UsageDay(
    string Day,
    long Calls,
    long TokensIn,
    long TokensOut,
    long CacheRead,
    long TokensCounted,
    double EstCostUsd,
    IReadOnlyList<UsagePreset> ByPreset);

/// <summary><c>usage.history</c> output (contracts/hotline/commands/usage.history.schema.json).</summary>
public sealed record UsageData(
    int Days,
    string TimeZone,
    string CostNote,
    long? CapDailyTokens,
    long? ReserveDailyTokens,
    IReadOnlyList<UsageDay> Items,
    UsageTotals Totals,
    IReadOnlyList<UsagePreset> ByPreset,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<UsageModel>? ByModel = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<UsageStep>? ByStep = null);

/// <summary>One model's figures over the window (added within protocol v1; absent from older services).</summary>
public sealed record UsageModel(string Model, long Calls, long TokensIn, long TokensOut, long CacheRead, long TokensCounted, double EstCostUsd);

/// <summary>One AI step's figures over the window (added within protocol v1; absent from older services).</summary>
public sealed record UsageStep(string Step, long Calls, long TokensIn, long TokensOut, long CacheRead, long TokensCounted, double EstCostUsd);

/// <summary><c>usage.history</c> input.</summary>
public sealed record UsageArgs(int Days);

/// <summary>Source-generated JSON for the two screens (Native AOT; no reflection).</summary>
[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower)]
[JsonSerializable(typeof(SourcesData))]
[JsonSerializable(typeof(UsageData))]
[JsonSerializable(typeof(UsageArgs))]
[JsonSerializable(typeof(StandingSetArgs))]
[JsonSerializable(typeof(ProbeArgs))]
public sealed partial class ScreenJson : JsonSerializerContext;
