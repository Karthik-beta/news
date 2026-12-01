using System.Text.Json;
using System.Text.Json.Serialization;

namespace NewsBoard.Core.Shell;

// TODO(ContractGen, ADR 0019 section 8): hand-written for the Start a run and Labelling screens, like ScreenContracts.cs;
// the generated contracts project replaces them. StartLabellingTests reads the contract fixtures into these types.

/// <summary>One argument a preset declares (common.schema.json <c>argDecl</c>).</summary>
public sealed record ArgDecl(
    string Name,
    string Type,
    bool Required,
    [property: JsonPropertyName("default")] JsonElement DefaultValue,
    string Doc,
    IReadOnlyList<string>? Choices,
    long? Min,
    long? Max);

/// <summary>One step of a preset's declaration.</summary>
public sealed record PresetStepDecl(int Seq, string Id, string Title, string Kind, string? Gate);

/// <summary>One preset (common.schema.json <c>presetDecl</c>).</summary>
public sealed record PresetDecl(
    string Id,
    string Name,
    bool Heavy,
    IReadOnlyList<string> Writes,
    bool Publishes,
    IReadOnlyList<string> Gates,
    IReadOnlyList<ArgDecl> Args,
    IReadOnlyList<PresetStepDecl> Steps,
    string Reference);

/// <summary><c>run.presets</c> output.</summary>
public sealed record PresetsData(IReadOnlyList<PresetDecl> Items);

/// <summary>One item of <c>eval.items</c>: a judge item has <c>text</c> and <c>facts</c>, a pair item <c>a</c> and <c>b</c>.</summary>
public sealed record EvalItem(string Item, string? Text, IReadOnlyList<string>? Facts, JsonElement? A, JsonElement? B);

/// <summary>One judge's rubric question and progress.</summary>
public sealed record EvalJudge(string Id, string Name, string Question, int Labelled, int Waiting, int Target);

/// <summary>The story-pair label set's progress.</summary>
public sealed record EvalProgress(int Labelled, int Waiting, int Target);

/// <summary><c>eval.items</c> output (contracts/hotline/commands/eval.items.schema.json).</summary>
public sealed record EvalItemsData(
    string Kind,
    string? Judge,
    IReadOnlyList<EvalItem> Items,
    IReadOnlyList<EvalJudge> Judges,
    EvalProgress Pairs,
    string Text);

/// <summary><c>eval.label</c> output.</summary>
public sealed record EvalLabelData(string Kind, string Item, int Labelled, int Target, string Text);

/// <summary>Source-generated JSON for the two screens (Native AOT; no reflection).</summary>
[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower)]
[JsonSerializable(typeof(PresetsData))]
[JsonSerializable(typeof(EvalItemsData))]
[JsonSerializable(typeof(EvalLabelData))]
public sealed partial class StartLabellingJson : JsonSerializerContext;
