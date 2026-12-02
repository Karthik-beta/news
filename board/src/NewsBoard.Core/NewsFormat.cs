using System.Globalization;

namespace NewsBoard.Core;

/// <summary>
/// Every number, date and time Board shows (design/board.md W13, design/content-style.md). One culture, never the
/// laptop's: invariant, comma thousands, true minus (U+2212). Times are shown in the service's zone.
/// </summary>
public static class NewsFormat
{
    /// <summary>Invariant culture with U+2212 as the minus sign.</summary>
    public static readonly CultureInfo Culture = MakeCulture();

    /// <summary>A whole number with comma thousands: <c>1,204,330</c>, <c>−42</c>.</summary>
    public static string Whole(long value) => value.ToString("N0", Culture);

    /// <summary>A number with a fixed number of decimals, rounded half away from zero: <c>1,234.5</c>.</summary>
    public static string Number(decimal value, int places)
    {
        var rounded = Math.Round(value, places, MidpointRounding.AwayFromZero);
        // A value that rounds to zero shows no sign.
        return (rounded == 0 ? 0m : rounded).ToString("N" + places.ToString(CultureInfo.InvariantCulture), Culture);
    }

    /// <summary><c>2.4%</c>.</summary>
    public static string Percent(decimal value, int places) => Number(value, places) + "%";

    /// <summary>A change with its sign from the value: <c>+12.9%</c>, <c>−7.1%</c>, <c>0.0%</c>.</summary>
    public static string SignedPercent(decimal value, int places)
    {
        var text = Percent(value, places);
        return Math.Round(value, places, MidpointRounding.AwayFromZero) > 0 ? "+" + text : text;
    }

    /// <summary>
    /// A time in <paramref name="zone"/>: <c>16:02</c> today, <c>12 Nov 16:02</c> earlier this year,
    /// <c>12 Nov 2025 16:02</c> before that. "Today" is decided in the same zone.
    /// </summary>
    public static string Time(DateTimeOffset at, DateTimeOffset now, TimeZoneInfo zone)
    {
        var local = TimeZoneInfo.ConvertTime(at, zone);
        var today = TimeZoneInfo.ConvertTime(now, zone);
        if (local.Date == today.Date)
        {
            return local.ToString("HH:mm", Culture);
        }

        return local.ToString(local.Year == today.Year ? "d MMM HH:mm" : "d MMM yyyy HH:mm", Culture);
    }

    /// <summary>The clock time in <paramref name="zone"/> whatever the day: <c>09:00</c> (time strip labels).</summary>
    public static string Clock(DateTimeOffset at, TimeZoneInfo zone) =>
        TimeZoneInfo.ConvertTime(at, zone).ToString("HH:mm", Culture);

    /// <summary>Day and month in <paramref name="zone"/>: <c>2 Dec</c> (the time strip's midnight label).</summary>
    public static string DayMonth(DateTimeOffset at, TimeZoneInfo zone) =>
        TimeZoneInfo.ConvertTime(at, zone).ToString("d MMM", Culture);

    /// <summary>The local date in <paramref name="zone"/> as <c>usage.history</c> names its days: <c>2026-12-01</c>.</summary>
    public static string IsoDay(DateTimeOffset at, TimeZoneInfo zone) =>
        TimeZoneInfo.ConvertTime(at, zone).ToString("yyyy-MM-dd", Culture);

    /// <summary>A US dollar figure with cents, as the provider bills: <c>$1.92</c>.</summary>
    public static string Dollars(decimal value) => "$" + Number(value, 2);

    /// <summary>A full date for headings, no comma: <c>Tuesday 1 December 2026</c>.</summary>
    public static string FullDate(DateTimeOffset at, TimeZoneInfo zone) =>
        TimeZoneInfo.ConvertTime(at, zone).ToString("dddd d MMMM yyyy", Culture);

    /// <summary>The Desk's date line: <c>Tuesday 1 December 2026, 08:40 IST</c>.</summary>
    public static string DateLine(DateTimeOffset now, TimeZoneInfo zone) =>
        FullDate(now, zone) + ", " + TimeZoneInfo.ConvertTime(now, zone).ToString("HH:mm", Culture) + " " + ZoneLabel(zone);

    /// <summary>A download's size in decimal megabytes, one place: <c>31.4 MB</c>.</summary>
    public static string Megabytes(long bytes) => Number(bytes / 1_000_000m, 1) + " MB";

    /// <summary>Waits and durations: <c>42 s</c>, <c>12 min</c>, <c>2 h 5 min</c>, <c>3 days</c>.</summary>
    public static string Duration(TimeSpan span)
    {
        if (span < TimeSpan.Zero)
        {
            span = TimeSpan.Zero;
        }

        if (span.TotalSeconds < 60)
        {
            return Whole((long)span.TotalSeconds) + " s";
        }

        if (span.TotalMinutes < 60)
        {
            return Whole((long)span.TotalMinutes) + " min";
        }

        if (span.TotalHours < 24)
        {
            var hours = Whole((long)span.TotalHours) + " h";
            return span.Minutes == 0 ? hours : hours + " " + Whole(span.Minutes) + " min";
        }

        var days = (long)span.TotalDays;
        return Whole(days) + (days == 1 ? " day" : " days");
    }

    /// <summary>The zone named in <c>service.ping</c>'s <c>time_zone</c> (IANA), else the machine's own.</summary>
    public static TimeZoneInfo Zone(string? ianaId) =>
        ianaId is not null && TimeZoneInfo.TryFindSystemTimeZoneById(ianaId, out var zone) ? zone : TimeZoneInfo.Local;

    /// <summary>The short name a screen states once ("Times in IST").</summary>
    // shortcut: only the zones Board meets today have a short name; others show their IANA id. Add one when Rota
    // moves to a zone that needs it.
    public static string ZoneLabel(TimeZoneInfo zone) => zone.Id switch
    {
        "Asia/Kolkata" or "Asia/Calcutta" or "India Standard Time" => "IST",
        "UTC" or "Etc/UTC" or "Coordinated Universal Time" => "UTC",
        _ => zone.Id,
    };

    private static CultureInfo MakeCulture()
    {
        var culture = (CultureInfo)CultureInfo.InvariantCulture.Clone();
        culture.NumberFormat.NegativeSign = "−";
        return CultureInfo.ReadOnly(culture);
    }
}
