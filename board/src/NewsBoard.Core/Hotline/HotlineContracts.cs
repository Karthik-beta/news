using System.Text.Json.Serialization;

namespace NewsBoard.Core.Hotline;

// TODO(ContractGen, ADR 0019 section 8): these hand-written types cover only the commands the shell uses. They are
// replaced by a generated contracts project, generated from the frozen contracts/hotline/ (#147) by board/tools/ContractGen;
// screens should not add more here. Until then HotlineTests checks PingData against the service.ping fixture.

/// <summary><c>service.ping</c> output (contracts/hotline/commands/service.ping.schema.json).</summary>
public sealed record PingData(
    string Service,
    string State,
    string? Reason,
    string Version,
    string Build,
    int Protocol,
    long Pid,
    string StartedAt,
    long? SettingsVersion,
    string TimeZone,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<string>? Commands,
    string Text);

/// <summary>Command names the shell sends.</summary>
public static class Commands
{
    /// <summary><c>service.ping</c>, R tier, answered in every service state.</summary>
    public const string ServicePing = "service.ping";

    /// <summary>The args of a command that takes none.</summary>
    public static ReadOnlyMemory<byte> NoArgs { get; } = "{}"u8.ToArray();
}

/// <summary>Source-generated JSON for the contract types (Native AOT; no reflection).</summary>
[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower)]
[JsonSerializable(typeof(PingData))]
public sealed partial class HotlineJson : JsonSerializerContext;
