using System.Buffers;
using System.Globalization;
using System.Text;
using System.Text.Json;

namespace News.Board.Core;

/// <summary>
/// The bytes the approval hashes cover: JSON written exactly as Rust's <c>serde_json::to_vec</c> writes a
/// <c>serde_json::Value</c> (contracts/cli/golden/README.md, "Canonical form, byte for byte"). The tree is parsed
/// and written again by these rules; the received text is never hashed as it came.
/// </summary>
public static class CanonicalJson
{
    private static readonly UTF8Encoding StrictUtf8 = new(encoderShouldEmitUTF8Identifier: false, throwOnInvalidBytes: true);

    // serde_json's recursion limit.
    private static readonly JsonDocumentOptions Options = new() { MaxDepth = 128 };

    /// <summary>
    /// Writes the canonical bytes of <paramref name="json"/>, or says why it cannot: invalid UTF-8 or JSON, a lone
    /// surrogate, a number out of range, or (when <paramref name="refuseDuplicateKeys"/>) a key given twice. Without
    /// that flag a repeated key keeps its last value, as serde_json does.
    /// </summary>
    public static bool TryWrite(ReadOnlyMemory<byte> json, bool refuseDuplicateKeys, out byte[] canonical, out string? error)
    {
        canonical = [];
        try
        {
            using var document = JsonDocument.Parse(json, Options);
            var output = new ArrayBufferWriter<byte>(json.Length + 16);
            error = Write(document.RootElement, output, refuseDuplicateKeys);
            if (error is null)
            {
                canonical = output.WrittenSpan.ToArray();
            }
        }
        catch (JsonException e)
        {
            error = "not valid JSON: " + e.Message;
        }
        catch (InvalidOperationException e)
        {
            // System.Text.Json reports an escaped lone surrogate when the string is read.
            error = "not valid text: " + e.Message;
        }
        catch (ArgumentException e)
        {
            // The strict encoder: a lone surrogate cannot become UTF-8.
            error = "not valid text: " + e.Message;
        }

        return error is null;
    }

    private static string? Write(JsonElement value, ArrayBufferWriter<byte> output, bool refuseDuplicateKeys)
    {
        switch (value.ValueKind)
        {
            case JsonValueKind.Object:
                return WriteObject(value, output, refuseDuplicateKeys);
            case JsonValueKind.Array:
                output.Write("["u8);
                var first = true;
                foreach (var item in value.EnumerateArray())
                {
                    if (!first)
                    {
                        output.Write(","u8);
                    }

                    first = false;
                    if (Write(item, output, refuseDuplicateKeys) is { } error)
                    {
                        return error;
                    }
                }

                output.Write("]"u8);
                return null;
            case JsonValueKind.String:
                WriteString(StrictUtf8.GetBytes(value.GetString()!), output);
                return null;
            case JsonValueKind.Number:
                return WriteNumber(value.GetRawText(), output);
            case JsonValueKind.True:
                output.Write("true"u8);
                return null;
            case JsonValueKind.False:
                output.Write("false"u8);
                return null;
            default:
                output.Write("null"u8);
                return null;
        }
    }

    private static string? WriteObject(JsonElement value, ArrayBufferWriter<byte> output, bool refuseDuplicateKeys)
    {
        var members = new List<(byte[] Key, JsonElement Value)>();
        foreach (var property in value.EnumerateObject())
        {
            var key = StrictUtf8.GetBytes(property.Name);
            var at = members.FindIndex(m => m.Key.AsSpan().SequenceEqual(key));
            if (at < 0)
            {
                members.Add((key, property.Value));
            }
            else if (refuseDuplicateKeys)
            {
                return "the key \"" + property.Name + "\" appears twice";
            }
            else
            {
                members[at] = (key, property.Value);
            }
        }

        // UTF-8 byte order, which is code point order (not UTF-16 order).
        members.Sort((a, b) => a.Key.AsSpan().SequenceCompareTo(b.Key));
        output.Write("{"u8);
        for (var i = 0; i < members.Count; i++)
        {
            if (i > 0)
            {
                output.Write(","u8);
            }

            WriteString(members[i].Key, output);
            output.Write(":"u8);
            if (Write(members[i].Value, output, refuseDuplicateKeys) is { } error)
            {
                return error;
            }
        }

        output.Write("}"u8);
        return null;
    }

