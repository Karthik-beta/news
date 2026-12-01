using System.Security.Cryptography;

namespace News.Board.Core;

/// <summary>
/// The approval hashes Board sends back with an answer (ADR 0019 section 8; contracts/cli/golden/README.md):
/// <c>gate_sha</c> over <c>{"preview": P, "summary": S}</c> and <c>form_sha</c> over the form. Lower-case hex SHA-256
/// of the canonical bytes. A subject with a duplicate key, a lone surrogate or invalid UTF-8 is refused, never
/// hashed: the gate says it cannot be approved.
/// </summary>
public static class GateHash
{
    /// <summary>
    /// <c>gate_sha</c> of a gate's <c>summary</c> and <c>preview</c> exactly as the reply carried them (raw UTF-8 JSON).
    /// A missing preview and a JSON <c>null</c> one are the same.
    /// </summary>
    public static bool TryGateSha(ReadOnlyMemory<byte> summary, ReadOnlyMemory<byte>? preview, out string sha, out string? error)
    {
        sha = TryGateBytes(summary, preview, out var bytes, out error) ? Hex(bytes) : "";
        return error is null;
    }

    /// <summary><c>form_sha</c> of a form exactly as the reply carried it (raw UTF-8 JSON).</summary>
    public static bool TryFormSha(ReadOnlyMemory<byte> form, out string sha, out string? error)
    {
        sha = CanonicalJson.TryWrite(form, refuseDuplicateKeys: true, out var bytes, out error) ? Hex(bytes) : "";
        return error is null;
    }

    /// <summary>Lower-case hex SHA-256.</summary>
    public static string Hex(ReadOnlySpan<byte> bytes) => Convert.ToHexStringLower(SHA256.HashData(bytes));

    /// <summary>The canonical bytes <see cref="TryGateSha"/> hashes.</summary>
    internal static bool TryGateBytes(ReadOnlyMemory<byte> summary, ReadOnlyMemory<byte>? preview, out byte[] bytes, out string? error)
    {
        bytes = [];
        var previewBytes = "null"u8.ToArray();
        if (preview is { } p && !CanonicalJson.TryWrite(p, refuseDuplicateKeys: true, out previewBytes, out error))
        {
            return false;
        }

        if (!CanonicalJson.TryWrite(summary, refuseDuplicateKeys: true, out var summaryBytes, out error))
        {
            return false;
        }

        // The two keys are already in byte order: "preview" < "summary".
        bytes = [.. "{\"preview\":"u8, .. previewBytes, .. ",\"summary\":"u8, .. summaryBytes, .. "}"u8];
        return true;
    }
}
