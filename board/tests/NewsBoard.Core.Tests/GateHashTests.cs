using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using NewsBoard.Core;

namespace NewsBoard.Core.Tests;

/// <summary>contracts/cli/golden/subject-sha.v1.json, byte for byte, plus the subjects Board must refuse.</summary>
public sealed class GateHashTests
{
    public static TheoryData<string> CaseNames()
    {
        var names = new TheoryData<string>();
        using var golden = Golden();
        foreach (var c in golden.RootElement.GetProperty("cases").EnumerateArray())
        {
            names.Add(c.GetProperty("name").GetString()!);
        }

        return names;
    }

    [Theory]
    [MemberData(nameof(CaseNames))]
    public void EveryGoldenCaseHashesLikeRust(string name)
    {
        using var golden = Golden();
        var c = golden.RootElement.GetProperty("cases").EnumerateArray().Single(x => x.GetProperty("name").GetString() == name);
        var expectedBytes = Encoding.UTF8.GetBytes(c.GetProperty("canonical_bytes_utf8").GetString()!);
        var expectedSha = c.GetProperty("sha256_hex").GetString()!;
        Assert.Equal(expectedSha, GateHash.Hex(expectedBytes));
        Assert.Equal(c.GetProperty("canonical_bytes_hex").GetString(), Convert.ToHexStringLower(expectedBytes));

        using var input = JsonDocument.Parse(c.GetProperty("input_text").GetString()!);
        byte[] actual;
        switch (c.GetProperty("function").GetString())
        {
            case "gate_sha":
                Assert.True(GateHash.TryGateBytes(Raw(input.RootElement, "summary").GetValueOrDefault(), Raw(input.RootElement, "preview"), out actual, out var gateError), gateError);
                Assert.True(GateHash.TryGateSha(Raw(input.RootElement, "summary").GetValueOrDefault(), Raw(input.RootElement, "preview"), out var sha, out _));
                Assert.Equal(expectedSha, sha);
                break;
            case "subject_sha":
                // Board never hashes a bare subject; subject_sha is serde_json's rules, where a repeated key keeps its last value.
                Assert.True(CanonicalJson.TryWrite(Utf8(c.GetProperty("input_text").GetString()!), refuseDuplicateKeys: false, out actual, out var subjectError), subjectError);
                break;
            case "form_sha":
                Assert.True(GateHash.TryFormSha(Utf8(c.GetProperty("input_text").GetString()!), out var formSha, out var formError), formError);
                Assert.Equal(expectedSha, formSha);
                Assert.True(CanonicalJson.TryWrite(Utf8(c.GetProperty("input_text").GetString()!), refuseDuplicateKeys: true, out actual, out _));
                break;
            case "gate_open":
                // Board hashes the stored shown_summary it is given; Chief builds it (README, "gate_open").
                Assert.True(CanonicalJson.TryWrite(Utf8(input.RootElement.GetProperty("subject").GetRawText()), refuseDuplicateKeys: false, out var subject, out _));
                Assert.Equal(c.GetProperty("subject_hash_hex").GetString(), GateHash.Hex(subject));
                Assert.True(GateHash.TryGateBytes(Utf8(c.GetProperty("shown_summary").GetRawText()), Raw(input.RootElement, "preview"), out actual, out var openError), openError);
                break;
            default:
                throw new InvalidOperationException("unknown function in " + name);
        }

        Assert.Equal(Encoding.UTF8.GetString(expectedBytes), Encoding.UTF8.GetString(actual));
        Assert.Equal(expectedBytes, actual);
        Assert.Equal(expectedSha, Convert.ToHexStringLower(SHA256.HashData(actual)));
    }

    [Theory]
    [InlineData("{\"a\":1,\"a\":2}")]
    [InlineData("{\"a\":{\"b\":1,\"b\":1}}")]
    [InlineData("{\"s\":\"\\ud800\"}")]
    [InlineData("{\"s\":\"\\udc00x\"}")]
    [InlineData("{\"\\ud83d\":1}")]
    [InlineData("{\"n\":1e400}")]
    [InlineData("{\"a\":")]
    public void MalformedSubjectsAreRefusedNotHashed(string summary)
    {
        Assert.False(GateHash.TryGateSha(Utf8(summary), null, out var sha, out var error));
        Assert.Equal("", sha);
        Assert.NotNull(error);
    }

    [Fact]
    public void InvalidUtf8IsRefused()
    {
        byte[] summary = [(byte)'{', (byte)'"', (byte)'s', (byte)'"', (byte)':', (byte)'"', 0xFF, (byte)'"', (byte)'}'];
        Assert.False(GateHash.TryGateSha(summary, null, out _, out _));
    }

    [Fact]
    public void ANullPreviewIsTheSameAsNone()
    {
        Assert.True(GateHash.TryGateSha(Utf8("{\"text\":\"Plan\"}"), null, out var none, out _));
        Assert.True(GateHash.TryGateSha(Utf8("{\"text\":\"Plan\"}"), Utf8("null"), out var asNull, out _));
        Assert.Equal(none, asNull);
    }

    private static ReadOnlyMemory<byte>? Raw(JsonElement root, string property) =>
        root.TryGetProperty(property, out var value) ? new ReadOnlyMemory<byte>(Utf8(value.GetRawText())) : (ReadOnlyMemory<byte>?)null;

    private static byte[] Utf8(string text) => Encoding.UTF8.GetBytes(text);

    private static JsonDocument Golden() =>
        JsonDocument.Parse(File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "golden", "subject-sha.v1.json")));
}