    private static void WriteString(ReadOnlySpan<byte> utf8, ArrayBufferWriter<byte> output)
    {
        output.Write("\""u8);
        foreach (var b in utf8)
        {
            switch (b)
            {
                case (byte)'"': output.Write("\\\""u8); break;
                case (byte)'\\': output.Write("\\\\"u8); break;
                case 0x08: output.Write("\\b"u8); break;
                case 0x0C: output.Write("\\f"u8); break;
                case 0x0A: output.Write("\\n"u8); break;
                case 0x0D: output.Write("\\r"u8); break;
                case 0x09: output.Write("\\t"u8); break;
                case < 0x20:
                    output.Write("\\u00"u8);
                    WriteByte(Hex(b >> 4), output);
                    WriteByte(Hex(b & 0xF), output);
                    break;
                default:
                    // Multi-byte UTF-8 sequences are all at or above 0x80, so they pass through whole.
                    WriteByte(b, output);
                    break;
            }
        }

        output.Write("\""u8);
    }

    private static byte Hex(int nibble) => (byte)(nibble < 10 ? '0' + nibble : 'a' + nibble - 10);

    private static void WriteByte(byte value, ArrayBufferWriter<byte> output)
    {
        output.GetSpan(1)[0] = value;
        output.Advance(1);
    }

    private static string? WriteNumber(string raw, ArrayBufferWriter<byte> output)
    {
        // A written integer in i64..u64 stays an integer; "-0" is the double negative zero.
        if (raw.AsSpan().IndexOfAny('.', 'e', 'E') < 0 && raw != "-0")
        {
            if (raw[0] == '-' && long.TryParse(raw, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out var signed))
            {
                WriteAscii(signed.ToString(CultureInfo.InvariantCulture), output);
                return null;
            }

            if (raw[0] != '-' && ulong.TryParse(raw, NumberStyles.None, CultureInfo.InvariantCulture, out var unsigned))
            {
                WriteAscii(unsigned.ToString(CultureInfo.InvariantCulture), output);
                return null;
            }
        }

        // .NET parses decimals with correct rounding, as serde_json's float_roundtrip does.
        var number = double.Parse(raw, NumberStyles.Float, CultureInfo.InvariantCulture);
        if (!double.IsFinite(number))
        {
            return "the number " + raw + " is too large for a double";
        }

        WriteAscii(Shortest(number), output);
        return null;
    }

    /// <summary>
    /// serde_json's float layout: the shortest digits that read back to the same double; positional when the
    /// decimal point position <c>n</c> is in (-5, 16], always with a fractional part, else <c>d.ddde±x</c>.
    /// </summary>
    internal static string Shortest(double number)
    {
        if (number == 0)
        {
            return double.IsNegative(number) ? "-0.0" : "0.0";
        }

        // "R" is the shortest round-trip string since .NET Core 3.0; only its digits and exponent are used.
        var text = Math.Abs(number).ToString("R", CultureInfo.InvariantCulture);
        var e = text.IndexOf('E', StringComparison.Ordinal);
        var exponent = e < 0 ? 0 : int.Parse(text.AsSpan(e + 1), NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture);
        var mantissa = e < 0 ? text : text[..e];
        var dot = mantissa.IndexOf('.', StringComparison.Ordinal);
        var integerDigits = dot < 0 ? mantissa.Length : dot;
        var all = mantissa.Replace(".", "", StringComparison.Ordinal);
        var digits = all.TrimStart('0');
        var n = integerDigits + exponent - (all.Length - digits.Length);
        digits = digits.TrimEnd('0');

        var body = new StringBuilder(number < 0 ? "-" : "");
        if (n is > -5 and <= 16)
        {
            if (n <= 0)
            {
                body.Append("0.").Append('0', -n).Append(digits);
            }
            else if (n >= digits.Length)
            {
                body.Append(digits).Append('0', n - digits.Length).Append(".0");
            }
            else
            {
                body.Append(digits.AsSpan(0, n)).Append('.').Append(digits.AsSpan(n));
            }
        }
        else
        {
            body.Append(digits[0]);
            if (digits.Length > 1)
            {
                body.Append('.').Append(digits.AsSpan(1));
            }

            var power = n - 1;
            body.Append('e').Append(power < 0 ? '-' : '+').Append(Math.Abs(power).ToString(CultureInfo.InvariantCulture));
        }

        return body.ToString();
    }

    private static void WriteAscii(string text, ArrayBufferWriter<byte> output) => output.Write(Encoding.ASCII.GetBytes(text));
}
