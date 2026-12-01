using System.Buffers;
using System.Text;

namespace News.Board.Core;

/// <summary>
/// Hides secrets in text Board writes to a crash report or log: a port of the service's
/// <c>news_win::redact_urls</c> (ADR 0019 section 9.6). URL userinfo becomes <c>user:***</c> or <c>***</c>, and the
/// value of every <c>name=value</c> whose name contains <c>pass</c>, <c>pwd</c>, <c>key</c>, <c>token</c>,
/// <c>secret</c>, <c>sig</c> or <c>userid</c> (any case) becomes <c>***</c>.
/// </summary>
public static class Redact
{
    private static readonly string[] Keys = ["pass", "pwd", "key", "token", "secret", "sig", "userid"];
    private static readonly SearchValues<char> Blank = SearchValues.Create(" \t\n\r\f\v");
    private static readonly SearchValues<char> ValueEnd = SearchValues.Create("&; \t\n\r\f\v");

    /// <summary>The text with URL passwords and secret parameters masked.</summary>
    public static string Text(string text)
    {
        var output = new StringBuilder(text.Length);
        var rest = text.AsSpan();
        int i;
        while ((i = rest.IndexOf("://", StringComparison.Ordinal)) >= 0)
        {
            output.Append(rest[..(i + 3)]);
            var tail = rest[(i + 3)..];
            var end = tail.IndexOfAny(Blank);
            var at = (end < 0 ? tail : tail[..end]).LastIndexOf('@');
            if (at < 0)
            {
                rest = tail;
                continue;
            }

            var user = tail[..at];
            var colon = user.IndexOf(':');
            if (colon >= 0)
            {
                output.Append(user[..colon]).Append(":***");
            }
            else
            {
                output.Append("***");
            }

            rest = tail[at..];
        }

        output.Append(rest);
        return Parameters(output.ToString());
    }

    private static string Parameters(string text)
    {
        // ASCII lower-casing keeps every offset; each cut below follows an ASCII character.
        var lower = AsciiLower(text);
        var output = new StringBuilder(text.Length);
        int position = 0, i = 0;
        while (i < lower.Length)
        {
            var key = Array.Find(Keys, k => lower.AsSpan(i).StartsWith(k, StringComparison.Ordinal));
            if (key is null)
            {
                i++;
                continue;
            }

            var j = i + key.Length;
            while (j < lower.Length && IsNameChar(lower[j]))
            {
                j++;
            }

            j = SkipBlanks(lower, j);
            if (j >= lower.Length || lower[j] != '=')
            {
                i = j;
                continue;
            }

            j = SkipBlanks(lower, j + 1);
            output.Append(text, position, j - position).Append("***");
            position = j + ValueLength(lower.AsSpan(j));
            i = position;
        }

        output.Append(text, position, text.Length - position);
        return output.ToString();
    }

    private static int ValueLength(ReadOnlySpan<char> value)
    {
        if (value.IsEmpty)
        {
            return 0;
        }

        var quote = value[0];
        if (quote is not ('\'' or '"'))
        {
            var end = value.IndexOfAny(ValueEnd);
            return end < 0 ? value.Length : end;
        }

        var k = 1;
        while (k < value.Length)
        {
            if (value[k] == '\\' || (value[k] == quote && k + 1 < value.Length && value[k + 1] == quote))
            {
                k += 2;
            }
            else if (value[k] == quote)
            {
                return k + 1;
            }
            else
            {
                k++;
            }
        }

        return value.Length;
    }

    private static int SkipBlanks(string text, int at)
    {
        while (at < text.Length && text[at] is ' ' or '\t')
        {
            at++;
        }

        return at;
    }

    private static bool IsNameChar(char c) => char.IsAsciiLetterOrDigit(c) || c is '_' or '-' or '.';

    private static string AsciiLower(string text) =>
        string.Create(text.Length, text, static (span, source) =>
        {
            for (var k = 0; k < source.Length; k++)
            {
                span[k] = char.IsAsciiLetterUpper(source[k]) ? (char)(source[k] | 0x20) : source[k];
            }
        });
}
