using System.Text.Json;
using System.Text.Json.Serialization;

namespace NewsBoard.Core.Shell;

// TODO(ContractGen, ADR 0019 section 8): hand-written for the Settings screen only, like ScreenContracts.cs; the
// generated contracts project replaces both. SettingsTests reads the contract fixtures into these types.

/// <summary>One item of <c>standing.get</c> (contracts/hotline/commands/standing.get.schema.json).</summary>
public sealed record StandingItem(
    string Key,
    JsonElement Value,
    JsonElement Default,
    bool IsSet,
    string Type,
    string Doc,
    IReadOnlyList<string>? Choices,
    long? Min,
    long? Max);

/// <summary><c>standing.get</c> output: every registered key at one version.</summary>
public sealed record StandingData(long Version, string CreatedAt, IReadOnlyList<StandingItem> Items);

/// <summary>One line of <c>service.log</c> (common.schema.json logLine).</summary>
public sealed record LogLine(long Seq, string At, string Level, string Target, string Message, string? RunId);

/// <summary><c>service.log</c> output.</summary>
public sealed record ServiceLogData(IReadOnlyList<LogLine> Items, long LastSeq);

/// <summary>Source-generated JSON for the Settings screen (Native AOT; no reflection).</summary>
[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower)]
[JsonSerializable(typeof(StandingData))]
[JsonSerializable(typeof(ServiceLogData))]
public sealed partial class SettingsJson : JsonSerializerContext;
