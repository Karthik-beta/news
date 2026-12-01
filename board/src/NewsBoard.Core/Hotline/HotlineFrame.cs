using System.Buffers;
using System.Buffers.Binary;
using System.Security.Cryptography;
using System.Text.Json;

namespace NewsBoard.Core.Hotline;

/// <summary>
/// The Hotline wire format (contracts/hotline/README.md, "Wire format"): a little-endian <c>u32</c> length, then that
/// many bytes of UTF-8 JSON, at most 1 MiB. A zero or oversized length is refused before anything is read.
/// </summary>
public static class HotlineFrame
{
    /// <summary>The largest body, in bytes.</summary>
    public const int MaxLength = 1024 * 1024;

    /// <summary>The length prefix and the body.</summary>
    public static byte[] Encode(ReadOnlySpan<byte> body)
    {
        if (body.IsEmpty || body.Length > MaxLength)
        {
            throw new ArgumentOutOfRangeException(nameof(body), body.Length, "A Hotline frame holds 1 byte to 1 MiB.");
        }

        var frame = new byte[4 + body.Length];
        BinaryPrimitives.WriteUInt32LittleEndian(frame, (uint)body.Length);
        body.CopyTo(frame.AsSpan(4));
        return frame;
    }

    /// <summary>Writes one frame and flushes.</summary>
    public static async Task WriteAsync(Stream stream, ReadOnlyMemory<byte> body, CancellationToken cancellationToken)
    {
        var frame = Encode(body.Span);
        try
        {
            await stream.WriteAsync(frame, cancellationToken).ConfigureAwait(false);
            await stream.FlushAsync(cancellationToken).ConfigureAwait(false);
        }
        finally
        {
            // A credential.set frame carries a value (ADR 0019 9.4).
            CryptographicOperations.ZeroMemory(frame);
        }
    }

    /// <summary>Reads one frame's body. A closed stream is an <see cref="EndOfStreamException"/>.</summary>
    public static async Task<byte[]> ReadAsync(Stream stream, CancellationToken cancellationToken)
    {
        var head = new byte[4];
        await stream.ReadExactlyAsync(head, cancellationToken).ConfigureAwait(false);
        var length = BinaryPrimitives.ReadUInt32LittleEndian(head);
        if (length is 0 or > MaxLength)
        {
            throw new InvalidDataException("The service sent a Hotline frame of " + length.ToString(NewsFormat.Culture) + " bytes.");
        }

        var body = new byte[length];
        await stream.ReadExactlyAsync(body, cancellationToken).ConfigureAwait(false);
        return body;
    }

    /// <summary>A request body: <c>{"v":1,"id":…,"cmd":…,"args":…}</c>. <paramref name="args"/> must be a JSON object.</summary>
    public static byte[] Request(string id, string command, ReadOnlySpan<byte> args)
    {
        var trimmed = args.TrimStart(" \t\r\n"u8);
        if (trimmed.IsEmpty || trimmed[0] != (byte)'{')
        {
            throw new ArgumentException("Hotline args are a JSON object.", nameof(args));
        }

        // Room for the envelope, so the buffer never grows and leaves an unzeroed copy of the args behind.
        var buffer = new ArrayBufferWriter<byte>(args.Length + 8192);
        using (var writer = new Utf8JsonWriter(buffer))
        {
            writer.WriteStartObject();
            writer.WriteNumber("v", 1);
            writer.WriteString("id", id);
            writer.WriteString("cmd", command);
            writer.WritePropertyName("args");
            writer.WriteRawValue(args);
            writer.WriteEndObject();
        }

        var body = buffer.WrittenSpan.ToArray();
        buffer.Clear(); // zeroes the written bytes: the args may carry a credential (ADR 0019 9.4)
        return body;
    }
}
