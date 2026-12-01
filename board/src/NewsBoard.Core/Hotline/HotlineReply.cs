using System.Text.Json;

namespace NewsBoard.Core.Hotline;

/// <summary>An error envelope (contracts/cli/envelope.schema.json). <see cref="Text"/> is code-rendered and shown verbatim.</summary>
public sealed record HotlineError(string Code, string Message, bool Retryable, string? Text, JsonElement? Details);

/// <summary>
/// One reply. <see cref="Body"/> keeps the received bytes, so a gate's subject is canonicalised from exactly what
/// was received: <see cref="CanonicalJson"/> parses it and writes it again by serde_json's rules (ADR 0019 section 8).
/// </summary>
public sealed class HotlineReply
{
    private HotlineReply(ReadOnlyMemory<byte> body, JsonElement data, HotlineError? error)
    {
        Body = body;
        Data = data;
        Error = error;
    }

    /// <summary>The frame body as received.</summary>
    public ReadOnlyMemory<byte> Body { get; }

    /// <summary>The envelope's <c>data</c>; <see cref="JsonValueKind.Undefined"/> on an error.</summary>
    public JsonElement Data { get; }

    /// <summary>The error, or null when the envelope is <c>ok</c>.</summary>
    public HotlineError? Error { get; }

    /// <summary>Whether the envelope is <c>ok</c>.</summary>
    public bool Ok => Error is null;

    /// <summary>Reads a reply body and checks it answers request <paramref name="id"/> in protocol 1.</summary>
    public static HotlineReply Parse(ReadOnlyMemory<byte> body, string id)
    {
        try
        {
            using var document = JsonDocument.Parse(body);
            var root = document.RootElement;
            if (root.GetProperty("v").GetInt32() != 1)
            {
                throw new InvalidDataException("The service answered in another Hotline protocol version.");
            }

            if (root.GetProperty("id").GetString() != id)
            {
                throw new InvalidDataException("The service answered another request.");
            }

            var envelope = root.GetProperty("envelope");
            if (envelope.GetProperty("ok").GetBoolean())
            {
                return new HotlineReply(body, envelope.GetProperty("data").Clone(), null);
            }

            var error = envelope.GetProperty("error");
            return new HotlineReply(body, default, new HotlineError(
                error.GetProperty("code").GetString() ?? "",
                error.GetProperty("message").GetString() ?? "",
                error.GetProperty("retryable").GetBoolean(),
                error.TryGetProperty("text", out var text) ? text.GetString() : null,
                error.TryGetProperty("details", out var details) ? details.Clone() : null));
        }
        catch (Exception e) when (e is JsonException or KeyNotFoundException or InvalidOperationException or FormatException)
        {
            throw new InvalidDataException("The service sent a reply Board cannot read: " + e.Message, e);
        }
    }
}
