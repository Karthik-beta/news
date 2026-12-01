using System.Text.Json.Serialization;

namespace NewsBoard.Core.Shell;

// TODO(ContractGen, ADR 0019 section 8): hand-written for the Home versions and Docker screens, beside ScreenContracts.cs;
// the generated contracts project replaces both. HomeDockerTests reads every contract fixture into these types.

/// <summary><c>docker.status</c>'s <c>engine</c>.</summary>
public sealed record DockerEngine(bool Reachable, string? Reason);

/// <summary>One container of <c>docker.status</c> (contracts/hotline/commands/docker.status.schema.json).</summary>
public sealed record DockerContainer(string Name, string Role, bool Managed, string State, string Health, string? StartedAt);

/// <summary><c>docker.status</c> output.</summary>
public sealed record DockerStatusData(DockerEngine Engine, IReadOnlyList<DockerContainer> Containers, string Text);

/// <summary><c>docker.start</c> and <c>docker.stop</c> input.</summary>
public sealed record ContainerArgs(string Container);

/// <summary><c>docker.start</c> and <c>docker.stop</c> output.</summary>
public sealed record ContainerData(string Name, string State, string Text);

/// <summary><c>home.rollback</c> input.</summary>
public sealed record RollbackArgs(int Version);

/// <summary><c>home.rollback</c> output.</summary>
public sealed record RollbackData(int Version, int LiveVersion, bool AlreadyLive, IReadOnlyList<string> Purged, string Text);

/// <summary><c>home.list</c> input.</summary>
public sealed record HomeListArgs(int Limit);

/// <summary>The run that made a curation (<c>home.list</c> item's <c>run</c>); <c>ShortId</c> is null when the run was pruned.</summary>
public sealed record HomeRun(string RunId, string? ShortId, string? Preset);

/// <summary>One curation version of <c>home.list</c> (contracts/hotline/commands/home.list.schema.json).</summary>
public sealed record HomeCuration(int Version, int DraftId, bool Live, string CreatedAt, string? PublishedAt, string? CuratorModel, HomeRun? Run);

/// <summary><c>home.list</c> output.</summary>
public sealed record HomeListData(IReadOnlyList<HomeCuration> Items, int Total, string Text);

/// <summary>Source-generated JSON for the two screens (Native AOT; no reflection).</summary>
[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower)]
[JsonSerializable(typeof(DockerStatusData))]
[JsonSerializable(typeof(ContainerArgs))]
[JsonSerializable(typeof(ContainerData))]
[JsonSerializable(typeof(RollbackArgs))]
[JsonSerializable(typeof(RollbackData))]
[JsonSerializable(typeof(HomeListArgs))]
[JsonSerializable(typeof(HomeListData))]
public sealed partial class HomeDockerJson : JsonSerializerContext;
