using NewsBoard.Core;

namespace NewsBoard.Core.Tests;

/// <summary>design/board.md W13 and design/content-style.md.</summary>
public sealed class NewsFormatTests
{
    private static readonly TimeZoneInfo Ist = NewsFormat.Zone("Asia/Kolkata");

    [Theory]
    [InlineData(0, "0")]
    [InlineData(167045, "167,045")]
    [InlineData(1204330, "1,204,330")]
    [InlineData(-42, "−42")]
    [InlineData(-1234567, "−1,234,567")]
    public void WholeNumbersUseCommaThousandsAndTrueMinus(long value, string expected) =>
        Assert.Equal(expected, NewsFormat.Whole(value));

    [Theory]
    [InlineData("1234.5", 1, "1,234.5")]
    [InlineData("2.45", 1, "2.5")]
    [InlineData("-2.45", 1, "−2.5")]
    [InlineData("-0.04", 1, "0.0")]
    [InlineData("1.92", 2, "1.92")]
    public void NumbersRoundHalfAwayFromZero(string value, int places, string expected) =>
        Assert.Equal(expected, NewsFormat.Number(decimal.Parse(value, System.Globalization.CultureInfo.InvariantCulture), places));

    [Theory]
    [InlineData(0, "0.0 MB")]
    [InlineData(31_415_926, "31.4 MB")]
    [InlineData(1_250_000_000, "1,250.0 MB")]
    public void DownloadSizesAreDecimalMegabytes(long bytes, string expected) =>
        Assert.Equal(expected, NewsFormat.Megabytes(bytes));

    [Theory]
    [InlineData("12.9", "+12.9%")]
    [InlineData("-7.1", "−7.1%")]
    [InlineData("0", "0.0%")]
    [InlineData("-0.01", "0.0%")]
    public void SignedChangesTakeTheirSignFromTheValue(string value, string expected) =>
        Assert.Equal(expected, NewsFormat.SignedPercent(decimal.Parse(value, System.Globalization.CultureInfo.InvariantCulture), 1));

    [Fact]
    public void TheTimeStripAndSpendFormatsUseTheServiceZone()
    {
        var at = new DateTimeOffset(2026, 12, 1, 18, 45, 0, TimeSpan.Zero); // 00:15 IST on 2 December
        Assert.Equal("00:15", NewsFormat.Clock(at, Ist));
        Assert.Equal("2 Dec", NewsFormat.DayMonth(at, Ist));
        Assert.Equal("2026-12-02", NewsFormat.IsoDay(at, Ist));
        Assert.Equal("$14.20", NewsFormat.Dollars(14.2m));
        Assert.Equal("$1,204.00", NewsFormat.Dollars(1204m));
    }

    [Fact]
    public void TimesAreShownInTheServiceZoneNeverTheMachines()
    {
        var now = new DateTimeOffset(2026, 12, 1, 3, 10, 0, TimeSpan.Zero); // 08:40 IST
        Assert.Equal("16:02", NewsFormat.Time(new DateTimeOffset(2026, 12, 1, 10, 32, 0, TimeSpan.Zero), now.AddHours(10), Ist));
        Assert.Equal("12 Nov 16:02", NewsFormat.Time(new DateTimeOffset(2026, 11, 12, 10, 32, 0, TimeSpan.Zero), now, Ist));
        Assert.Equal("12 Nov 2025 16:02", NewsFormat.Time(new DateTimeOffset(2025, 11, 12, 10, 32, 0, TimeSpan.Zero), now, Ist));
        Assert.Equal("Tuesday 1 December 2026", NewsFormat.FullDate(now, Ist));
        Assert.Equal("Tuesday 1 December 2026, 08:40 IST", NewsFormat.DateLine(now, Ist));
    }

    [Fact]
    public void TodayIsDecidedInTheServiceZone()
    {
        // 23:00 UTC on 30 Nov is 04:30 IST on 1 Dec: the same day as 08:40 IST.
        var now = new DateTimeOffset(2026, 12, 1, 3, 10, 0, TimeSpan.Zero);
        Assert.Equal("04:30", NewsFormat.Time(new DateTimeOffset(2026, 11, 30, 23, 0, 0, TimeSpan.Zero), now, Ist));
    }

    [Theory]
    [InlineData(42, "42 s")]
    [InlineData(12 * 60, "12 min")]
    [InlineData((2 * 60 + 5) * 60, "2 h 5 min")]
    [InlineData(2 * 3600, "2 h")]
    [InlineData(86400, "1 day")]
    [InlineData(3 * 86400, "3 days")]
    public void Durations(int seconds, string expected) =>
        Assert.Equal(expected, NewsFormat.Duration(TimeSpan.FromSeconds(seconds)));

    [Fact]
    public void AnUnknownZoneFallsBackToTheMachines() =>
        Assert.Equal(TimeZoneInfo.Local, NewsFormat.Zone("Not/AZone"));
}
